// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The questions of the very first start in a real program, on a desktop nobody sees and with pretended screens.
use super::*;
use crate::app::{file, Run};
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

fn begin(name: PCWSTR, screens: i32) -> Option<(windows::System::DispatcherQueueController, App)> {
    std::env::var_os("SMOOTH_HOME")?;
    let one = |i: i32| Monitor { id: 1 + i as isize, name: String::new(), x: -30000 + 2000 * i, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: i == 0 };
    crate::bench::SCREENS.set((0..screens).map(one).collect());
    let queue = unsafe {
        let desk = CreateDesktopW(name, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let _ = std::fs::create_dir_all(smooth_platform::util::data_dir());
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex) = (false, false);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
    a.run_for(1500);
    assert!(a.panel().is_none() && a.st.tour.is_none(), "a trial asks nothing by itself");
    a.tour_goes_on();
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
fn at(a: &App) -> Option<Moment> {
    a.st.tour.map(|t| t.at).filter(|m| a.panel() == Some(&What::Welcome(*m as u8)))
}
fn go(a: &mut App, g: Go) {
    let main = a.keyboard();
    a.act(Act::Tour(g), main);
    a.run_for(120);
}
fn others(a: &App) -> Option<Choice> {
    tour::others(&a.st.cfg.bar, &a.st.plugs)
}
fn welcomed() -> bool {
    crate::disk::finish();
    std::fs::read_to_string(file("config.toml")).unwrap().contains("welcomed = true")
}

#[test]
#[ignore = "needs a desktop"]
fn from_the_first_question_to_the_last() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTour3"), 3) else { return };
    let starts = crate::install::autostart();
    a.run_for(400);
    assert_eq!((at(&a), a.st.plugs.len()), (Some(Moment::Style), 3));
    let of = |id: &str| smooth_core::theme::ALL.iter().position(|t| t.id == id).unwrap();
    // What is chosen is worn at once, the card with it, and it stays where it is.
    let key = a.keyboard();
    a.act(Act::Wear(of("paper")), key);
    a.run_for(300);
    assert_eq!((a.st.cfg.look.scheme.as_str(), at(&a)), ("paper", Some(Moment::Style)));
    assert!(a.tour_key(VK_LEFT, false) && a.st.cfg.look.scheme == "graphite", "the arrows choose too");

    assert!(a.tour_key(VK_RETURN, false));
    a.run_for(300);
    assert_eq!(at(&a), Some(Moment::Widgets));
    let before = a.st.cfg.bar.order.clone();
    go(&mut a, Go::Put(Island::Cpu, true));
    go(&mut a, Go::Put(Island::Clips, true));
    go(&mut a, Go::Put(Island::Clips, false));
    assert!(a.st.cfg.bar.row.has(Island::Cpu) && !a.st.cfg.bar.row.has(Island::Clips));
    assert!(before.iter().all(|i| a.st.cfg.bar.order.contains(i)), "nothing else has gone");

    go(&mut a, Go::Next);
    assert_eq!((at(&a), others(&a)), (Some(Moment::Screens), Some(Choice::Same)), "first they are seen as they are");
    let took = until(&mut a, 2500, "they do not get lighter", |a| others(a) == Some(Choice::Light));
    println!("lighter {took} ms later");
    go(&mut a, Go::Others(Choice::Same));
    a.run_for(1500);
    assert_eq!(others(&a), Some(Choice::Same), "what somebody has chosen is left alone");
    go(&mut a, Go::Turn(3));
    assert_eq!((others(&a), at(&a)), (None, Some(Moment::Screens)));
    // Back and forth, and it is still as it was left.
    go(&mut a, Go::Back);
    go(&mut a, Go::Next);
    a.run_for(1500);
    assert_eq!((at(&a), others(&a)), (Some(Moment::Screens), None));

    go(&mut a, Go::Next);
    assert_eq!(at(&a), Some(Moment::Ready));
    // The Windows key can be tried: Start takes the place of the card, and gives it back.
    let main = a.st.main;
    a.open(What::Start, Some(main), None);
    a.run_for(500);
    assert!(a.panel() == Some(&What::Start) && a.st.tour.is_some());
    a.close(true);
    let took = until(&mut a, 1500, "the card does not come back", |a| at(a) == Some(Moment::Ready));
    println!("back {took} ms after Start has closed");
    go(&mut a, Go::Peek);
    assert!(a.peeks() && at(&a) == Some(Moment::Ready), "the card stays over the taskbar of Windows");
    until(&mut a, 3600, "the bar does not come back", |a| !a.peeks());
    assert_eq!(at(&a), Some(Moment::Ready));

    assert!(!welcomed());
    go(&mut a, Go::Next);
    a.run_for(1200);
    assert!(a.panel().is_none() && a.st.tour.is_none() && a.shown.tip.is_none() && welcomed());
    assert_eq!(crate::install::autostart(), starts, "a copy with a borrowed folder does not start with Windows");
    a.tour_goes_on();
    assert!(a.panel().is_none(), "nor is it ever asked again");
    assert!(![Tick::Tour, Tick::Melt, Tick::Peek].into_iter().any(|t| a.waiting(t)));
}

#[test]
#[ignore = "needs a desktop"]
fn one_screen_and_away_with_it() {
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTour1"), 1) else { return };
    go(&mut a, Go::Next);
    go(&mut a, Go::Next);
    assert_eq!(at(&a), Some(Moment::Ready), "nothing is asked about screens that are not there");
    go(&mut a, Go::Back);
    assert_eq!(at(&a), Some(Moment::Widgets));
    let bar = a.st.cfg.bar.clone();
    assert!(a.tour_key(VK_ESCAPE, false));
    a.run_for(500);
    let says = |a: &App| a.shown.tip.as_ref().is_some_and(|p| p.what == What::Tip(last_word().into()));
    assert!(a.panel().is_none() && a.st.tour.is_none() && welcomed() && says(&a));
    assert!(a.st.cfg.bar == bar, "everything stays as it was left");
    until(&mut a, 5500, "the last word does not go", |a| !says(a));
    a.run_for(500);
    assert!(![Tick::Tour, Tick::Melt, Tick::Peek].into_iter().any(|t| a.waiting(t)));
}
