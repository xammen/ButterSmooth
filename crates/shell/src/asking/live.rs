// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The question of the package in a real program, on a desktop nobody sees and with pretended screens. It is no package: what it asks is said
//! by hand, and nothing of Windows is touched whatever the answer.
use super::*;
use crate::app::file as own;
use crate::overlay::Slot;
use smooth_core::config::{Edge, Glass, Island};
use smooth_platform::util::Monitor;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

fn begin(q: Question) -> Option<(windows::System::DispatcherQueueController, App)> {
    std::env::var_os("SMOOTH_HOME")?;
    let one = |i: i32| Monitor { id: 1 + i as isize, name: String::new(), x: -30000 + 2000 * i, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: i == 0 };
    crate::bench::SCREENS.set(vec![one(0), one(1)]);
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothAsks"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let _ = std::fs::create_dir_all(util::data_dir());
    for f in [crate::update::memory_file(), own("bar.bin"), file()] {
        let _ = std::fs::remove_file(f);
    }
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex) = (false, false);
    c.save(&own("config.toml")).unwrap();
    let mut a = App::new(how(q, Run { trial: true, hands_off: true, ..Default::default() })).unwrap();
    until(&mut a, 6000, "it does not ask", App::is_asking);
    Some((queue, a))
}
fn until(a: &mut App, ms: u64, what: &str, is: impl Fn(&App) -> bool) {
    let since = Instant::now();
    while !is(a) {
        assert!(since.elapsed() < Duration::from_millis(ms), "{what}");
        a.run_for(5);
    }
}
fn say(a: &mut App, what: Answer) {
    let main = a.keyboard();
    a.act(Act::Answer(what), main);
}
/// Neither by eye nor by a screen reader: that finds the card, and nothing on the other screens.
fn unseen(a: &App) -> bool {
    a.screens.iter().all(|s| {
        let found = crate::uia::found(s.input);
        s.waits() == Some(crate::overlay::Waits::Unseen) && found.iter().all(|g| g.0 == Slot::Pop) && found.len() <= s.surface(Slot::Pop).is_some() as usize
    })
}
fn heard(a: &App) -> bool {
    a.screens.iter().all(|s| crate::uia::found(s.input).iter().any(|g| matches!(g.0, Slot::Bar(_)) && !g.1.is_empty()))
}

#[test]
#[ignore = "needs a desktop"]
fn nothing_is_seen_or_done_before_a_yes() {
    if !crate::bench::alone(module_path!(), "nothing_is_seen_or_done_before_a_yes") {
        return;
    }
    let Some((_queue, mut a)) = begin(Question::May) else { return };
    a.run_for(2500);
    assert!(a.is_asking() && unseen(&a) && a.first.is_none(), "it waits for as long as it takes");
    let card = crate::uia::found(a.screens[0].input);
    assert!(card.len() == 1 && card[0].1.len() >= 3, "a screen reader finds the answers: {card:?}");
    // Neither a click beside it nor a call for the settings gets past it.
    a.close(true);
    a.open(What::Start, None, None);
    a.open(What::Settings(Page::General), None, None);
    assert!(a.is_asking() && a.screens.own.is_none());
    // A key that was meant for something else is no answer.
    assert!(a.asking_key(VK_RETURN, false) && a.is_asking() && !said().agreed);
    assert!(!a.asking_key(VK_RETURN, true), "but on a button that somebody has chosen it is");
    // The card is over the taskbar, and the only thing that takes clicks.
    let s = &a.screens[0];
    let card = s.surface(Slot::Pop).unwrap().rect;
    assert!(card.bottom() <= s.ctx.h - 48.0 && (card.cx() - s.ctx.w / 2.0).abs() <= 1.0, "{card:?}");

    say(&mut a, Answer::There(Place::Instead));
    assert!(said().agreed && a.st.asked.is_none() && a.first.is_some(), "and now comes the very first opening");
    until(&mut a, 20_000, "the bar does not come", |a| a.first.is_none() && a.coming.is_none());
    assert!(a.screens.iter().all(|s| s.waits().is_none()) && heard(&a));
    assert!(a.st.cfg.general.replace_taskbar && a.st.cfg.bar.edge == Edge::Bottom);
    until(&mut a, 3000, "the questions about the bar do not follow", |a| matches!(a.panel(), Some(What::Welcome(0))));
}

