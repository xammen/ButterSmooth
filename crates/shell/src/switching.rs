// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab in the whole program, on a desktop nobody sees and with windows of its own: every way to use it, and how long it
//! takes from a key to what the compositor gets. The keys come as the hook sends them; the hook itself is tried in `keys.rs`.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast switching:: -- --ignored --nocapture --test-threads=1`
use crate::app::{file, App, Run, Tick};
use crate::overlay::{Side, Slot};
use crate::parting::{How, Stays};
use crate::state::{Act, State, What};
use crate::ui::Role;
use crate::win::{self, Button, Ev};
use smooth_compose::tally::{self, What as Did};
use smooth_core::config::{AltTabOf, BarStyle, Config, Edge, Glass, Hide, Island};
use smooth_platform::keys::{Key, SWITCHING};
use smooth_platform::util::{hwnd, id, Monitor};
use smooth_platform::wins;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{w, HSTRING, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

const TITLES: [&str; 6] = ["Annecy in a weekend", "Tart with leeks", "Pictures", "Packing list", "The Quiet Hours", "cargo build"];

fn begin(name: PCWSTR, change: impl Fn(&mut Config)) -> Option<(windows::System::DispatcherQueueController, App)> {
    std::env::var_os("SMOOTH_HOME")?;
    let queue = unsafe {
        let desk = CreateDesktopW(name, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let screen = |n: i32, w, h, scale| Monitor { id: n as isize, name: String::new(), x: -30000 + n * 5000, y: -20000, w, h, scale, primary: n == 1 };
    if crate::bench::SCREENS.with_borrow(|s| s.is_empty()) {
        crate::bench::SCREENS.set(vec![screen(1, 2560, 1440, 1.25), screen(2, 1920, 1080, 1.0), screen(3, 3840, 2160, 1.5)]);
    }
    let _ = std::fs::create_dir_all(smooth_platform::util::data_dir());
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), true, false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex, c.resume.on) = (false, false, false);
    c.bar.order = vec![Island::Apps, Island::Memory, Island::Cpu, Island::Network, Island::Disk, Island::System, Island::Status];
    change(&mut c);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    // The thread that looks for windows would do so on the desktop of whoever sits here. In here only `App::windows` looks.
    a.list = std::sync::mpsc::channel().0;
    a.run_for(1500);
    // The real screens may sleep while this runs, and then nothing is made ready.
    win::push(Ev::Visible(true));
    a.windows();
    a.run_for(100);
    Some((queue, a))
}
/// Windows as programs have them. The first one is the one in front.
fn open(n: usize) -> Vec<isize> {
    let one = |i: usize| unsafe {
        let title = HSTRING::from(if i < TITLES.len() { TITLES[i].to_string() } else { format!("{} number {i}", TITLES[i % TITLES.len()]) });
        let h = CreateWindowExW(Default::default(), w!("STATIC"), &title, WS_OVERLAPPEDWINDOW, 40 * i as i32, 40, 640, 400, None, None, None, None).unwrap();
        let _ = ShowWindow(h, if i == 3 { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE });
        id(h)
    };
    let mut all: Vec<isize> = (0..n).rev().map(one).collect();
    all.reverse();
    all
}
fn tab(a: &mut App, back: bool) {
    let new = !SWITCHING.swap(true, SeqCst);
    a.key(Key::Switch { back, new });
}
fn done(a: &mut App, k: Key) {
    assert!(a.st.switch.iter().all(|h| wins::pid(hwnd(*h)) == std::process::id()), "none of these belongs to anybody else");
    SWITCHING.store(false, SeqCst);
    a.key(k);
}
fn shows(a: &App) -> bool {
    let at = a.shown.panel.as_ref().filter(|p| p.what == What::Switch).map(|p| p.monitor);
    for s in &a.screens {
        let on = at == Some(s.m.id);
        assert_eq!(s.surface(Slot::Centre).is_some(), on, "only one screen shows them, and that one does");
        let row = on && s.side == Side::Here && !a.st.switch.is_empty();
        assert_eq!((s.surface(Slot::Sheet).is_some(), s.windows_at().is_some()), (row, row), "and its bar, if it has one");
        assert_eq!(s.hanging().1, on, "live pictures are seen with the panel only");
        if !on {
            continue;
        }
        // Both have the same windows in the same order, and the same one is chosen.
        for slot in [Some(Slot::Centre), row.then_some(Slot::Sheet)].into_iter().flatten() {
            let all = &s.surface(slot).unwrap().page.out.spots;
            let of = |s: &crate::ui::Spot| matches!(s.act, Act::Window(_)).then(|| (matches!(s.act, Act::Window(h) if Some(&h) == a.st.switch.get(a.st.selected)), s.role));
            assert!(all.iter().filter_map(of).all(|(at, role)| role == Role::Radio(at)), "{slot:?} has another one chosen");
            let all: Vec<isize> = all.iter().filter_map(|s| if let Act::Window(h) = s.act { Some(h) } else { None }).collect();
            assert_eq!(all, a.st.switch, "{slot:?}");
        }
    }
    at.is_some()
}
fn chosen(a: &App) -> isize {
    a.st.switch[a.st.selected]
}
/// Where a window is in the bar or in the panel, in pixels of the desktop.
fn place(a: &App, slot: Slot, h: isize) -> (isize, i32, i32) {
    let s = a.screens.iter().find(|s| s.surface(slot).is_some()).expect("nothing is shown");
    let f = s.surface(slot).unwrap();
    let r = f.page.out.spots.iter().find(|s| matches!(s.act, Act::Window(x) if x == h)).expect("it is not there").r.offset(f.rect.x, f.rect.y);
    (s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
}

#[test]
#[ignore = "needs a desktop"]
fn every_way_through_the_windows() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothSwitch"), |_| {}) else { return };
    let mut all = open(6);
    a.run_for(400);
    // A quick press goes to the one before and shows nothing.
    a.key(Key::Alt);
    a.run_for(20);
    assert!(!shows(&a) && a.st.switch.is_empty() && a.panel().is_none(), "to be ready is no news");
    tab(&mut a, false);
    let order = a.st.switch.clone();
    assert_eq!(order.len(), 6, "{order:?}");
    assert!(all.iter().all(|h| order.contains(h)));
    a.run_for(20);
    assert!(!shows(&a) && a.waiting(Tick::Switcher));
    done(&mut a, Key::SwitchDone);
    a.run_for(150);
    assert!(!shows(&a) && !a.waiting(Tick::Switcher) && a.st.switch.is_empty());

    // Held, it shows them, and the bar makes room.
    tab(&mut a, false);
    let first = chosen(&a);
    a.run_for(140);
    assert!(shows(&a));
    let s = a.screens.iter().find(|s| s.windows_at().is_some()).unwrap();
    let at = s.windows_at().unwrap().clone();
    assert!(!at.whole && at.covers.contains(&Island::Apps), "{at:?}");
    let marks = s.surface(Slot::Sheet).unwrap().page.out.mark.is_some();
    assert!(marks);
    // The keys.
    let step = |a: &App, by: isize| a.st.switch[(a.st.selected as isize + by).rem_euclid(a.st.switch.len() as isize) as usize];
    assert_eq!(a.st.selected, 0, "the one before is first");
    let rows = |a: &App, down| crate::views::overview::plan(&a.st, a.screens.iter().find(|s| s.windows_at().is_some()).unwrap().ctx).beside(a.st.selected, down);
    for (k, by) in [(None, 1), (Some(VK_RIGHT), 1), (Some(VK_LEFT), -1), (Some(VK_DOWN), 0), (Some(VK_UP), 0)] {
        let to = if by == 0 { a.st.switch[rows(&a, k == Some(VK_DOWN))] } else { step(&a, by) };
        match k {
            None => tab(&mut a, false),
            Some(k) => a.key(Key::SwitchKey(k.0)),
        }
        a.settle();
        assert!(shows(&a));
        assert_eq!(chosen(&a), to);
    }
    let to = step(&a, -1);
    tab(&mut a, true);
    assert_eq!(chosen(&a), to);
    a.key(Key::SwitchKey(VK_END.0));
    assert_eq!(a.st.selected, 5);
    tab(&mut a, false);
    assert_eq!(a.st.selected, 0, "around the end");
    // The wheel, wherever the pointer is.
    let (h, x, y) = place(&a, Slot::Sheet, first);
    // It lay there when the windows came.
    a.switch_cursor = Some((x, y));
    win::push(Ev::Wheel(h, -120, x, y));
    a.run_for(30);
    assert_eq!(a.st.selected, 1, "one notch is one window");
    for _ in 0..4 {
        win::push(Ev::Wheel(h, 30, x, y));
    }
    a.run_for(30);
    assert_eq!(a.st.selected, 0, "as is a touchpad's worth of one");
    let (h, x, y) = place(&a, Slot::Centre, first);
    a.switch_cursor = Some((x, y));
    win::push(Ev::Wheel(h, -120, x, y));
    a.run_for(30);
    assert_eq!(a.st.selected, 1, "over the pictures as well");
    // Pointing chooses only once the pointer has moved, in the bar as in the panel.
    let far = *a.st.switch.last().unwrap();
    for slot in [Slot::Sheet, Slot::Centre] {
        a.key(Key::SwitchKey(VK_HOME.0));
        tab(&mut a, false);
        let (h, x, y) = place(&a, slot, far);
        let from = a.last;
        a.switch_cursor = Some((x, y));
        win::push(Ev::Move(h, x, y));
        a.run_for(60);
        assert_eq!(a.st.selected, 1, "it lay there before, {from:?}");
        win::push(Ev::Move(h, x + 8, y));
        a.run_for(60);
        assert!(shows(&a));
        assert_eq!(chosen(&a), far, "{slot:?}");
    }
    // Del closes the chosen one, and the others stay.
    a.key(Key::SwitchKey(VK_DELETE.0));
    a.run_for(250);
    a.windows();
    a.run_for(50);
    assert!(shows(&a) && !wins::exists(far) && a.st.switch.len() == 5 && !a.st.switch.contains(&far), "{} {} {:?}", shows(&a), wins::exists(far), a.st.switch);
    all.retain(|h| *h != far);
    // Escape leaves everything as it was.
    done(&mut a, Key::SwitchCancel);
    a.run_for(60);
    assert!(!shows(&a) && a.panel().is_none());

    // The second press shows them at once.
    tab(&mut a, false);
    a.settle();
    assert!(!shows(&a));
    let to = step(&a, 1);
    tab(&mut a, false);
    a.settle();
    assert!(shows(&a) && chosen(&a) == to && !a.waiting(Tick::Switcher));
    // What the bar hears meanwhile takes nothing away from them.
    a.dirty = crate::views::topic::ALL;
    a.run_for(30);
    assert!(shows(&a));
    // A click goes there, and the button of the wheel closes one. In the bar and in the panel.
    for (n, slot) in [(0, Slot::Sheet), (1, Slot::Centre)] {
        if !shows(&a) {
            tab(&mut a, false);
            tab(&mut a, false);
            a.run_for(30);
        }
        let (h, x, y) = place(&a, slot, all[0]);
        win::push(Ev::Move(h, x, y));
        win::push(Ev::Press(h, Button::Left, x, y));
        win::push(Ev::Release(h, Button::Left, x, y));
        a.run_for(80);
        assert!(!shows(&a) && !SWITCHING.load(SeqCst), "Alt has nothing left to decide");
        tab(&mut a, false);
        tab(&mut a, false);
        a.run_for(30);
        let gone = all.pop().unwrap();
        let (h, x, y) = place(&a, slot, gone);
        win::push(Ev::Move(h, x, y));
        win::push(Ev::Press(h, Button::Middle, x, y));
        win::push(Ev::Release(h, Button::Middle, x, y));
        a.run_for(250);
        a.windows();
        a.run_for(50);
        assert!(shows(&a) && !wins::exists(gone) && a.st.switch.len() == 4 - n);
    }
    // Another panel is left for them, and does not come back.
    done(&mut a, Key::SwitchCancel);
    a.open(What::Home, None, None);
    a.run_for(400);
    tab(&mut a, false);
    tab(&mut a, false);
    a.run_for(60);
    assert!(shows(&a));
    let at = a.screens.iter().find_map(|s| s.windows_at()).unwrap().clone();
    assert!(!at.whole && !at.covers.contains(&Island::Status), "with fewer windows the clock stays: {at:?}");
    done(&mut a, Key::SwitchDone);
    a.run_for(60);
    assert!(!shows(&a) && a.panel().is_none());

    // The live pictures are let go of soon after.
    a.run_for(600);
    assert!(a.screens.iter().all(|s| s.hanging() == (0, false)), "they cost nothing at rest");
    a.key(Key::Alt);
    a.run_for(100);
    assert!(a.screens.iter().any(|s| s.hanging().0 > 0));
    a.run_for(2700);
    assert!(a.screens.iter().all(|s| s.hanging() == (0, false)), "nor after an Alt without a Tab");

    // Without a bar the panel comes and goes alone.
    for style in [BarStyle::Dock, BarStyle::Islands] {
        a.set(|c| (c.bar.hide, c.bar.style) = (Hide::Always, style));
        a.look_around();
        a.run_for(700);
        assert!(a.screens.iter().all(|s| s.side == Side::Gone));
        a.key(Key::Alt);
        tab(&mut a, false);
        a.run_for(140);
        assert!(shows(&a));
        assert!(a.screens.iter().all(|s| s.windows_at().is_none() && s.side != Side::Here));
        done(&mut a, Key::SwitchCancel);
        a.run_for(500);
        assert!(!shows(&a) && a.screens.iter().all(|s| s.side == Side::Gone));
    }
    a.set(|c| (c.bar.hide, c.bar.edge) = (Hide::Never, Edge::Top));
    a.look_around();
    a.run_for(600);
    tab(&mut a, false);
    a.run_for(140);
    assert!(shows(&a) && place(&a, Slot::Sheet, all[0]).2 < -20000 + 100, "and at the top as well");
    // The last one goes.
    for h in all {
        unsafe { DestroyWindow(hwnd(h)).unwrap() };
    }
    a.windows();
    a.run_for(60);
    done(&mut a, Key::SwitchDone);
    a.run_for(60);
    assert!(!shows(&a));
}

/// What the windows of the next test do when they are asked to close, by the first letter of their title: `q` asks a question and waits for
/// the answer, `n` does nothing at all. The others close.
unsafe extern "system" fn listens(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let first = || {
            let mut t = [0u16; 2];
            GetWindowTextW(h, &mut t);
            t[0] as u8
        };
        // Only then: to ask for the title is a message as well.
        match (m, if m == WM_CLOSE { first() } else { 0 }) {
            (WM_CLOSE, b'q') => {
                let _ = EnableWindow(h, false);
                LRESULT(0)
            }
            (WM_CLOSE, b'n') => LRESULT(0),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
fn called(titles: &[&str]) -> Vec<isize> {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(listens), lpszClassName: w!("ButterSmoothListens"), ..Default::default() };
        RegisterClassW(&class);
        let one = |(i, t): (usize, &&str)| {
            let h = CreateWindowExW(Default::default(), w!("ButterSmoothListens"), &HSTRING::from(*t), WS_OVERLAPPEDWINDOW, 40 * i as i32, 40, 640, 400, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            id(h)
        };
        let mut all: Vec<isize> = titles.iter().enumerate().rev().map(one).collect();
        all.reverse();
        all
    }
}
/// Where the cross on a picture is, in pixels of the desktop.
fn cross(a: &App, h: isize) -> (isize, i32, i32) {
    let s = a.screens.iter().find(|s| s.surface(Slot::Centre).is_some()).expect("nothing is shown");
    let f = s.surface(Slot::Centre).unwrap();
    let r = f.page.out.spots.iter().find(|s| matches!(s.act, Act::CloseWindow(x) if x == h)).expect("it has no cross").r.offset(f.rect.x, f.rect.y);
    assert!(r.w >= 28.0 && r.h >= 28.0, "large enough to hit");
    (s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
}
fn press(a: &mut App, (h, x, y): (isize, i32, i32), b: Button) {
    win::push(Ev::Press(h, b, x, y));
    win::push(Ev::Release(h, b, x, y));
    a.run_for(10);
}
fn held(a: &mut App) {
    if !shows(a) {
        a.last = (0, 0);
        tab(a, false);
        tab(a, false);
        a.run_for(30);
        assert!(shows(a));
    }
}
fn seen(a: &App, h: isize) -> bool {
    a.screens.iter().any(|s| s.crossed(h))
}

#[test]
#[ignore = "needs a desktop"]
fn a_cross_closes_and_goes_nowhere() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothCross"), |_| {}) else { return };
    let all = called(&["a", "b", "c", "d", "e", "f", "g"]);
    a.run_for(400);
    held(&mut a);
    // Whoever only passes by with the keys sees none.
    assert!(!all.iter().any(|w| seen(&a, *w)));
    a.run_for(500);
    let on = chosen(&a);
    assert!(all.iter().all(|w| seen(&a, *w) == (*w == on)), "a rest, and there it is");
    let to = a.st.switch[2];
    let (h, x, y) = cross(&a, to);
    // It is on the one the pointer is on, and nowhere else.
    win::push(Ev::Move(h, x - 60, y + 40));
    a.run_for(30);
    assert!(chosen(&a) == to && all.iter().all(|w| seen(&a, *w) == (*w == to)));
    win::push(Ev::Move(h, x, y));
    a.run_for(600);
    // After a while it says what it does, and nothing of that lies on the pictures any more once it is gone.
    press(&mut a, (h, x, y), Button::Left);
    assert!(shows(&a) && SWITCHING.load(SeqCst) && a.closed_how == Some(How::Cross), "Alt+Tab goes on");
    assert_eq!((a.st.switch.len(), a.st.switch.contains(&to)), (6, false), "it is gone from there at once");
    let next = chosen(&a);
    // The second half of a double click, and a pointer that lies still, do nothing to what has come to lie there.
    press(&mut a, (h, x, y), Button::Left);
    press(&mut a, (h, x, y), Button::Middle);
    for d in 0..3 {
        win::push(Ev::Move(h, x + d, y));
    }
    a.run_for(400);
    assert_eq!((shows(&a), wins::exists(to), a.st.switch.len(), chosen(&a) == next), (true, false, 6, true), "nothing else has happened");
    assert!(all.iter().filter(|w| wins::exists(**w)).count() == 6);

    // While the pictures glide a pointer that moves closes nothing either, neither with the cross nor with the wheel: another one is still
    // seen there. As soon as they have arrived it does.
    for n in [5, 4, 3] {
        let at = cross(&a, chosen(&a));
        win::push(Ev::Move(at.0, at.1 - 20, at.2));
        win::push(Ev::Move(at.0, at.1, at.2));
        a.run_for(20);
        press(&mut a, at, Button::Left);
        assert_eq!(a.st.switch.len(), n);
        let next = cross(&a, chosen(&a));
        for b in [Button::Left, Button::Middle] {
            win::push(Ev::Move(next.0, next.1 - 20, next.2));
            win::push(Ev::Move(next.0, next.1, next.2));
            a.run_for(20);
            assert!(a.switch_cursor.is_none(), "it has moved");
            press(&mut a, next, b);
            assert_eq!(a.st.switch.len(), n, "{b:?} has closed one that was not there yet");
        }
        a.run_for(300);
    }
    assert!(shows(&a) && a.st.switch.len() == 3);
    a.run_for(400);
    assert_eq!(all.iter().filter(|w| wins::exists(**w)).count(), 3);
    // By key, and letting go of Alt before the picture has left: it closes all the same, and Alt leads to its neighbour.
    let gone = chosen(&a);
    a.key(Key::SwitchKey(VK_W.0));
    a.settle();
    assert!(a.st.switch.len() == 2 && a.closed_how == Some(How::Key) && wins::exists(gone));
    done(&mut a, Key::SwitchDone);
    a.run_for(100);
    assert!(!shows(&a) && !wins::exists(gone));
    a.run_for(500);

    // The last one: the panel stays until that is certain, and then goes by itself, with Alt still held.
    held(&mut a);
    a.key(Key::SwitchKey(VK_DELETE.0));
    a.settle();
    let last = chosen(&a);
    a.key(Key::SwitchKey(VK_DELETE.0));
    a.run_for(60);
    assert!(shows(&a) && a.st.switch == [last] && a.window_chosen().is_none(), "letting go now leads nowhere");
    a.run_for(500);
    assert!(!shows(&a) && !SWITCHING.load(SeqCst) && a.panel().is_none());
    assert!(all.iter().all(|w| !wins::exists(*w)));
    // Alt is let go of, and the next time all is as ever.
    let more = called(&["h", "i"]);
    a.windows();
    a.run_for(900);
    held(&mut a);
    done(&mut a, Key::SwitchCancel);
    for h in more {
        unsafe { DestroyWindow(hwnd(h)).unwrap() };
    }
}

/// Windows gives the number of a window that is gone to another one. That cannot be had on demand, so here it is the memory of who had made
/// it that is another one.
#[test]
#[ignore = "needs a desktop"]
fn another_window_with_the_same_number_stays() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothSame"), |_| {}) else { return };
    let all = called(&["a", "b", "c", "d", "e"]);
    a.run_for(400);
    let count = || all.iter().filter(|w| wins::exists(**w)).count();
    let other = |w: &mut wins::Whose| w.thread += 1;
    // Between the press and the moment it is asked, while the panel stays and when it goes.
    for goes in [false, true] {
        held(&mut a);
        a.key(Key::SwitchKey(VK_DELETE.0));
        other(a.parting[0].whose.as_mut().unwrap());
        if goes {
            done(&mut a, Key::SwitchCancel);
        }
        a.run_for(400);
        assert_eq!((count(), a.parting.len()), (5, 0));
        if !goes {
            done(&mut a, Key::SwitchCancel);
        }
        a.run_for(300);
    }
    // Before the press: with a key, the wheel and the cross.
    for n in 0..3 {
        held(&mut a);
        let on = chosen(&a);
        other(a.makers.get_mut(&on).unwrap());
        match n {
            0 => a.key(Key::SwitchKey(VK_DELETE.0)),
            1 => a.close_in_switch(on, How::Wheel),
            _ => a.close_in_switch(on, How::Cross),
        }
        a.run_for(400);
        assert_eq!((count(), a.st.switch.contains(&on)), (5, false));
        done(&mut a, Key::SwitchCancel);
        a.windows();
        a.run_for(300);
    }
    // From the pictures of the bar.
    let at = a.keyboard();
    other(a.makers.get_mut(&all[0]).unwrap());
    a.act(Act::CloseWindow(all[0]), at);
    a.run_for(100);
    assert_eq!(count(), 5);
    a.windows();
    let at = a.keyboard();
    a.act(Act::CloseWindow(all[0]), at);
    a.run_for(100);
    assert_eq!(count(), 4, "and the one that is meant goes");
    for h in &all[1..] {
        unsafe { DestroyWindow(hwnd(*h)).unwrap() };
    }
}
#[test]
#[ignore = "needs a desktop"]
fn a_window_that_stays_comes_back() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothStays"), |_| {}) else { return };
    let all = called(&["a", "question", "nothing", "d", "e"]);
    let [_, question, nothing, admin, fixed] = all[..] else { unreachable!() };
    a.run_for(400);
    let click = |a: &mut App, w: isize| {
        // The one before may just have made the pictures glide.
        a.run_for(320);
        let (h, x, y) = cross(a, w);
        win::push(Ev::Move(h, x - 20, y));
        win::push(Ev::Move(h, x, y));
        a.run_for(20);
        press(a, (h, x, y), Button::Left);
    };
    let order = |a: &App| a.st.switch.clone();
    held(&mut a);
    let was = order(&a);
    // It has a question: back where it was, chosen, and it says so. Letting go of Alt leads to the question.
    click(&mut a, question);
    assert_eq!(a.st.switch.len(), 4);
    a.run_for(350);
    assert!(shows(&a) && order(&a) == was && chosen(&a) == question && a.window_chosen() == Some(question));
    assert_eq!(a.st.closing.why(question), Some(Stays::Asks));
    assert!(crate::views::switcher::spoken(&a.st, 1, question).ends_with("Attend votre réponse"));
    // Nor does it go once more while it waits for that.
    a.key(Key::SwitchKey(VK_DELETE.0));
    a.run_for(30);
    assert!(order(&a) == was);
    // One that says nothing gets more time. Whoever has gone on meanwhile is not called back.
    click(&mut a, nothing);
    a.run_for(500);
    assert_eq!(a.st.switch.len(), 4);
    a.key(Key::SwitchKey(VK_HOME.0));
    let on = chosen(&a);
    a.run_for(1300);
    assert!(shows(&a) && order(&a) == was && chosen(&a) == on);
    assert_eq!(a.st.closing.why(nothing), Some(Stays::Open));
    // One that does not listen to us is there again, and is not offered a second time.
    crate::parting::REFUSES.set(admin);
    click(&mut a, admin);
    a.run_for(250);
    assert!(order(&a) == was && chosen(&a) == admin && a.st.closing.why(admin) == Some(Stays::Admin));
    assert!(!seen(&a, admin) && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cross(&a, admin))).is_err());
    // And one whose own cross is greyed out does not even set out.
    unsafe {
        let _ = EnableMenuItem(GetSystemMenu(hwnd(fixed), false), SC_CLOSE, MF_BYCOMMAND | MF_GRAYED);
    }
    click(&mut a, fixed);
    assert!(order(&a) == was && a.st.closing.why(fixed) == Some(Stays::Fixed) && shows(&a));
    done(&mut a, Key::SwitchCancel);
    a.run_for(500);
    // Alone and with a question: the panel stays, and its picture comes back to it.
    for h in all.iter().filter(|h| **h != question) {
        unsafe { DestroyWindow(hwnd(*h)).unwrap() };
    }
    unsafe {
        let _ = EnableWindow(hwnd(question), true);
    }
    a.windows();
    a.run_for(100);
    held(&mut a);
    a.key(Key::SwitchKey(VK_DELETE.0));
    a.run_for(100);
    assert!(shows(&a) && a.window_chosen().is_none());
    a.run_for(300);
    assert!(shows(&a) && a.window_chosen() == Some(question) && a.st.closing.last.is_none());
    done(&mut a, Key::SwitchCancel);
    unsafe { DestroyWindow(hwnd(question)).unwrap() };
}

