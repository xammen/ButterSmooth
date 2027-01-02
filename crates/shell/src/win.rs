//! Windows and their messages. A window procedure only writes down what happened; the program
//! reads it later, so nothing is ever called back in the middle of something else.
use smooth_core::window::{part, Part};
use smooth_core::Rect;
use smooth_platform::util::{hwnd, id};
use smooth_platform::{before, package};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemServices::{GUID_ACTIVE_POWERSCHEME, GUID_CONSOLE_DISPLAY_STATE};
use windows::Win32::System::Threading::{GetCurrentThreadId, GetCurrentThreadStackLimits};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ime {
    /// Text being composed inline, with the caret offset in characters.
    Preedit(String, usize),
    /// Final composed text to insert into the active field.
    Commit(String),
    /// The input method finished or cancelled composition.
    End,
}

/// What happened, in the order it happened. The first number is the window, points are desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32),
    Release(isize, Button, i32, i32),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, i32, i32, i32),
    /// The same to the side.
    Aside(isize, i32, i32, i32),
    Key(u16),
    /// The same while a key for a tool is being chosen: nobody else gets it.
    Heard(u16),
    /// Somebody's own key for the tool with this number.
    Hotkey(usize),
    Char(char),
    Ime(Ime),
    Active(isize, bool),
    /// The window of the settings was moved, resized, minimised or brought back.
    Placed(isize),
    /// It is to be closed.
    Close(isize),
    /// Explorer says something about a strip, `true` if it is about something full screen.
    Strip(bool),
    /// The shell hook: code and window.
    Shell(u32, isize),
    Clipboard,
    Settings(u32),
    Display,
    /// Woke up from sleep.
    Resumed,
    /// Nobody sits here any more: the computer goes to sleep, or shows somebody else.
    Away,
    /// Somebody has set the clock, or it is another time zone.
    Time,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    /// Windows wants a password, or no longer. A screen can be on while it does.
    Locked(bool),
    Power,
    /// Another power plan is in use.
    Plan,
    Explorer,
    /// The session ends; keep what must be kept.
    Ending,
    /// The copy with this number takes over, step by step.
    Follow(crate::heir::Step, u32),
    /// Another instance was started with this request.
    Call(Call),
    /// Files or text dragged over a window; `None` when it leaves.
    Drag(isize, Option<(i32, i32)>),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    Ask(isize, usize, crate::uia::Ask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
    /// Another copy comes at once.
    MakeWay = 3,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor::Arrow) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    static IDS: Cell<[u32; 4]> = const { Cell::new([0; 4]) };
    /// What the copy that takes over is told, and which one that is.
    static ANSWER: Cell<(isize, u32)> = const { Cell::new((0, 0)) };
    static SHELL_HOST: Cell<isize> = const { Cell::new(0) };
    /// What the window of the settings can be held by: how high its title area is, and the buttons in it, in pixels.
    static TITLE: RefCell<(i32, Vec<Rect>)> = RefCell::default();
    /// And how small it may get, in units of Windows, so that it is right on every screen.
    static LEAST: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    static PUMP: Cell<Option<*mut dyn FnMut()>> = const { Cell::new(None) };
    static ICONS: RefCell<HashMap<isize, [i16; 4]>> = RefCell::default();
}

pub fn minimize_to(host: isize, targets: impl Iterator<Item = (isize, [i16; 4])>) {
    SHELL_HOST.set(host);
    ICONS.with_borrow_mut(|icons| {
        icons.clear();
        icons.extend(targets);
    });
}

#[repr(C)]
struct MinRequest {
    window: isize,
    bounds: [i16; 4],
}

/// What it means that something happened to the session.
fn session(what: u32) -> &'static [Ev] {
    match what {
        WTS_SESSION_LOCK => &[Ev::Locked(true), Ev::Visible(false)],
        WTS_SESSION_UNLOCK => &[Ev::Locked(false), Ev::Visible(true)],
        // Here again, or from far away: what may shine through is another question then.
        WTS_REMOTE_DISCONNECT => &[Ev::Away, Ev::Settings(0)],
        WTS_REMOTE_CONNECT | WTS_CONSOLE_CONNECT => &[Ev::Settings(0)],
        WTS_CONSOLE_DISCONNECT | WTS_SESSION_LOGOFF => &[Ev::Away],
        _ => &[],
    }
}
unsafe fn min_rect(host: isize, param: LPARAM) -> LRESULT {
    unsafe {
        if host != SHELL_HOST.get() || InSendMessageEx(None) != ISMEX_SEND {
            return LRESULT(0);
        }
        let (mut low, mut high) = (0, 0);
        GetCurrentThreadStackLimits(&mut low, &mut high);
        let address = param.0 as usize;
        if address < low.max(std::ptr::addr_of!(low) as usize) || address > high - size_of::<MinRequest>() || !address.is_multiple_of(align_of::<MinRequest>()) {
            return LRESULT(0);
        }
        let request = address as *mut MinRequest;
        ICONS.with(|table| {
            let Ok(icons) = table.try_borrow() else { return LRESULT(0) };
            let Some(bounds) = icons.get(&(*request).window) else { return LRESULT(0) };
            (*request).bounds = *bounds;
            LRESULT(1)
        })
    }
}

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;

