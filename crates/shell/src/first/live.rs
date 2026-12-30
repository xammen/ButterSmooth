// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The very first opening in a real program, on a desktop nobody sees and with two pretended screens. Nothing is heard.
use super::*;
use crate::app::{file, Run};
use crate::overlay::Slot;
use crate::win::Button;
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::util::Monitor;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

/// As if it had just been installed: only what looks at this computer is switched off.
fn begin() -> Option<(windows::System::DispatcherQueueController, App)> {
    std::env::var_os("SMOOTH_HOME")?;
    let one = |i: i32| Monitor { id: 1 + i as isize, name: String::new(), x: -30000 + 2000 * i, y: -20000, w: 1920, h: 1080, scale: 1.25, primary: i == 0 };
    crate::bench::SCREENS.set(vec![one(0), one(1)]);
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothFirst"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let _ = std::fs::create_dir_all(smooth_platform::util::data_dir());
    for f in [crate::update::memory_file(), file("bar.bin")] {
        let _ = std::fs::remove_file(f);
    }
    assert!(untouched());
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex) = (false, false);
    c.save(&file("config.toml")).unwrap();
    let a = App::new(Run { trial: true, hands_off: true, first: true, show: Show::Full, ..Default::default() }).unwrap();
    Some((queue, a))
}
fn until(a: &mut App, ms: u64, what: &str, is: impl Fn(&App) -> bool) -> u64 {
    let since = Instant::now();
    while !is(a) {
        assert!(since.elapsed() < Duration::from_millis(ms), "{what}");
        a.run_for(5);
    }
    since.elapsed().as_millis() as u64
}
/// Whether a screen reader finds the bar on this screen.
fn heard(a: &App, n: usize) -> bool {
    crate::uia::found(a.screens[n].input).iter().any(|g| matches!(g.0, Slot::Bar(_)))
}
fn runs(a: &App) -> bool {
    matches!(a.first.as_ref().map(|f| &f.stage), Some(Stage::Runs(_)))
}

#[test]
#[ignore = "needs a desktop"]
fn it_comes_once_and_ends_as_the_bar() {
    if !crate::bench::alone(module_path!(), "it_comes_once_and_ends_as_the_bar") {
        return;
    }
    let Some((_queue, mut a)) = begin() else { return };
    // Until then nobody has touched the taskbar of Windows, and nothing is seen.
    assert!(a.first.as_ref().is_some_and(|f| f.places.is_some()) && a.screens.iter().all(|s| s.waits().is_some() && !s.pours()));
    let took = until(&mut a, 9000, "it does not begin", runs);
    println!("it begins {took} ms after the start");
    assert!(!heard(&a, 0) && !heard(&a, 1), "nobody sees it yet, so nobody hears of it");
    assert!(a.screens[0].pours() && !a.screens[1].pours(), "on the main screen only");
    let wide = a.screens[0].bar_rect();
    // Something wants another bar in the middle of it: that has to wait until the butter is gone.
    a.run_for(900);
    a.st.cfg.bar.order.retain(|i| *i != Island::System);
    a.dirty = crate::views::topic::ALL;
    a.run_for(400);
    assert!(a.first.as_ref().unwrap().places.is_some(), "the taskbar goes too early");
    until(&mut a, 900, "the taskbar does not go", |a| a.first.as_ref().unwrap().places.is_none());
    until(&mut a, 3500, "the other screen does not get its bar", |a| a.screens[1].waits().is_none());
    assert!(heard(&a, 1) && !heard(&a, 0), "each screen when its bar is there");
    assert!(a.first_holds() && a.screens[0].bar_rect() == wide);
    until(&mut a, 6000, "it does not end", |a| a.first.is_none());
    assert!(!a.screens[0].pours() && a.screens[0].bar_rect() != wide, "what had to wait is there now");
    assert!(a.screens[0].surface(Slot::Bar(Island::Status)).is_some() && a.coming.is_none());
    assert!(heard(&a, 0) && heard(&a, 1));
    // From now on this program has been here.
    assert!(!untouched());
    a.run_for(1000);
    assert!(!a.waiting(Tick::Pour) && a.first.is_none());
}

#[test]
#[ignore = "needs a desktop"]
fn it_can_be_skipped() {
    if !crate::bench::alone(module_path!(), "it_can_be_skipped") {
        return;
    }
    let Some((_queue, mut a)) = begin() else { return };
    until(&mut a, 9000, "it does not begin", runs);
    a.run_for(700);
    let (s, r) = (&a.screens[0], a.screens[0].pill().unwrap());
    let (h, x, y) = (s.input, s.m.x + r.cx() as i32, s.m.y + r.cy() as i32);
    a.input(Ev::Move(h, x, y));
    assert!(runs(&a), "to point at it is not enough");
    a.input(Ev::Key(VK_A.0));
    assert!(runs(&a), "nor is any key");
    a.input(Ev::Press(h, Button::Left, x, y));
    let took = until(&mut a, 260, "it goes on", |a| a.first.is_none());
    println!("over {took} ms after the click");
    assert!(took <= 200, "{took} ms");
    assert!(!a.screens[0].pours() && a.screens[0].waits().is_none());
    until(&mut a, 2500, "the other screen does not get its bar", |a| a.screens[1].waits().is_none());
    // The same click does not do anything on the bar.
    a.input(Ev::Release(h, Button::Left, x, y));
    assert!(a.shown.panel.is_none());
}