/// Windows knows nothing of the pretended screens. A window that lies on one belongs to the one with most of it, as with real ones.
pub fn on_pretended(mut list: Vec<wins::Win>, screens: &[Monitor]) -> Vec<wins::Win> {
    for w in &mut list {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = unsafe { GetWindowPlacement(hwnd(w.hwnd), &mut p) };
        let r = p.rcNormalPosition;
        let on = |m: &Monitor| (r.right.min(m.x + m.w) - r.left.max(m.x)).max(0) as i64 * (r.bottom.min(m.y + m.h) - r.top.max(m.y)).max(0) as i64;
        if let Some(m) = screens.iter().filter(|m| on(m) > 0).max_by_key(|m| on(m)) {
            w.monitor = m.id;
        }
    }
    list
}
#[test]
#[ignore = "needs a desktop"]
fn only_the_windows_of_this_screen() {
    // Side by side, so that a window can lie on two of them.
    let screen = |n: i32, w| Monitor { id: n as isize, name: String::new(), x: -30000 + (n - 1) * 2560, y: -20000, w, h: 1440, scale: 1.25, primary: n == 1 };
    crate::bench::SCREENS.set(vec![screen(1, 2560), screen(2, 2560), screen(3, 1920)]);
    let Some((_queue, mut a)) = begin(w!("ButterSmoothHere"), |c| c.general.alt_tab_of = AltTabOf::Here) else { return };
    let front = |h: isize| crate::bench::FRONT.set(Some(h));
    let one = |title: PCWSTR, x: i32, away: bool| unsafe {
        let h = CreateWindowExW(Default::default(), w!("STATIC"), title, WS_OVERLAPPEDWINDOW, -30000 + x, -19800, 800, 500, None, None, None, None).unwrap();
        let _ = ShowWindow(h, if away { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE });
        id(h)
    };
    let (a1, a2, a3) = (one(w!("Annecy"), 100, false), one(w!("Leeks"), 300, false), one(w!("Pictures"), 500, true));
    // The last one begins on the first screen, and most of it is on the second.
    let (b1, b2, wide) = (one(w!("Packing list"), 2700, false), one(w!("cargo build"), 2900, false), one(w!("The Quiet Hours"), 2400, false));
    a.windows();
    [wide, a3, a2, b2, b1, a1].into_iter().for_each(|h| a.recent.touch(h));

    // A quick press goes to the last one used on this screen, though one on another was used later.
    front(a1);
    a.key(Key::Alt);
    a.run_for(20);
    tab(&mut a, false);
    assert_eq!((a.st.switch.clone(), chosen(&a), shows(&a)), (vec![a2, a3, a1], a2, false));
    done(&mut a, Key::SwitchDone);
    // And back again at once, before anything was looked at.
    front(a2);
    tab(&mut a, false);
    assert_eq!((a.st.switch.clone(), chosen(&a)), (vec![a1, a3, a2], a1));
    done(&mut a, Key::SwitchDone);
    a.run_for(120);
    assert!(!shows(&a) && a.st.switch.is_empty() && a.st.switch_at.is_none());

    let at = |a: &App| a.shown.panel.as_ref().map(|p| p.monitor);
    // Backwards, and held. The panel is where the windows are, wherever the pointer is.
    front(b1);
    a.st.monitor = 3;
    a.key(Key::Alt);
    tab(&mut a, true);
    assert_eq!((a.st.switch.clone(), chosen(&a)), (vec![b2, wide, b1], wide));
    // The window in front changes meanwhile, and the screen does not.
    front(a1);
    a.run_for(140);
    assert!(shows(&a) && at(&a) == Some(2));
    tab(&mut a, false);
    a.settle();
    assert!(shows(&a) && at(&a) == Some(2) && chosen(&a) == b1);
    done(&mut a, Key::SwitchCancel);

    // Nothing in front, or something minimised: the pointer says which screen.
    for h in [0, a3] {
        (a.st.monitor, _) = (2, front(h));
        tab(&mut a, false);
        a.run_for(140);
        assert!(shows(&a) && at(&a) == Some(2) && a.st.switch.len() == 3 && a.st.switch.contains(&wide));
        done(&mut a, Key::SwitchCancel);
    }
    // No window at all there: it says so, the bar stays as it is, and nothing happens.
    (a.st.monitor, _) = (3, front(0));
    tab(&mut a, false);
    a.settle();
    assert!(!shows(&a) && a.waiting(Tick::Switcher));
    tab(&mut a, false);
    a.settle();
    assert!(shows(&a) && at(&a) == Some(3) && a.st.switch.is_empty() && a.screens.iter().all(|s| s.windows_at().is_none()));
    for k in [VK_DOWN, VK_LEFT, VK_END, VK_DELETE] {
        a.key(Key::SwitchKey(k.0));
    }
    a.settle();
    assert!(shows(&a) && a.st.selected == 0);
    done(&mut a, Key::SwitchDone);
    a.run_for(60);
    assert!(!shows(&a) && a.panel().is_none());

    // One goes to the third screen, and counts there: alone.
    unsafe { SetWindowPos(hwnd(b2), None, -30000 + 5300, -19800, 800, 500, SWP_NOZORDER | SWP_NOACTIVATE).unwrap() };
    front(b2);
    tab(&mut a, false);
    a.run_for(140);
    assert!(shows(&a) && at(&a) == Some(3) && a.st.switch == [b2] && chosen(&a) == b2);
    // The screen is unplugged while they are shown. Letting go of Alt leads nowhere.
    a.pretend.pop();
    win::push(Ev::Display);
    a.run_for(1500);
    assert!(a.screens.len() == 2 && !shows(&a) && SWITCHING.load(SeqCst) && a.st.switch.is_empty());
    // Another Tab goes on where one is now.
    front(b1);
    tab(&mut a, false);
    a.run_for(140);
    assert!(shows(&a) && at(&a) == Some(2) && a.st.switch == [wide, b1]);
    done(&mut a, Key::SwitchCancel);

    // All of them, as ever.
    a.set(|c| c.general.alt_tab_of = AltTabOf::Every);
    tab(&mut a, false);
    assert_eq!(a.st.switch.len(), 6);
    done(&mut a, Key::SwitchCancel);
    crate::bench::FRONT.set(None);
    for h in [a1, a2, a3, b1, b2, wide] {
        unsafe { DestroyWindow(hwnd(h)).unwrap() };
    }
}