/// How many lines a notch of the wheel is worth, as set in Windows: 0 for none, `u32::MAX` for a whole page.
pub fn wheel_lines() -> u32 {
    let mut n = USUAL_LINES;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut _ as _), Default::default());
    }
    n
}
const USUAL_LINES: u32 = 3;
/// How far a page goes when the wheel is turned by `delta`. `notch`: how far one step goes with the usual number of lines;
/// `view`: how much of the page can be seen. No step goes further than that, or something would be passed over.
pub fn travel(delta: i32, lines: u32, notch: f32, view: f32) -> f32 {
    let step = if lines == u32::MAX { view } else { (notch * lines as f32 / USUAL_LINES as f32).min(view.max(notch)) };
    -(delta as f32) * step / WHEEL_DELTA as f32
}

fn line_up(q: &mut VecDeque<Ev>, e: Ev) {
    match (&e, q.back_mut()) {
        (Ev::Move(a, ..), Some(Ev::Move(b, ..))) if a == b => _ = q.pop_back(),
        // A touchpad sends many tiny steps, and one picture is enough for those that wait. The other way round is another
        // movement: at the end of a list the first one goes nowhere, and must not take anything from the second.
        (Ev::Wheel(a, d, x, y), Some(Ev::Wheel(b, all, u, v))) if (a, x, y) == (b, u, v) && d.signum() == all.signum() => {
            *all = all.saturating_add(*d);
            return;
        }
        _ => {}
    }
    q.push_back(e);
}
thread_local! {
    static STEPS: std::cell::RefCell<Option<Vec<(i32, i32, Instant)>>> = const { std::cell::RefCell::new(None) };
}
/// Somebody draws a line, and every place the pointer is at counts from now on, or not any more.
pub fn steps(on: bool) {
    STEPS.set(on.then(Vec::new));
}
/// Where it was since this was asked for last. The queue only keeps the last one.
pub fn steps_so_far() -> Vec<(i32, i32, Instant)> {
    STEPS.with_borrow_mut(|s| s.as_mut().map(std::mem::take)).unwrap_or_default()
}
pub fn push(e: Ev) {
    if let Ev::Move(_, x, y) = e {
        STEPS.with_borrow_mut(|s| _ = s.as_mut().map(|s| s.push((x, y, Instant::now()))));
    }
    QUEUE.with_borrow_mut(|q| line_up(q, e));
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// What the pointer looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    Text,
    /// What is under it can be moved: anywhere, or to the side.
    Move,
    Side,
    /// A point of the screen is to be chosen.
    Cross,
    /// It can be taken.
    Hand,
    /// An edge can be pulled up and down, or a corner either way.
    Tall,
    Fall,
    Rise,
}
impl Cursor {
    fn put(self) {
        let id = match self {
            Cursor::Arrow => IDC_ARROW,
            Cursor::Text => IDC_IBEAM,
            Cursor::Move => IDC_SIZEALL,
            Cursor::Side => IDC_SIZEWE,
            Cursor::Cross => IDC_CROSS,
            Cursor::Hand => IDC_HAND,
            Cursor::Tall => IDC_SIZENS,
            Cursor::Fall => IDC_SIZENWSE,
            Cursor::Rise => IDC_SIZENESW,
        };
        unsafe {
            if let Ok(c) = LoadCursorW(None, id) {
                SetCursor(Some(c));
            }
        }
    }
}
pub fn cursor(c: Cursor) {
    if CURSOR.replace(c) != c {
        c.put();
    }
}

fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("ButterSmoothShellCall")) }
}

fn follow_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("ButterSmoothShellFollow")) }
}

