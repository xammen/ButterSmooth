// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Writes a text where the keyboard is, in one block and at once, however long it is. Plain fields of Windows take it from us directly.
//! Everybody else pastes it, and what was in the clipboard is back a moment later (`clipboard::lend`). Where neither is possible it is
//! typed.
//!
//! It is written only into the window that had the keyboard when the dictation began, and only if what has the keyboard there says of
//! itself that it is a field to write in and no password. Whoever says nothing gets nothing. The field is remembered as well: if it is
//! another one by then, or nobody can tell, it takes a second word from whoever dictates.
#![allow(non_upper_case_globals)] // Those of UI Automation are what they are called.
use crate::clipboard::lend::{self, Lent, Taken, Whom};
use crate::util::hwnd;
use crate::{discord, keys, wins};
use smooth_core::dictation::{may_write, one_line, Field, Place, Stays, Told};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window it is meant for.
#[derive(Clone)]
pub struct Target {
    window: isize,
    whose: wins::Whose,
    /// The number of a process is given again some day.
    began: u64,
    /// The field in it, as soon as it has said which one it is. `None` in there: it does not say.
    place: Arc<OnceLock<Option<Place>>>,
}
/// Why some of it is not there, and what is still to be written.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub why: Stays,
    pub rest: String,
}
/// So long after the click an answer still tells which field had the keyboard then. Nobody has gone anywhere else by that time, and
/// whatever comes later may be of somewhere else.
const SOON: Duration = Duration::from_millis(150);
impl Target {
    /// This window. `None`: it is gone, or it is one of ours.
    pub fn of(window: isize) -> Option<Target> {
        let whose = wins::whose(window)?;
        let began = wins::began(whose.pid);
        (whose.pid != std::process::id()).then_some(Target { window, whose, began, place: Default::default() })
    }
    pub fn window(&self) -> isize {
        self.window
    }
    /// Remember the field that has the keyboard there now. It is asked for on a thread of its own, as that takes a moment, and that moment
    /// counts from here. If it is not certain that it is the one of now, it is unknown, and then the bar asks.
    pub fn remember(&self) {
        let (t, since, title) = (self.clone(), Instant::now(), title(self.window));
        crate::util::thread("field", move || {
            let _ = t.place.set(first(&Real::new(&t), &title, since));
        });
    }
    /// Which one it was. Whoever is very quick waits until that is known.
    fn was(&self) -> Option<&Place> {
        let end = Instant::now() + 2 * SOON;
        while self.place.get().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.place.get()?.as_ref()
    }
    /// Whether this window, which is in front now, is the one or another of the same program.
    pub fn is_of(&self, front: isize) -> bool {
        front == self.window || wins::whose(front).is_some_and(|w| w.pid == self.whose.pid)
    }
    fn exists(&self) -> bool {
        wins::whose(self.window).as_ref() == Some(&self.whose) && wins::began(self.whose.pid) == self.began
    }
    fn stands(&self) -> bool {
        wins::foreground() == self.window && self.exists()
    }
    /// Whoever has looked something up elsewhere meanwhile still means the window they came from. It comes back to the front.
    fn come_back(&self) {
        if wins::foreground() == self.window || !self.exists() {
            return;
        }
        wins::activate(self.window);
        for _ in 0..30 {
            if self.stands() {
                // It gives the keyboard to its field a moment later.
                std::thread::sleep(Duration::from_millis(60));
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// Write it there, or say why not. It takes a moment, as the other program is asked, so not on the thread of the interface.
    ///
    /// `here`: whoever dictates knows that it may be another field, and means the one the cursor is in now. `stop`: they have called it
    /// back. Then there is no answer, and nothing is written.
    pub fn write(&self, text: &str, here: bool, stop: &AtomicBool) -> Option<Result<(), Left>> {
        let was = if here { None } else { self.was() };
        deliver(&Real::new(self), was, text, here, stop)
    }
}

/// What it takes to write a text somewhere, so that a test can be all of it.
trait Desk {
    fn come_back(&self);
    /// Whether the window is in front.
    fn stands(&self) -> bool;
    fn rights(&self) -> bool;
    /// Ctrl or another such key is down.
    fn busy(&self) -> bool;
    /// What has the keyboard. This may take some time.
    fn look(&self) -> Option<(Field, Place)>;
    /// The same field again, and nothing that takes long. `None`: it is a password by now, or nothing.
    fn glance(&self) -> Option<Place>;
    /// Get everything ready that takes time, for giving it in one block.
    fn prepare(&self, text: &str);
    /// Give it in one block.
    fn give(&self, text: &str, stop: &AtomicBool) -> Given;
    /// Type it. How many characters were taken.
    fn write(&self, text: &str) -> usize;
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Given {
    Whole,
    /// It is certain that nothing of it is there, and that nothing will come later either.
    Nothing,
    /// Nobody can say. It may be there, or still come, so it must not be written another time.
    Open,
    CalledBack,
}
/// The field that had the keyboard at the click, `since` when the window was called `title`. `None`: nobody can say for certain.
fn first(d: &dyn Desk, title: &Told<String>, since: Instant) -> Option<Place> {
    let mut stood = false;
    while since.elapsed() < SOON {
        // The keyboard may still be on its way back from our bar. But once it was there, it has to stay.
        if d.stands() {
            stood = true;
            if let Some((field, place)) = d.look() {
                let still = field.text && place.is_titled(title, false) && d.glance().is_some_and(|g| g.is(&place));
                return (still && d.stands() && since.elapsed() < SOON).then_some(place);
            }
        } else if stood {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}
fn deliver(d: &dyn Desk, was: Option<&Place>, text: &str, here: bool, stop: &AtomicBool) -> Option<Result<(), Left>> {
    let text = one_line(text);
    let left = |why| Some(Err(Left { why, rest: text.clone() }));
    // "Here" is what whoever says it sees. If that is another window by now, the first one comes back and they are asked again.
    let here = here && d.stands();
    d.come_back();
    if !d.stands() {
        return left(Stays::Elsewhere);
    }
    let (field, place) = d.look().unzip();
    let same = here || was.zip(place.as_ref()).is_some_and(|(a, b)| a.is(b));
    if let Err(why) = may_write(true, d.rights(), field, same) {
        return left(why);
    }
    // With Ctrl held down, letters are something else.
    for _ in 0..50 {
        if stop.load(SeqCst) {
            return None;
        }
        if !d.busy() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    d.prepare(&text);
    // All that was a while ago. From here to the keys there is nothing that waits.
    let last = || {
        let still = d.glance().zip(place.as_ref()).is_some_and(|(a, b)| if here { a.may_be(b) } else { a.is(b) });
        match () {
            _ if d.busy() => Err(Stays::Keys),
            _ if !d.stands() => Err(Stays::Elsewhere),
            _ if !still => Err(Stays::Changed),
            _ => Ok(()),
        }
    };
    if let Err(why) = last() {
        return left(why);
    }
    if stop.load(SeqCst) {
        return None;
    }
    match d.give(&text, stop) {
        Given::Whole => return Some(Ok(())),
        Given::CalledBack => return None,
        Given::Open => return left(Stays::Open),
        Given::Nothing => {}
    }
    // That may have taken a second.
    if let Err(why) = last() {
        return left(why);
    }
    if stop.load(SeqCst) {
        return None;
    }
    let all = text.chars().count();
    match d.write(&text) {
        n if n >= all => Some(Ok(())),
        0 => left(Stays::Rights),
        n if text.chars().skip(n).all(char::is_whitespace) => Some(Ok(())),
        n => Some(Err(Left { why: Stays::Halfway, rest: text.chars().skip(n).collect() })),
    }
}

struct Real<'a> {
    target: &'a Target,
    /// The page around the field, to ask it for its address once more.
    page: RefCell<Told<IUIAutomationElement>>,
    own: RefCell<Own>,
    way: RefCell<Way>,
}
/// What the field itself is.
#[derive(Default)]
struct Own {
    window: isize,
    class: String,
    pid: u32,
    /// It is drawn by another process than the one that has its window, or may be.
    page: bool,
}
/// How it gets there in one block.
enum Way {
    None,
    /// The one before may still be on its way there.
    Blocked,
    /// A field of Windows takes it directly.
    Field(isize),
    Paste(Lent, keys::Paste),
    /// The old window of the console has a command for it, whatever its keys are for.
    Console(Lent),
}
impl Real<'_> {
    fn new(target: &Target) -> Real<'_> {
        Real { target, page: RefCell::new(Told::Unread), own: Default::default(), way: RefCell::new(Way::None) }
    }
}
/// Those of Windows itself, and those of Windows Forms, which are the same ones. Whatever is only like them has to paste.
fn is_plain(class: &str) -> bool {
    let forms = class.strip_prefix("WindowsForms10.").map(|c| c.split('.').next().unwrap_or_default().to_ascii_uppercase());
    ["Edit", "RichEdit20W", "RICHEDIT50W"].contains(&class) || forms.is_some_and(|c| ["EDIT", "RICHEDIT20W", "RICHEDIT50W"].contains(&&*c))
}
/// Put it in place of what is selected, in one step that can be undone.
fn replace(field: isize, text: &str) -> Given {
    const EM_REPLACESEL: u32 = 0xc2;
    const EM_GETLIMITTEXT: u32 = 0xd5;
    // One that is gone has not taken it. One that hangs may still do so when it wakes up.
    let ask = |m, w: usize, l: isize| unsafe {
        let mut got = 0usize;
        match SendMessageTimeoutW(hwnd(field), m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG | SMTO_BLOCK, 1500, Some(&mut got)).0 {
            0 if IsWindow(Some(hwnd(field))).as_bool() => Err(Given::Open),
            0 => Err(Given::Nothing),
            _ => Ok(got),
        }
    };
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let all = || {
        // One that is full would cut it off without a word.
        if ask(WM_GETTEXTLENGTH, 0, 0)? + wide.len() > ask(EM_GETLIMITTEXT, 0, 0)? {
            return Err(Given::Nothing);
        }
        ask(EM_REPLACESEL, 1, wide.as_ptr() as isize)
    };
    all().map_or_else(|g| g, |_| Given::Whole)
}
/// The window that gets the keys now, and whose it is.
fn keyed() -> (isize, u32) {
    let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetGUIThreadInfo(0, &mut i) };
    (crate::util::id(i.hwndFocus), wins::pid(i.hwndFocus))
}
impl Desk for Real<'_> {
    fn come_back(&self) {
        self.target.come_back();
    }
    fn stands(&self) -> bool {
        self.target.stands()
    }
    fn rights(&self) -> bool {
        !wins::elevated(self.target.whose.pid) || wins::elevated(std::process::id())
    }
    fn busy(&self) -> bool {
        keys::busy()
    }
    fn look(&self) -> Option<(Field, Place)> {
        let l = look(self.target.whose.pid, self.target.window)?;
        *self.page.borrow_mut() = l.page;
        *self.own.borrow_mut() = l.own;
        Some((l.field, l.place))
    }
    fn glance(&self) -> Option<Place> {
        let e = focused(self.target.whose.pid)?;
        let password = unsafe { e.CurrentIsPassword() }.ok()?.as_bool();
        (!password).then(|| place(&e, self.target.window, &self.page.borrow()))
    }
    fn prepare(&self, text: &str) {
        let own = &*self.own.borrow();
        let pids = vec![self.target.whose.pid, own.pid];
        let lent = || {
            match lend::open_for(&pids) {
                Some(true) => return Err(Way::Blocked),
                Some(false) => return Err(Way::None),
                None => {}
            }
            let (window, pid) = if own.window != 0 { (own.window, own.pid) } else { keyed() };
            let known = window != 0 && pids.contains(&pid);
            let whom = Whom { window: if known { window } else { self.target.window }, tells: known && !own.page, pids: pids.clone() };
            Lent::new(text, whom).ok_or(Way::None)
        };
        // Windows Terminal asks somebody before it takes more than five thousand letters.
        const ASKED: usize = 5000;
        let way = match &*own.class {
            c if own.window != 0 && is_plain(c) => Ok(Way::Field(own.window)),
            "ConsoleWindowClass" => lent().map(Way::Console),
            "mintty" => lent().map(|l| Way::Paste(l, keys::Paste::Insert)),
            "TermControl" if text.len() >= ASKED => Ok(Way::None),
            "TermControl" => lent().map(|l| Way::Paste(l, keys::Paste::Terminal)),
            _ => lent().map(|l| Way::Paste(l, keys::Paste::Usual)),
        };
        *self.way.borrow_mut() = way.unwrap_or_else(|w| w);
    }
    fn give(&self, text: &str, stop: &AtomicBool) -> Given {
        let of = |t| match t {
            Taken::Whole => Given::Whole,
            Taken::Nothing => Given::Nothing,
            Taken::Open => Given::Open,
            Taken::CalledBack => Given::CalledBack,
        };
        #[cfg(test)]
        if live::TYPES.load(SeqCst) {
            return Given::Nothing;
        }
        match self.way.replace(Way::None) {
            Way::None => Given::Nothing,
            Way::Blocked => Given::Open,
            Way::Field(f) => replace(f, text),
            Way::Paste(l, how) => of(l.give(|| keys::paste_as(how), stop)),
            Way::Console(l) => {
                const PASTE: usize = 0xfff1;
                of(l.give(|| unsafe { PostMessageW(Some(hwnd(self.target.window)), WM_COMMAND, WPARAM(PASTE), LPARAM(0)) }.is_ok(), stop))
            }
        }
    }
    fn write(&self, text: &str) -> usize {
        keys::write(text)
    }
}

/// What has the keyboard now, if it belongs to that process or to one it has started for its pages.
fn focused(pid: u32) -> Option<IUIAutomationElement> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let e = unsafe { discord::automation()?.GetFocusedElement() }.ok()?;
    // A browser answers for its pages itself; a packaged program has a window of Windows around it.
    let own = unsafe { e.CurrentProcessId() }.ok()? as u32;
    (own == pid || wins::pid(hwnd(wins::foreground())) == pid).then_some(e)
}
struct Look {
    field: Field,
    place: Place,
    page: Told<IUIAutomationElement>,
    own: Own,
}
/// `None` as well while only the window itself has the keyboard: it gives it to its field a moment later.
fn look(pid: u32, window: isize) -> Option<Look> {
    let e = focused(pid)?;
    let field = field(&e)?;
    if !field.text && unsafe { e.CurrentNativeWindowHandle() }.is_ok_and(|h| h == hwnd(window)) {
        return None;
    }
    let made = frame(&e);
    let drawn = made.as_ref().is_none_or(|f| is_page(f));
    let page = match made {
        Some(f) if is_page(&f) => page(&e),
        Some(_) => Told::Nothing,
        None => Told::Unread,
    };
    let own = unsafe { Own { window: e.CurrentNativeWindowHandle().map_or(0, crate::util::id), class: class(&e), pid: e.CurrentProcessId().unwrap_or_default() as u32, page: drawn } };
    Some(Look { field, place: place(&e, window, &page), page, own })
}
fn place(e: &IUIAutomationElement, window: isize, page: &Told<IUIAutomationElement>) -> Place {
    // Whoever has no name says so with an empty one, and whoever is gone or does not answer with an error.
    let name = match unsafe { e.CurrentName() } {
        Ok(n) if n.is_empty() => Told::Nothing,
        Ok(n) => Told::Is(n.to_string()),
        Err(_) => Told::Unread,
    };
    let page = match page {
        Told::Is(p) => address(p),
        Told::Nothing => Told::Nothing,
        Told::Unread => Told::Unread,
    };
    Place { id: number(e), name, title: title(window), page, shell: is_terminal(e) }
}
fn title(window: isize) -> Told<String> {
    use windows::Win32::Foundation::{GetLastError, SetLastError, ERROR_SUCCESS};
    unsafe { SetLastError(ERROR_SUCCESS) };
    match wins::title(window) {
        t if !t.is_empty() => Told::Is(t),
        _ if unsafe { GetLastError() } == ERROR_SUCCESS => Told::Nothing,
        _ => Told::Unread,
    }
}
/// No two things on the desktop have the same one at the same time.
fn number(e: &IUIAutomationElement) -> Vec<i32> {
    use windows::Win32::System::Ole::*;
    unsafe {
        let Ok(a) = e.GetRuntimeId() else { return vec![] };
        if a.is_null() {
            return vec![];
        }
        let n = SafeArrayGetUBound(a, 1).map_or(0, |last| last + 1);
        let mut all = vec![];
        for i in 0..n {
            let mut v = 0i32;
            if SafeArrayGetElement(a, &i, &mut v as *mut i32 as _).is_err() {
                all.clear();
                break;
            }
            all.push(v);
        }
        let _ = SafeArrayDestroy(a);
        all
    }
}
/// The page a field is on. The outermost one: a field in a frame belongs to whatever is around it. The line for the address in the browser
/// itself is on none. Only whoever got to the very top knows.
pub(crate) fn page(e: &IUIAutomationElement) -> Told<IUIAutomationElement> {
    let Some(up) = discord::automation().and_then(|u| unsafe { u.ControlViewWalker() }.ok()) else { return Told::Unread };
    let (mut at, mut found) = (e.clone(), Told::Nothing);
    for _ in 0..128 {
        match unsafe { at.CurrentControlType() } {
            Ok(UIA_DocumentControlTypeId) => found = Told::Is(at.clone()),
            Ok(_) => {}
            Err(_) => return Told::Unread,
        }
        match unsafe { up.GetParentElement(&at) } {
            Ok(p) => at = p,
            // No error, and nothing above it either.
            Err(e) if e.code().is_ok() => return found,
            Err(_) => return Told::Unread,
        }
    }
    Told::Unread
}
/// Every page has one.
fn address(page: &IUIAutomationElement) -> Told<String> {
    let v = unsafe { page.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()) };
    v.ok().filter(|v| !v.is_empty()).map_or(Told::Unread, |v| Told::Is(v.to_string()))
}
/// What it says of itself.
pub(crate) fn field(e: &IUIAutomationElement) -> Option<Field> {
    unsafe {
        let password = e.CurrentIsPassword().ok()?.as_bool();
        let kind = e.CurrentControlType().ok()?;
        let value = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok();
        let fixed = value.as_ref().and_then(|v| v.CurrentIsReadOnly().ok()).map(|b| b.as_bool());
        let written = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).is_ok();
        let editable = e.GetCurrentPatternAs::<IUIAutomationTextEditPattern>(UIA_TextEditPatternId).is_ok();
        let text = match kind {
            UIA_EditControlTypeId => true,
            // It says nothing of itself but its name.
            UIA_WindowControlTypeId | UIA_PaneControlTypeId if class(e) == "mintty" => true,
            // A page that is only read says so, or says nothing of a value. A page that is written in is one or the other.
            UIA_DocumentControlTypeId => fixed == Some(false) || editable || fixed.is_none() && written && !is_browser(e),
            UIA_ComboBoxControlTypeId => fixed == Some(false),
            // Terminals are neither, and have a text that a caret goes through. So have fields of pages that were built by hand.
            UIA_TextControlTypeId | UIA_CustomControlTypeId | UIA_GroupControlTypeId | UIA_PaneControlTypeId => written && fixed != Some(true) && (editable || fixed == Some(false) || is_terminal(e)),
            _ => false,
        };
        Some(Field { text, fixed: fixed == Some(true), password })
    }
}
fn class(e: &IUIAutomationElement) -> String {
    unsafe { e.CurrentClassName() }.map(|c| c.to_string()).unwrap_or_default()
}
pub(crate) fn is_terminal(e: &IUIAutomationElement) -> bool {
    ["TermControl", "ConsoleWindowClass", "mintty"].contains(&&*class(e))
}
/// What it is made with. `None`: it does not answer.
pub(crate) fn frame(e: &IUIAutomationElement) -> Option<String> {
    unsafe { e.CurrentFrameworkId() }.ok().map(|c| c.to_string())
}
pub(crate) fn is_page(frame: &str) -> bool {
    ["Chrome", "Gecko"].contains(&frame)
}
fn is_browser(e: &IUIAutomationElement) -> bool {
    frame(e).is_some_and(|f| is_page(&f))
}

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;