/// From a key until the compositor has all of it: milliseconds of our own work, and all of the time.
fn time(a: &mut App, act: impl FnOnce(&mut App)) -> (f64, f64) {
    let (there, end) = (Arc::new(AtomicBool::new(false)), Rc::new(Cell::new(None)));
    let begun = Instant::now();
    act(a);
    a.settle();
    let work = begun.elapsed();
    let t = there.clone();
    let _ = a.gfx.compositor.RequestCommitAsync().unwrap().when(move |_| t.store(true, SeqCst));
    while !there.load(SeqCst) && begun.elapsed() < Duration::from_millis(200) {
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            win::dispatch(&m, &mut || ());
        }
        std::hint::spin_loop();
    }
    end.set(Some(begun.elapsed()));
    (work.as_secs_f64() * 1000.0, end.get().unwrap().as_secs_f64() * 1000.0)
}

#[test]
#[ignore = "needs a desktop; measures"]
fn from_a_key_to_the_picture() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothSwift"), |_| {}) else { return };
    let mut worst = 0.0f64;
    for n in [8, 15, 30] {
        let all = open(n);
        a.windows();
        a.run_for(2500);
        let mut rows: [(&str, Vec<(f64, f64)>); 6] = ["Alt: get ready", "Tab: choose", "show them", "one further", "gone again", "(the least)"].map(|n| (n, vec![]));
        let mut painted = vec![];
        for i in 0..40 {
            a.run_for(25);
            rows[0].1.push(time(&mut a, |a| a.key(Key::Alt)));
            a.run_for(25);
            rows[1].1.push(time(&mut a, |a| tab(a, false)));
            a.cancel(Tick::Switcher);
            let was = tally::sums()[Did::Paint as usize];
            rows[2].1.push(time(&mut a, |a| a.open_switcher()));
            painted.push(tally::sums()[Did::Paint as usize] - was);
            assert!(shows(&a));
            for _ in 0..4 {
                a.run_for(10);
                rows[3].1.push(time(&mut a, |a| tab(a, false)));
            }
            rows[4].1.push(time(&mut a, |a| done(a, Key::SwitchCancel)));
            assert!(!shows(&a));
            // What the compositor takes for the smallest change there is.
            a.run_for(10);
            rows[5].1.push(time(&mut a, |a| a.screens.iter().for_each(|s| s.nudge(i as f32 / 100.0 + 0.5))));
        }
        println!("\n{n} windows{:>16} work: median    95 %   worst | to the compositor: median    95 %   worst (ms)", "");
        for (name, v) in &rows {
            let of = |f: fn(&(f64, f64)) -> f64| {
                let mut v: Vec<f64> = v.iter().map(f).collect();
                v.sort_by(f64::total_cmp);
                [v[v.len() / 2], v[v.len() * 95 / 100], v[v.len() - 1]]
            };
            let (w, c) = (of(|x| x.0), of(|x| x.1));
            println!("{name:<16}{:>25.2} {:>7.2} {:>7.2} | {:>25.2} {:>7.2} {:>7.2}", w[0], w[1], w[2], c[0], c[1], c[2]);
            let (i, x) = v.iter().enumerate().max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).unwrap();
            println!("{:>41} the worst was number {i} with {:.2}", "", x.0);
            // Whatever else runs on this PC gets in the way now and then, so not the very worst.
            if *name != "Alt: get ready" {
                worst = worst.max(w[1]);
            }
        }
        let painted = painted.iter().filter(|n| **n > 0).count();
        println!("something was painted to show them: {painted} times out of 40");
        assert!(painted < 4, "it was all ready, and only a figure of the bar may come in between");
        for h in all {
            unsafe { DestroyWindow(hwnd(h)).unwrap() };
        }
        a.windows();
        a.run_for(300);
    }
    if !cfg!(debug_assertions) {
        assert!(worst < 4.0, "a step takes {worst:.1} ms");
    }
}