/// Until this is over every key that is pressed is one that somebody chooses.
pub fn hear(on: bool) {
    HEARS.set(on);
}
thread_local!(static HEARS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Whether that was such a key.
fn heard(m: u32, w: WPARAM) -> bool {
    let key = w.0 as u16;
    // Of Print Screen a window only hears that it comes up again.
    let down = matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) || m == WM_KEYUP && key == VK_SNAPSHOT.0;
    if HEARS.get() && down && key != VK_PROCESSKEY.0 {
        push(Ev::Heard(key));
    }
    HEARS.get() && (down || matches!(m, WM_CHAR | WM_SYSCHAR))
}
/// Which of the tools a hotkey is for is told by its number, and that begins here.
pub const HOTKEYS: i32 = 0x100;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if heard(m, w) {
            return LRESULT(0);
        }
        if m == WM_HOTKEY {
            push(Ev::Hotkey((w.0 as i32 - HOTKEYS).max(0) as usize));
            return LRESULT(0);
        }
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let screen = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = ClientToScreen(h, &mut p);
            (p.x, p.y)
        };
        let [shell, explorer, call, follow] = IDS.get();
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.replace(me) != me {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                let (sx, sy) = screen(x, y);
                push(Ev::Move(me, sx, sy));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(0);
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Left, sx, sy));
            }
            WM_RBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Right, sx, sy));
            }
            WM_MBUTTONDOWN => {
                let (sx, sy) = screen(x, y);
                push(Ev::Press(me, Button::Middle, sx, sy));
            }
            WM_LBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Left, sx, sy));
            }
            WM_RBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Right, sx, sy));
            }
            WM_MBUTTONUP => {
                let (sx, sy) = screen(x, y);
                push(Ev::Release(me, Button::Middle, sx, sy));
            }
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                push(Ev::Wheel(me, (w.0 >> 16) as i16 as i32, x, y));
            }
            WM_MOUSEHWHEEL => {
                push(Ev::Aside(me, (w.0 >> 16) as i16 as i32, x, y));
            }
            WM_SETCURSOR => {
                CURSOR.get().put();
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // Keys consumed by an input method arrive as VK_PROCESSKEY; do not fire shell shortcuts for them.
                if w.0 as u16 != VK_PROCESSKEY.0 {
                    push(Ev::Key(w.0 as u16));
                }
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_IME_SETCONTEXT => {
                // We draw the composition string inline; keep only the candidate list window.
                let flags = l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                return DefWindowProcW(h, m, w, LPARAM(flags));
            }
            WM_IME_STARTCOMPOSITION => {}
            WM_IME_COMPOSITION => {
                let flags = l.0 as u32;
                let c = ImmGetContext(h);
                if !c.is_invalid() {
                    if flags & GCS_RESULTSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_RESULTSTR) {
                            push(Ev::Ime(Ime::Commit(s)));
                        }
                    }
                    if flags & GCS_COMPSTR.0 != 0 {
                        if let Some(s) = ime_string(c, GCS_COMPSTR) {
                            let cur = ime_cursor(c, &s);
                            push(Ev::Ime(Ime::Preedit(s, cur)));
                        }
                    } else if flags == 0 {
                        push(Ev::Ime(Ime::Preedit(String::new(), 0)));
                    }
                    let _ = ImmReleaseContext(h, c);
                }
            }
            WM_IME_ENDCOMPOSITION => push(Ev::Ime(Ime::End)),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_SETTINGCHANGE => {
                // Its name stands there for as long as Windows waits for us.
                if l.0 != 0 && PCWSTR(l.0 as _).as_wide() == w!("Environment").as_wide() {
                    smooth_platform::environment::changed();
                }
                push(Ev::Settings(w.0 as u32))
            }
            WM_TIMECHANGE => push(Ev::Time),
            WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
            WM_POWERBROADCAST => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_APMSUSPEND => [Ev::Away, Ev::Power].into_iter().for_each(push),
                PBT_POWERSETTINGCHANGE => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        push(Ev::Visible(s.Data[0] != 0));
                    } else if s.PowerSetting == GUID_ACTIVE_POWERSCHEME {
                        push(Ev::Plan);
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE => session(w.0 as u32).iter().cloned().for_each(push),
            WM_QUERYENDSESSION => {
                smooth_platform::clipboard::lend::hurry();
                push(Ev::Ending);
                return LRESULT(1);
            }
            WM_ENDSESSION if w.0 != 0 => {
                let (time, since) = (std::time::Duration::from_secs(2), std::time::Instant::now());
                // It may also be only the package that has to go. Then its guard has to hear of it too, and nothing comes after this.
                if package::inside() {
                    smooth_platform::leaving::give_back(time)
                } else {
                    smooth_platform::taskbar::give_back(time)
                }
                crate::disk::finish_for_shutdown();
                // Windows ends whoever takes five seconds.
                smooth_platform::clipboard::lend::all_back(std::time::Duration::from_millis(4500).saturating_sub(since.elapsed()));
            }
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_FULLSCREENAPP and friends: look at the windows again.
            STRIP => push(Ev::Strip(w.0 == 2)),
            _ if m == shell && shell != 0 && w.0 == HSHELL_GETMINRECT as usize => return min_rect(me, l),
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if m == explorer && explorer != 0 => push(Ev::Explorer),
            _ if m == call && call != 0 => {
                let of = |c: &Call| *c as usize == w.0;
                push(Ev::Call([Call::Quit, Call::MakeWay].into_iter().find(of).unwrap_or(Call::Show)));
            }
            _ if m == follow && follow != 0 => {
                use crate::heir::{Far, Step};
                let Some(step) = [Step::Begin, Step::Look, Step::Keys, Step::Done].into_iter().find(|s| *s as usize == w.0) else { return LRESULT(0) };
                if step == Step::Begin && ANSWER.get().0 == 0 {
                    ANSWER.set((Far::Waits as isize, l.0 as u32));
                }
                // One at a time.
                if ANSWER.get().1 != l.0 as u32 {
                    return LRESULT(Far::Waits as isize);
                }
                if step != Step::Look {
                    push(Ev::Follow(step, l.0 as u32));
                }
                return LRESULT(ANSWER.get().0);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// Hand out a message. Windows keeps the thread for itself while somebody moves or resizes a window or has its menu
/// open. `turn` is called then, so that the bar goes on and the window is painted at its new size.
pub fn dispatch(m: &MSG, turn: &mut dyn FnMut()) {
    let turn: *mut (dyn FnMut() + '_) = turn;
    // It is forgotten again before this returns, and nobody else can use `turn` until then.
    PUMP.set(Some(unsafe { std::mem::transmute::<*mut (dyn FnMut() + '_), *mut (dyn FnMut() + 'static)>(turn) }));
    unsafe {
        let _ = TranslateMessage(m);
        DispatchMessageW(m);
    }
    PUMP.set(None);
}
fn pump() {
    // Taken out meanwhile: what it does may send messages, too.
    if let Some(turn) = PUMP.take() {
        unsafe { (*turn)() };
        PUMP.set(Some(turn));
    }
}
const PUMPING: usize = 7;

fn dpi(h: HWND) -> i32 {
    unsafe { GetDpiForWindow(h) }.max(96) as i32
}
/// The width of the edges to pull, for this window.
fn edge(h: HWND) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXFRAME, dpi(h) as u32) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi(h) as u32) }
}