#[test]
#[ignore = "needs a desktop"]
fn beside_the_taskbar_it_is_at_the_top() {
    if !crate::bench::alone(module_path!(), "beside_the_taskbar_it_is_at_the_top") {
        return;
    }
    let Some((_queue, mut a)) = begin(Question::May) else { return };
    say(&mut a, Answer::There(Place::Beside));
    assert!(a.st.asked.is_none() && a.first.is_none() && !a.st.cfg.general.replace_taskbar);
    until(&mut a, 5000, "the bar does not come", |a| a.coming.is_none() && a.screens.iter().all(|s| s.waits().is_none()));
    assert!(heard(&a));
    a.run_for(600);
    let clock = a.screens[0].island(Island::Status).unwrap();
    assert!(clock.y < 60.0, "{clock:?}");
    until(&mut a, 4000, "the questions about the bar do not follow", |a| matches!(a.panel(), Some(What::Welcome(0))));
    let page = a.screens[0].surface(Slot::Table).unwrap().rect;
    assert!(page.y > clock.bottom() && page.y < 80.0 && a.screens[0].is_laid(), "{page:?}");
}

#[test]
#[ignore = "needs a desktop"]
fn no_is_an_answer_too() {
    if !crate::bench::alone(module_path!(), "no_is_an_answer_too") {
        return;
    }
    let Some((_queue, mut a)) = begin(Question::Which) else { return };
    assert!(a.run.trial && unseen(&a));
    say(&mut a, Answer::Leave);
    a.run_for(1000);
    assert!(a.is_over() && !goes_on() && said() == Said::default(), "it leaves, and asks again the next time");
    drop(a);
}

/// The package stands for itself here: what Windows says about it is a file.
#[test]
#[ignore = "needs a desktop"]
fn it_starts_with_windows_when_somebody_wants_it() {
    if !crate::bench::alone(module_path!(), "it_starts_with_windows_when_somebody_wants_it") {
        return;
    }
    // Nothing else runs in this process yet.
    unsafe { std::env::set_var("SMOOTH_PACKAGE", "Test.ButterSmooth_0000000000000") };
    let Some((_queue, mut a)) = begin(Question::May) else { return };
    let kept = own("starts.txt");
    let _ = std::fs::remove_file(&kept);
    assert!(a.st.packaged && !crate::install::offered());
    say(&mut a, Answer::There(Place::Beside));
    until(&mut a, 8000, "the questions about the bar do not follow", |a| matches!(a.panel(), Some(What::Welcome(0))));
    assert!(a.st.tour.is_some_and(|t| !t.boot), "a package does not take it for granted");
    let click = |a: &mut App, on| {
        let main = a.keyboard();
        a.act(Act::Autostart(on), main);
        a.run_for(300);
    };
    click(&mut a, true);
    assert!(a.st.autostart && a.st.starts == Some(package::Starts::Yes) && package::starts().on());
    click(&mut a, false);
    assert!(!a.st.autostart && !package::starts().on());
    // Switched off in the settings of Windows: no program can switch it on again, and it does not look as if.
    std::fs::write(&kept, "forbidden").unwrap();
    click(&mut a, true);
    assert!(!a.st.autostart && a.st.starts == Some(package::Starts::Forbidden));
    // Nobody looks for new versions here.
    a.look_for_update();
    assert!(!a.waiting(Tick::Update) && a.st.update.stage == Stage::Rest);
}

#[test]
#[ignore = "needs a desktop"]
fn this_one_instead_of_the_other() {
    if !crate::bench::alone(module_path!(), "this_one_instead_of_the_other") {
        return;
    }
    let Some((_queue, mut a)) = begin(Question::Which) else { return };
    say(&mut a, Answer::This);
    assert!(said().instead && said().agreed && goes_on());
    a.run_for(1000);
    assert!(a.is_over() && unseen(&a), "the next start does the rest");
}