/// `weight::nothing_grows` opens it with windows that are made up; the pictures of real ones are the window manager's.
#[test]
#[ignore = "needs a desktop; measures"]
fn live_pictures_leave_nothing_behind() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothSteady"), |_| {}) else { return };
    let all = open(15);
    a.windows();
    a.run_for(1500);
    let mut after = vec![];
    for n in 0..5 {
        for _ in 0..30 {
            a.key(Key::Alt);
            a.run_for(30);
            tab(&mut a, false);
            tab(&mut a, false);
            a.run_for(20);
            assert!(shows(&a));
            done(&mut a, Key::SwitchCancel);
            // Every other time the pictures are taken down before the next Alt.
            a.run_for(if n % 2 == 0 { 20 } else { 420 });
        }
        a.run_for(600);
        assert!(a.screens.iter().all(|s| s.hanging().0 == 0));
        let w = crate::weight::weigh(&a);
        println!("{} times: ours {:.2} MB, gpu {:.1} MB, handles {}, objects {}, surfaces {}", 30 * (n + 1), w.ours, w.gpu, w.handles, w.objects, w.surfaces);
        after.push(w);
    }
    // As over there: the first round makes what is made once, and of the others the smallest step counts.
    let grows = |of: fn(&crate::weight::Weight) -> f64| after[1..].windows(2).map(|w| of(&w[1]) - of(&w[0])).fold(f64::MAX, f64::min);
    assert!(grows(|w| w.ours) < 0.1 && grows(|w| w.gpu) < 1.0 && grows(|w| w.handles) < 15.0 && grows(|w| w.objects) < 1.0 && grows(|w| w.surfaces) < 1.0);
    for h in all {
        unsafe { DestroyWindow(hwnd(h)).unwrap() };
    }
}

mod film;

#[test]
#[ignore = "needs a desktop"]
fn a_tip_at_the_foot_until_somebody_closes_one() {
    use smooth_core::tips::Tip;
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTipClose"), |_| {}) else { return };
    let all = called(&["a", "b", "c"]);
    a.run_for(400);
    a.st.in_use = Default::default();
    a.tips.after(0);
    held(&mut a);
    assert!(a.st.tip == Some(Tip::Close) && a.st.tip_fits.get(), "with the first picture");
    a.run_for(1500);
    assert!(!a.tips.unseen(Tip::Close), "it was read");
    a.end_switch(false);
    a.run_for(30);
    assert!(a.st.tip.is_none());
    a.tips.after(24);
    held(&mut a);
    assert!(a.st.tip.is_none(), "not again on the next day");
    a.end_switch(false);
    a.run_for(30);
    a.tips.after(72);
    held(&mut a);
    assert_eq!(a.st.tip, Some(Tip::Close), "once more after three days");
    a.switch_key(VK_DELETE);
    a.run_for(400);
    assert!(a.st.tip.is_none() && a.tips.knows(Tip::Close) && all.iter().filter(|h| wins::exists(**h)).count() == 2);
}