/// An ordinary window without the frame of Windows. Everything about being a window is left to Windows, and what
/// happens inside goes the way of all others.
unsafe extern "system" fn own_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if heard(m, w) {
            return LRESULT(0);
        }
        let me = id(h);
        match m {
            // No frame: all of the window is ours. Maximised it hangs over the edges of the screen by the width of one.
            WM_NCCALCSIZE if w.0 != 0 => {
                if IsZoomed(h).as_bool() {
                    let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let e = edge(h);
                    (r.left, r.top, r.right, r.bottom) = (r.left + e, r.top + e, r.right - e, r.bottom - e);
                }
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let mut p = POINT { x: (l.0 & 0xffff) as i16 as i32, y: (l.0 >> 16 & 0xffff) as i16 as i32 };
                let mut r = RECT::default();
                let _ = (ScreenToClient(h, &mut p), GetClientRect(h, &mut r));
                // Narrower than usual, as they lie inside.
                let e = if IsZoomed(h).as_bool() { 0 } else { 6 * dpi(h) / 96 };
                let to = TITLE.with_borrow(|(title, holes)| part((p.x, p.y), (r.right, r.bottom), e, *title, holes));
                return LRESULT(match to {
                    Part::Title => HTCAPTION,
                    Part::Inside => HTCLIENT,
                    Part::Edge(-1, -1) => HTTOPLEFT,
                    Part::Edge(1, -1) => HTTOPRIGHT,
                    Part::Edge(-1, 1) => HTBOTTOMLEFT,
                    Part::Edge(1, 1) => HTBOTTOMRIGHT,
                    Part::Edge(-1, _) => HTLEFT,
                    Part::Edge(1, _) => HTRIGHT,
                    Part::Edge(_, -1) => HTTOP,
                    Part::Edge(..) => HTBOTTOM,
                } as isize);
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let (k, (x, y)) = (dpi(h) as f32 / 96.0, LEAST.get());
                // On a small screen it has to fit all the same.
                let room = work(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize).unwrap_or_default();
                (i.ptMinTrackSize.x, i.ptMinTrackSize.y) = ((x * k).min(room.w) as i32, (y * k).min(room.h) as i32);
            }
            WM_ERASEBKGND => return LRESULT(1),
            // Without -1 Windows would draw its own title bar here.
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_ACTIVATE => push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize)),
            WM_CLOSE => {
                push(Ev::Close(me));
                return LRESULT(0);
            }
            // Alt alone would go looking for a menu bar and take the keys with it.
            WM_SYSCOMMAND if w.0 & 0xfff0 == SC_KEYMENU as usize && l.0 == 0 => return LRESULT(0),
            // Alt+F4 and Alt+Space are for Windows, Shift+F10 is for us.
            WM_SYSKEYDOWN => {
                if w.0 == VK_F10.0 as usize {
                    push(Ev::Key(w.0 as u16));
                }
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff != HTCLIENT => {}
            WM_WINDOWPOSCHANGED => {
                push(Ev::Placed(me));
                let sized = !(*(l.0 as *const WINDOWPOS)).flags.contains(SWP_NOSIZE);
                let r = DefWindowProcW(h, m, w, l);
                if sized {
                    pump();
                }
                return r;
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Placed(me));
                return LRESULT(0);
            }
            WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
                SetTimer(Some(h), PUMPING, 15, None);
            }
            WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                let _ = KillTimer(Some(h), PUMPING);
                push(Ev::Placed(me));
            }
            WM_TIMER if w.0 == PUMPING => {
                pump();
                return LRESULT(0);
            }
            // What the whole system hears, the windows of the bar hear as well.
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_POWERBROADCAST | WM_MOUSEACTIVATE | WM_SYSKEYUP | WM_SYSCHAR | WM_SYSCOMMAND => {}
            _ => return proc(h, m, w, l),
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// For the pictures that float over the screens. Whatever is said to all windows the bar hears itself, and that one of these is on a screen
/// with another scale now is no news about the screens.
unsafe extern "system" fn afloat_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_TIMECHANGE | WM_POWERBROADCAST | WM_QUERYENDSESSION | WM_ENDSESSION | WM_ACTIVATE | WM_GETOBJECT => DefWindowProcW(h, m, w, l),
            _ => proc(h, m, w, l),
        }
    }
}

pub const CLASS: PCWSTR = w!("ButterSmoothShell");
const AFLOAT: PCWSTR = w!("ButterSmoothPicture");
const OWN: PCWSTR = w!("ButterSmoothSettings");
pub const HOST: PCWSTR = w!("ButterSmoothShellHost");

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message(), follow_message()]);
        for name in [CLASS, HOST, OWN, AFLOAT] {
            let proc = if name == OWN {
                own_proc
            } else if name == AFLOAT {
                afloat_proc
            } else {
                proc
            };
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// Instances with different data are different programs.
fn home() -> HSTRING {
    smooth_platform::util::data_dir().as_os_str().into()
}
/// Whether changes of the session are told to us.
static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the session is locked. Asked once, after `host`, so that no change falls between. Not locked where Windows does not say,
/// or would not tell of the unlock.
pub fn locked_now() -> bool {
    if !TOLD.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let (mut buf, mut bytes) = (PWSTR::null(), 0);
    unsafe {
        if WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut bytes).is_err() {
            return false;
        }
        let info = buf.0.cast::<WTSINFOEXW>();
        let flags = (!info.is_null() && bytes as usize >= size_of::<WTSINFOEXW>() && (*info).Level == 1).then(|| (*info).Data.WTSInfoExLevel1.SessionFlags);
        WTSFreeMemory(buf.0.cast());
        says_locked(flags)
    }
}
/// What `SessionFlags` says: 0 is locked, 1 is not, anything else is that it does not know.
fn says_locked(flags: Option<i32>) -> bool {
    flags == Some(0)
}
/// The window that hears about the system. Never shown.
pub fn host() -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        let _ = RegisterShellHookWindow(h);
        for what in [GUID_CONSOLE_DISPLAY_STATE, GUID_ACTIVE_POWERSCHEME] {
            let _ = RegisterPowerSettingNotification(h.into(), &what, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        TOLD.store(WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION).is_ok(), std::sync::atomic::Ordering::Relaxed);
        // Another instance may run without our rights, or with more.
        for m in [call_message(), follow_message()] {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        smooth_platform::clipboard::watch(id(h));
        Ok(id(h))
    }
}

/// A pair of windows for one screen: one covering it that shows things and lets every click through,
/// and one invisible window sized tightly to its active region so fullscreen detectors (such as live
/// wallpaper engines and Windows itself) do not mistake a focused panel for a fullscreen app.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA);
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::NAME), WS_POPUP, x, y, 1, 1, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        SetWindowRgn(input, Some(CreateRectRgn(0, 0, 0, 0)), false);
        for h in [show, input] {
            // They cover the whole screen, but are not a program in full screen. Without this mark Windows takes them for one,
            // turns on "do not disturb" by itself, and notifications arrive without a sound.
            let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
/// One window over a whole screen that takes every click there, for as long as something of that screen is chosen. Not shown yet.
pub fn veil(x: i32, y: i32, w: i32, h: i32) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let how = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_LAYERED;
        let v = CreateWindowExW(how, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(v, COLORREF(0), 255, LWA_ALPHA);
        // As for the windows of the bar.
        let _ = SetPropW(v, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        let on = BOOL(1);
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(v, windows::Win32::Graphics::Dwm::DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        Ok(id(v))
    }
}
/// What the pictures that float over a screen are seen in: it covers the screen and lets every click through. Not shown yet.
pub fn air(x: i32, y: i32, w: i32, h: i32) -> Result<isize> {
    unsafe {
        let v = afloat(WS_EX_TRANSPARENT | WS_EX_LAYERED, (x, y, w, h))?;
        let _ = SetLayeredWindowAttributes(hwnd(v), COLORREF(0), 255, LWA_ALPHA);
        Ok(v)
    }
}
/// And what one of them is taken hold of by, no larger than that. Nothing is seen in it. Not shown yet.
pub fn handle() -> Result<isize> {
    unsafe {
        let h = afloat(Default::default(), (0, 0, 1, 1))?;
        SetWindowRgn(hwnd(h), Some(CreateRectRgn(0, 0, 0, 0)), false);
        Ok(h)
    }
}
unsafe fn afloat(more: WINDOW_EX_STYLE, (x, y, w, h): (i32, i32, i32, i32)) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let how = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | more;
        let v = CreateWindowExW(how, AFLOAT, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        // As for the windows of the bar.
        let _ = SetPropW(v, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        let on = BOOL(1);
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(v, windows::Win32::Graphics::Dwm::DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        Ok(id(v))
    }
}
/// Right under the lower one of these, or above all others.
pub fn below(h: isize, over: &[isize]) {
    unsafe {
        let mut at = GetTopWindow(None).ok();
        let mut last = HWND_TOPMOST;
        let mut left = over.len();
        while let Some(w) = at.filter(|_| left > 0) {
            if over.contains(&id(w)) {
                (last, left) = (w, left - 1);
            }
            at = GetWindow(w, GW_HWNDNEXT).ok();
        }
        let _ = SetWindowPos(hwnd(h), Some(last), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
/// Nobody who takes a picture of the screen gets this window on it, from the first moment it is seen, or that is over again. Whether
/// Windows does that.
pub fn unseen(h: isize, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(hwnd(h), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }.is_ok()
}
/// Clicks end at it again, see `through`.
pub fn solid(h: isize) {
    unsafe {
        let was = GetWindowLongW(hwnd(h), GWL_EXSTYLE);
        SetWindowLongW(hwnd(h), GWL_EXSTYLE, was & !(WS_EX_TRANSPARENT.0 as i32));
    }
}
/// From now on every click goes through it.
pub fn through(h: isize) {
    unsafe {
        let how = GetWindowLongW(hwnd(h), GWL_EXSTYLE);
        SetWindowLongW(hwnd(h), GWL_EXSTYLE, how | WS_EX_TRANSPARENT.0 as i32);
    }
}
/// An ordinary window: it can be moved, covered, minimised and closed, and is in the lists of open windows. Not shown yet.
pub fn own(title: &str, r: Rect) -> Result<isize> {
    use windows::Win32::Graphics::Dwm::*;
    use windows::Win32::UI::Controls::MARGINS;
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let style = WS_OVERLAPPEDWINDOW;
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, OWN, &HSTRING::from(title), style, r.x as i32, r.y as i32, r.w as i32, r.h as i32, None, None, Some(hi.into()), None)?;
        // The icon of the program, for whoever asks a window for its own.
        for (kind, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let px = GetSystemMetricsForDpi(size, dpi(h) as u32);
            if let Ok(i) = LoadImageW(Some(hi.into()), PCWSTR(1 as _), IMAGE_ICON, px, px, LR_SHARED) {
                SendMessageW(h, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize)));
            }
        }
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as _, 4);
        // Without a bit of frame there would be no shadow.
        let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cyTopHeight: 1, ..Default::default() });
        // Now that it exists it can be told that it has no frame.
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        Ok(id(h))
    }
}
/// What it can be held by, in pixels.
pub fn hold_by(title: i32, buttons: Vec<Rect>) {
    TITLE.set((title, buttons));
}
/// How small it may get, in units of Windows.
pub fn least(size: (f32, f32)) {
    LEAST.set(size);
}
pub fn name(h: isize, title: &str) {
    unsafe {
        let _ = SetWindowTextW(hwnd(h), &HSTRING::from(title));
    }
}
/// The line Windows draws around it goes with the rest.
pub fn dark(h: isize, on: bool) {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let on = BOOL::from(on);
        let _ = DwmSetWindowAttribute(hwnd(h), DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
    }
}
/// Where the inside of a window is on the desktop.
pub fn client(h: isize) -> Rect {
    unsafe {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        let _ = (GetClientRect(hwnd(h), &mut r), ClientToScreen(hwnd(h), &mut p));
        smooth_core::rect(p.x as f32, p.y as f32, r.right as f32, r.bottom as f32)
    }
}
/// Pixels for one of the usual units, on the screen it is on.
pub fn scale(h: isize) -> f32 {
    dpi(hwnd(h)) as f32 / 96.0
}
pub fn minimized(h: isize) -> bool {
    unsafe { IsIconic(hwnd(h)).as_bool() }
}
/// Where it is when it is neither minimised nor maximised, and whether it would be maximised.
pub fn resting(h: isize) -> Option<(Rect, bool)> {
    unsafe {
        let w = hwnd(h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        let (mut r, big) = (p.rcNormalPosition, IsZoomed(w).as_bool() || IsIconic(w).as_bool() && p.flags.contains(WPF_RESTORETOMAXIMIZED));
        // That counts from the corner of the space for windows.
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut i).as_bool() {
            let (x, y) = (i.rcWork.left - i.rcMonitor.left, i.rcWork.top - i.rcMonitor.top);
            (r.left, r.top, r.right, r.bottom) = (r.left + x, r.top + y, r.right + x, r.bottom + y);
        }
        Some((smooth_core::rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32), big))
    }
}
pub fn put(h: isize, r: Rect) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}
/// Show it, and from the taskbar as well. `true`: over the whole screen.
pub fn appear(h: isize, big: bool, hands_off: bool) {
    unsafe {
        let how = match (hands_off, minimized(h)) {
            (true, _) => SW_SHOWNOACTIVATE,
            (_, true) => SW_RESTORE,
            _ if big => SW_SHOWMAXIMIZED,
            _ => SW_SHOW,
        };
        let _ = ShowWindow(hwnd(h), how);
    }
}
pub fn shrink(h: isize, hands_off: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if hands_off { SW_SHOWMINNOACTIVE } else { SW_MINIMIZE });
    }
}
/// The space for windows on a screen.
pub fn work(monitor: isize) -> Option<Rect> {
    unsafe {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let r = GetMonitorInfoW(HMONITOR(monitor as _), &mut i).as_bool().then_some(i.rcWork)?;
        Some(smooth_core::rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32))
    }
}
/// Move and resize a window without activating or redrawing it.
pub fn place(h: isize, x: i32, y: i32, w: i32, h_px: i32) {
    unsafe {
        let _ = SetWindowPos(hwnd(h), None, x, y, w, h_px, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOOWNERZORDER);
    }
}
/// Where a window is: its corner and its size.
pub fn place_of(h: isize) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok()?;
    Some((r.left, r.top, r.right - r.left, r.bottom - r.top))
}
/// Let the window take clicks in these rounded boxes (`left, top, right, bottom, radius`) only.
pub fn region(input: isize, origin: (i32, i32), boxes: &[(i32, i32, i32, i32, i32)]) {
    region_in(input, origin, boxes, None);
}
/// The same, and only as far as they lie in these (`left, top, right, bottom`).
pub fn region_in(input: isize, origin: (i32, i32), boxes: &[(i32, i32, i32, i32, i32)], within: Option<&[(i32, i32, i32, i32)]>) {
    let (ox, oy) = origin;
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for (l, t, r, b, q) in boxes {
            let one = CreateRoundRectRgn(*l - ox, *t - oy, *r - ox + 1, *b - oy + 1, *q * 2, *q * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        if let Some(within) = within {
            let bounds = CreateRectRgn(0, 0, 0, 0);
            for (l, t, r, b) in within {
                let one = CreateRectRgn(*l - ox, *t - oy, *r - ox, *b - oy);
                CombineRgn(Some(bounds), Some(bounds), Some(one), RGN_OR);
                let _ = DeleteObject(one.into());
            }
            CombineRgn(Some(all), Some(all), Some(bounds), RGN_AND);
            let _ = DeleteObject(bounds.into());
        }
        SetWindowRgn(hwnd(input), Some(all), false);
    }
}
/// Whether a click at this point of the desktop would be for that window, if nothing lay over it.
#[cfg(test)]
pub fn takes(input: isize, (x, y): (i32, i32)) -> bool {
    unsafe {
        let mut r = RECT::default();
        let rgn = CreateRectRgn(0, 0, 0, 0);
        let there = is_visible(input) && GetWindowRect(hwnd(input), &mut r).is_ok() && GetWindowRgn(hwnd(input), rgn) != RGN_ERROR;
        let takes = there && x >= r.left && x < r.right && y >= r.top && y < r.bottom && PtInRegion(rgn, x - r.left, y - r.top).as_bool();
        let _ = DeleteObject(rgn.into());
        takes
    }
}
pub fn visible(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub fn is_visible(h: isize) -> bool {
    unsafe { IsWindowVisible(hwnd(h)).as_bool() }
}
/// In front of everything but an open menu.
pub fn raise(h: isize) {
    let behind = |other: HWND| unsafe { SetWindowPos(hwnd(h), Some(other), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    // It may have closed meanwhile.
    if !smooth_platform::wins::menu().is_some_and(|m| behind(hwnd(m)).is_ok()) {
        let _ = behind(HWND_TOPMOST);
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
pub fn cursor_confined() -> bool {
    unsafe {
        let mut r = RECT::default();
        GetClipCursor(&mut r).is_ok() && (r.right - r.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || r.bottom - r.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}
pub fn release_cursor() {
    unsafe {
        let _ = ClipCursor(None);
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::foreground(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
/// How many milliseconds ago Windows was told of what is being done now.
pub fn waited() -> u32 {
    let ago = unsafe { windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(GetMessageTime() as u32) };
    if ago > i32::MAX as u32 {
        0
    } else {
        ago
    }
}
pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
unsafe fn ime_string(c: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let bytes = ImmGetCompositionStringW(c, kind, None, 0);
        if bytes < 0 {
            return None;
        }
        if bytes == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(c, kind, Some(buf.as_mut_ptr() as *mut _), bytes as u32);
        if got < 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}
fn utf16_to_char_offset(s: &str, utf16_pos: usize) -> usize {
    let mut units = 0;
    for (i, ch) in s.chars().enumerate() {
        if units >= utf16_pos {
            return i;
        }
        units += ch.len_utf16();
    }
    s.chars().count()
}
unsafe fn ime_cursor(c: HIMC, text: &str) -> usize {
    let pos = unsafe { ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0) };
    if pos <= 0 {
        0
    } else {
        utf16_to_char_offset(text, pos as usize)
    }
}
/// Tell the input method where the caret is, so its candidate window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height + 3 } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}
/// Cancel any active input-method composition on this window.
pub fn cancel_ime(h: isize) {
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let _ = ImmNotifyIME(c, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Whether an instance is running and has come far enough to be spoken to.
pub fn there() -> bool {
    unsafe { FindWindowW(HOST, &home()).is_ok() }
}
/// Another copy with the same data, or with those this one is to take over: its window that hears about the system, and its number.
/// Until 0.1.0 that window had another name, which it shares with the program this one was made from.
pub fn other() -> Option<(isize, u32)> {
    // The package asks before it does anything about those.
    let before = || if package::inside() { Err(Error::empty()) } else { old() };
    let h = unsafe { FindWindowW(HOST, &home()) }.or_else(|_| before()).ok()?;
    Some((id(h), smooth_platform::wins::pid(h)))
}
fn old() -> Result<HWND> {
    unsafe { FindWindowW(before::HOST, &HSTRING::from(before::dir().as_os_str())) }
}
/// The version beside this package, today's or one from before 0.1.0: its window and its number. Not ours that stands for it.
pub fn neighbour() -> Option<(isize, u32)> {
    let dir = package::neighbour()?;
    let found = |h: HWND| (id(h), smooth_platform::wins::pid(h));
    let own = |p: u32| p == std::process::id() || unsafe { FindWindowW(HOST, &home()) }.is_ok_and(|h| smooth_platform::wins::pid(h) == p);
    let today = unsafe { FindWindowW(HOST, &HSTRING::from(dir.as_os_str())) }.ok().map(found).filter(|n| !own(n.1));
    today.or_else(|| old().ok().map(found).filter(|n| of_ours(n.1)))
}
/// Ask it to leave.
pub fn quit_neighbour() -> Option<u32> {
    let (h, pid) = neighbour()?;
    tell(h, Call::Quit).then_some(pid)
}
/// While the package runs it answers for the version beside it: whoever starts that one gets this one.
pub fn stand_for_neighbour() {
    let Some(dir) = package::neighbour() else { return };
    unsafe {
        let hi = GetModuleHandleW(None).unwrap_or_default();
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &HSTRING::from(dir.as_os_str()), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        BORN.set(Some(std::time::Instant::now()));
        SetWindowLongPtrW(h, GWLP_WNDPROC, stands_in as *const () as isize);
        let _ = ChangeWindowMessageFilterEx(h, call_message(), MSGFLT_ALLOW, None);
    }
}
/// Both may start with Windows. Then nobody has called for the settings.
const BOTH_START: std::time::Duration = std::time::Duration::from_secs(60);
thread_local!(static BORN: Cell<Option<std::time::Instant>> = const { Cell::new(None) });
unsafe extern "system" fn stands_in(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m != 0 && m == call_message() {
        let young = BORN.get().is_some_and(|b| b.elapsed() < BOTH_START);
        match w.0 {
            // It cannot take over from us: it knows nothing of our data, and would find the taskbar hidden.
            n if n == Call::Quit as usize || n == Call::MakeWay as usize => push(Ev::Call(Call::Quit)),
            _ if !young => push(Ev::Call(Call::Show)),
            _ => {}
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn is_old(host: isize) -> bool {
    smooth_platform::wins::class(hwnd(host)) == "SmoothShellHost"
}
/// An earlier version of this program runs, and not the one it was made from.
pub fn earlier() -> bool {
    if package::inside() {
        return package::neighbour().is_some() && old().is_ok_and(|h| of_ours(smooth_platform::wins::pid(h)));
    }
    other().is_some_and(|(h, pid)| is_old(h) && of_ours(pid))
}
/// The one it was made from runs. It is somebody else's, and nothing here ends it unless the user has said that this one is to follow.
pub fn original() -> bool {
    other().is_some_and(|(h, pid)| is_old(h) && !of_ours(pid))
}
fn of_ours(pid: u32) -> bool {
    smooth_platform::util::process_path(pid).is_some_and(|p| before::ours(p.as_ref()))
}
/// Ask the copy before this one, and wait for what it says. 0: it does not know what this is about, or does not answer.
pub fn ask(host: isize, step: crate::heir::Step) -> isize {
    let mut said = 0;
    let m = if is_old(host) { unsafe { RegisterWindowMessageW(before::FOLLOW) } } else { follow_message() };
    unsafe { SendMessageTimeoutW(hwnd(host), m, WPARAM(step as usize), LPARAM(std::process::id() as isize), SMTO_ABORTIFHUNG, 5000, Some(&mut said)) };
    said as isize
}
/// What to say to the copy that takes over. 0 when there is none any more.
pub fn answer(n: isize) {
    let (_, pid) = ANSWER.get();
    ANSWER.set((n, if n == 0 { 0 } else { pid }));
    let _ = unsafe { AllowSetForegroundWindow(pid) };
}
/// Send a request to the instance that is already running.
pub fn call(c: Call) -> Option<u32> {
    let (h, pid) = other()?;
    tell(h, c).then_some(pid)
}
pub fn tell(h: isize, c: Call) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let m = if is_old(h) { RegisterWindowMessageW(before::CALL) } else { call_message() };
        PostMessageW(Some(hwnd(h)), m, WPARAM(c as usize), LPARAM(0)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_listened_to_who_has_left_the_session() {
        for how in [WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOGOFF] {
            assert!(session(how).contains(&Ev::Away), "{how}");
        }
        assert!(session(WTS_SESSION_LOCK).contains(&Ev::Locked(true)) && session(WTS_SESSION_UNLOCK).contains(&Ev::Locked(false)));
    }
    #[test]
    fn only_a_clear_answer_means_locked() {
        assert!(says_locked(Some(0)));
        assert!(!says_locked(Some(1)) && !says_locked(Some(-1)) && !says_locked(None));
    }
    #[test]
    fn an_open_menu_stays_in_front_and_nothing_else_does() {
        // Far off the screen, and never active.
        let make = |class: PCWSTR| unsafe {
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(ex, class, w!(""), WS_POPUP, -32000, -32000, 50, 50, None, None, None, None).unwrap();
            visible(id(h), true);
            id(h)
        };
        let above = |a: isize, b: isize| unsafe {
            let mut h = hwnd(b);
            while let Ok(p) = GetWindow(h, GW_HWNDPREV) {
                if p == hwnd(a) {
                    return true;
                }
                h = p;
            }
            false
        };
        let on_top = |h: isize| unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 };
        let (show, input, other, menu) = (make(w!("Static")), make(w!("Static")), make(w!("Static")), make(w!("#32768")));
        raise(other);
        raise(show);
        raise(input);
        assert!(above(menu, input) && above(input, show) && above(show, other), "behind the menu, and in front of the rest");
        assert!(on_top(show) && on_top(input));
        destroy(menu);
        raise(other);
        raise(show);
        raise(input);
        assert!(above(input, show) && above(show, other) && on_top(input));
        [show, input, other].into_iter().for_each(destroy);
    }
    #[test]
    fn tiny_steps_of_a_touchpad_add_up_and_a_turn_stays_apart() {
        let mut q = VecDeque::new();
        (0..120).for_each(|_| line_up(&mut q, Ev::Wheel(1, -1, 20, 30)));
        line_up(&mut q, Ev::Wheel(1, 3, 20, 30));
        line_up(&mut q, Ev::Wheel(1, 4, 21, 30));
        line_up(&mut q, Ev::Wheel(2, 4, 21, 30));
        assert_eq!(Vec::from(q), [Ev::Wheel(1, -120, 20, 30), Ev::Wheel(1, 3, 20, 30), Ev::Wheel(1, 4, 21, 30), Ev::Wheel(2, 4, 21, 30)]);
        let one = travel(-1, 3, 92.0, 500.0);
        assert!(one > 0.0 && one < 1.0 && (one * 120.0 - 92.0).abs() < 0.01, "less than a unit still counts");
    }
    #[test]
    fn the_wheel_goes_as_far_as_windows_is_told() {
        let notch = |lines, view| -travel(120, lines, 92.0, view);
        assert_eq!((notch(3, 500.0), notch(3, 40.0)), (92.0, 92.0), "as ever");
        assert_eq!((notch(6, 500.0), notch(0, 500.0)), (184.0, 0.0));
        assert_eq!((notch(u32::MAX, 500.0), notch(100, 350.0)), (500.0, 350.0));
    }
    #[test]
    fn utf16_cursor_handles_cjk_and_surrogates() {
        assert_eq!(utf16_to_char_offset("hai'hao", 3), 3);
        assert_eq!(utf16_to_char_offset("明天下午", 2), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 3), 2);
        assert_eq!(utf16_to_char_offset("a😀b", 4), 3);
        assert_eq!(utf16_to_char_offset("a😀b", 99), 3);
    }
}
