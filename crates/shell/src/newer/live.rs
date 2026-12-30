// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The packet in a real bar, on a desktop of its own and with a server on this computer: from the first word about a version until
//! it changes places with the program, and the first moments after that.
use super::*;
use crate::app::Run;
use crate::update::tests::{answer, installed, program, shop, EXE};
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Glass};
use smooth_core::release::Memory;
use smooth_platform::util::Monitor;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

fn begin(memory: &Memory) -> App {
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.save(&file("config.toml")).unwrap();
    store::save(&update::memory_file(), &Memory { anew: true, ..memory.clone() }).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.newer.busy = Some(Busy::default());
    a
}
fn at(a: &App) -> (i32, i32) {
    let (s, r) = (&a.screens[0], a.screens[0].packet().expect("there is no packet"));
    (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
}
fn click(a: &mut App) {
    let (h, (x, y)) = (a.screens[0].input, at(a));
    win::push(Ev::Move(h, x, y));
    a.run_for(30);
    win::push(Ev::Press(h, Button::Left, x, y));
    a.run_for(20);
    win::push(Ev::Release(h, Button::Left, x, y));
    a.run_for(60);
}
/// Until this is so, and for no longer than that.
fn until(a: &mut App, ms: u64, what: &str, is: impl Fn(&App) -> bool) {
    let since = std::time::Instant::now();
    while !is(a) {
        assert!(since.elapsed() < Duration::from_millis(ms), "{what}: {:?}", a.st.update.stage);
        a.run_for(10);
    }
}
fn tip(a: &App) -> Option<String> {
    match &a.shown.tip.as_ref()?.what {
        What::Tip(t) => Some(t.clone()),
        What::Packet => a.st.update.tells().map(|(t, m)| format!("{t}\n{m}")),
        _ => None,
    }
}

/// Come to the packet and rest on it until it says this. The rest of the bar shows what is really going on in this computer, and may push it aside
/// at any moment: then the pointer goes after it, as anybody would.
fn reads(a: &mut App, what: &str) {
    let (h, since) = (a.screens[0].input, std::time::Instant::now());
    a.point(0, None);
    a.run_for(30);
    let mut on = None;
    while !tip(a).is_some_and(|t| t.contains(what)) {
        assert!(since.elapsed() < Duration::from_secs(4), "not a word of {what}: {:?}", tip(a));
        let p = at(a);
        if on.replace(p) != Some(p) {
            win::push(Ev::Move(h, p.0, p.1));
        }
        a.run_for(20);
    }
}

/// A desktop nobody sees. There is only one program in one process, so each of these tests is run by itself.
fn on_a_desk() -> Option<windows::System::DispatcherQueueController> {
    with_screens(&[1])
}
/// The first one is the main screen.
fn with_screens(ids: &[isize]) -> Option<windows::System::DispatcherQueueController> {
    std::env::var_os("SMOOTH_HOME")?;
    let one = |(i, id): (usize, &isize)| Monitor { id: *id, name: String::new(), x: -30000 + 2000 * i as i32, y: -20000, w: 1920, h: 1080, scale: 1.25, primary: i == 0 };
    crate::bench::SCREENS.set(ids.iter().enumerate().map(one).collect());
    unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothPacket"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).ok()
    }
}

/// The music of the very first opening is heard in a call too, but not over what is full screen or over a game.
#[test]
#[ignore = "needs a desktop"]
fn a_call_is_no_reason_for_silence() {
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory::default());
    a.newer.busy = Some(Busy::default());
    (a.st.call, a.st.in_use) = (None, Default::default());
    assert_eq!(a.out_of_place(), None);
    a.st.call = Some(crate::views::bar::sample_call());
    a.st.in_use.microphone = vec!["Discord".into()];
    a.st.in_use.camera = vec!["Teams".into()];
    assert_eq!(a.out_of_place(), None);
    a.newer.busy = Some(Busy { covered: true, locked: false });
    assert_eq!(a.out_of_place(), Some("something is full screen"));
    a.game = true;
    assert_eq!(a.out_of_place(), Some("a game runs"));
    a.newer.busy = Some(Busy { covered: true, locked: true });
    assert_eq!(a.out_of_place(), Some("the computer is locked"));
    // This is one, so nothing is ever heard of our tests.
    assert_eq!(a.wants_silence(), Some("this is a stage nobody sees"));
}

#[test]
#[ignore = "needs a desktop"]
fn from_the_first_word_to_the_next_version() {
    let Some(_queue) = on_a_desk() else { return };
    let own = Version::own().to_string();
    let exe = installed("live", &own);
    *EXE.lock().unwrap() = Some(exe.clone());
    let new = exe.with_file_name("ButterSmooth.new.exe");
    let b = program("0.99.0", "well");
    *shop().file.lock().unwrap() = b.clone();
    *shop().latest.lock().unwrap() = Some(answer("0.99.0", "slow", &b));

    // A version is there: the packet comes, and says so once.
    let mut a = begin(&Memory { ran: own.clone(), ..Default::default() });
    a.run_for(1500);
    assert!(a.st.update.sign().is_none() && a.screens[0].packet().is_none());
    a.look_for_update();
    until(&mut a, 3000, "nothing was found", |a| a.st.update.sign() == Some(Sign::Offer));
    until(&mut a, 1500, "it says nothing", |a| a.screens[0].talks());
    assert_eq!(a.memory.spoken, 1);
    until(&mut a, 5000, "it does not stop", |a| !a.screens[0].talks());
    assert!(a.waiting(Tick::Lure) && !a.waiting(Tick::Bubble));

    // Whoever points at it reads what it is, and it has no need to speak any more.
    reads(&mut a, "un clic suffit");
    assert!(a.memory.pointed && tip(&a).is_some_and(|t| t.starts_with("Mise à jour 0.99.0\n")), "{:?}", tip(&a));

    // A click fetches it, another one gives it up, and nothing is left of it.
    click(&mut a);
    click(&mut a);
    until(&mut a, 2000, "a double click is one", |a| matches!(a.st.update.stage, Stage::Fetching(v) if v > 0.1));
    a.run_for(400);
    click(&mut a);
    assert_eq!(a.st.update.sign(), Some(Sign::Offer));
    a.run_for(600);
    assert!(a.st.update.stage == Stage::Rest && !new.exists());

    // While something is full screen it is fetched, and then it waits. It does not say anything either.
    a.newer.busy = Some(Busy { covered: true, ..Default::default() });
    a.covered = vec![1];
    click(&mut a);
    until(&mut a, 8000, "it does not get there", |a| a.st.update.stage == Stage::Held);
    a.run_for(300);
    a.covered.clear();
    a.run_for(300);
    assert!(new.exists() && !a.screens[0].talks() && update::tests::version(&exe) == own);
    // Whoever points at it reads why.
    reads(&mut a, "en plein écran");
    // That is over: now it says that it is ready, and still waits for a click.
    a.point(0, None);
    a.run_for(100);
    a.newer.busy = Some(Busy::default());
    a.lure();
    assert!(a.screens[0].talks() && a.st.update.stage == Stage::Held);
    a.run_for(3500);
    assert!(!a.screens[0].talks() && a.st.update.stage == Stage::Held);

    // The click: the two change places, and the old one is told to watch over it.
    click(&mut a);
    assert_eq!(a.st.update.sign(), Some(Sign::Restarting));
    until(&mut a, 5000, "it does not change places", |a| a.waiting(Tick::Await));
    assert_eq!(update::tests::version(&exe), "0.99.0");
    assert!(!a.quit, "it only goes when the next one has its bar");
    // It comes to nothing, and the old one writes that down. Then this one stays, says so, and does not offer it again by itself.
    a.run_for(1200);
    assert_eq!(a.st.update.stage, Stage::Ready);
    let mut m: Memory = store::load(&update::memory_file());
    m.failed = "0.99.0".into();
    store::save(&update::memory_file(), &m).unwrap();
    until(&mut a, 1500, "it does not notice", |a| a.st.update.stage != Stage::Ready);
    assert!(matches!(a.st.update.stage, Stage::Failed(_)) && a.st.update.sign() == Some(Sign::Offer));
    reads(&mut a, "n’a pas démarré");
    assert!(a.memory.bad == "0.99.0" && !a.quit);

    // Out of sight until the next one.
    a.hush_packet();
    a.run_for(500);
    assert!(a.memory.hushed && a.screens[0].packet().is_none());
    drop(a);
    *EXE.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// From a version that is five steps back: once it is there, one light moment and one word, and then only the block.
#[test]
#[ignore = "needs a desktop"]
fn once_the_next_version_is_there() {
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory { ran: "0.0.5".into(), spoken: 2, ..Default::default() });
    assert_eq!(a.st.update.sign(), Some(Sign::News));
    a.run_for(100);
    assert!(!a.screens[0].butters() && a.st.update.landing && a.screens[0].packet().is_some());
    until(&mut a, 2500, "no butter", |a| a.screens[0].butters());
    assert!(!a.screens[0].talks() && a.screens[0].lights().0 > 0);
    until(&mut a, 2500, "not a word", |a| a.screens[0].talks());
    assert!(!a.screens[0].butters() && a.screens[0].lights().0 == 0);
    until(&mut a, 5000, "it does not stop", |a| !a.screens[0].talks());
    assert!(!a.waiting(Tick::Lure) && a.shown.panel.is_none(), "nothing opens by itself, and nothing goes on");
    // The block leads to what is new, and is gone after that.
    click(&mut a);
    a.run_for(500);
    assert!(a.panel() == Some(&What::Update) && !a.memory.unread, "{:?}", a.panel());
    a.close(false);
    a.run_for(600);
    assert!(a.screens[0].packet().is_none());
    // The next start of the same version is no news.
    assert_eq!(a.memory.clone().begin(Version::own(), true, util::now()), None);
}

/// Somebody talks on Discord, with an open microphone.
fn calls(a: &mut App) {
    a.st.call = Some(crate::views::bar::sample_call());
    a.st.in_use.microphone = vec!["Discord".into()];
    a.dirty |= topic::ALL;
}
/// All of it in a call, which is no reason for anything: the packet gives its sign and speaks soon after it has come, whoever rests on it
/// reads one tip until the bar restarts, and that is not held up either.
#[test]
#[ignore = "needs a desktop"]
fn a_new_version_during_a_call() {
    use crate::surface::TIPS;
    let Some(_queue) = on_a_desk() else { return };
    let own = Version::own().to_string();
    let exe = installed("call", &own);
    *EXE.lock().unwrap() = Some(exe.clone());
    let b = program("0.99.0", "well");
    *shop().file.lock().unwrap() = b.clone();
    *shop().latest.lock().unwrap() = Some(answer("0.99.0", "slow", &b));
    let mut a = begin(&Memory { ran: own.clone(), ..Default::default() });
    a.newer.busy = None;
    a.run_for(1200);
    calls(&mut a);
    a.look_for_update();
    until(&mut a, 3000, "nothing was found", |a| a.st.update.sign() == Some(Sign::Offer));
    until(&mut a, 2500, "it is dead", |a| a.screens[0].talks());
    assert_eq!(a.memory.spoken, 1);
    until(&mut a, 5000, "it does not stop", |a| !a.screens[0].talks());

    // From here on the pointer lies still on the packet.
    let before = TIPS.get();
    reads(&mut a, "un clic suffit");
    a.run_for(500);
    let (h, (x, y)) = (a.screens[0].input, at(&a));
    let lies = a.screens[0].tip_rect().unwrap();
    println!("made {} times until it is clicked", TIPS.get() - before);
    win::push(Ev::Press(h, Button::Left, x, y));
    a.run_for(30);
    win::push(Ev::Release(h, Button::Left, x, y));
    let mut said = std::collections::BTreeSet::new();
    let since = std::time::Instant::now();
    let mut made = TIPS.get();
    while a.st.update.stage != Stage::Ready {
        a.run_for(5);
        if TIPS.get() != made {
            made = TIPS.get();
            println!("made anew at {:?}, {} ms after the click", a.st.update.stage, since.elapsed().as_millis());
        }
        assert!(since.elapsed() < Duration::from_secs(12), "{:?}", a.st.update.stage);
        assert_eq!(a.screens[0].tip_rect(), Some(lies), "it moves at {:?}", a.st.update.stage);
        said.extend(match a.st.update.sign() {
            Some(Sign::Loading(v)) => Some((v * 100.0) as u32),
            _ => None,
        });
    }
    a.run_for(200);
    assert_eq!(a.screens[0].tip_rect(), Some(lies));
    println!("one tip through {} steps of the download, {} times made", said.len(), TIPS.get() - before);
    assert!(said.len() > 8 && TIPS.get() - before == 1, "{said:?}: {}", TIPS.get() - before);
    assert!(!a.screens[0].talks(), "whoever reads it is not spoken to");
    until(&mut a, 5000, "a call holds it up", |a| a.waiting(Tick::Await));
    assert_eq!(update::tests::version(&exe), "0.99.0");
    drop(a);
    *EXE.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The butter passes whatever somebody is talking about. If it cannot be seen it waits, and comes as soon as it can.
#[test]
#[ignore = "needs a desktop"]
fn the_butter_is_never_lost() {
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory { ran: "0.0.5".into(), ..Default::default() });
    a.newer.busy = None;
    calls(&mut a);
    until(&mut a, 2500, "a call keeps it away", |a| a.screens[0].butters());
    until(&mut a, 2500, "it does not end", |a| !a.screens[0].butters());
    until(&mut a, 2500, "not a word", |a| a.screens[0].talks());
    until(&mut a, 5000, "it does not stop", |a| !a.screens[0].talks());

    let again = |a: &mut App| {
        (a.newer.fresh, a.newer.done, a.newer.kept, a.newer.held) = (true, false, None, None);
        (a.st.update.landing, a.st.update.news) = (true, true);
        a.dirty |= topic::UPDATE;
        a.later(Tick::Lure, 10);
    };
    type Way = (&'static str, fn(&mut App, bool));
    let ways: [Way; 3] = [
        ("a panel is open", |a, on| if on { a.open(What::Start, Some(1), None) } else { a.close(false) }),
        ("something is presented", |a, on| a.newer.busy = Some(Busy { covered: on, ..Default::default() })),
        ("the computer is locked", |a, on| a.newer.busy = Some(Busy { locked: on, ..Default::default() })),
    ];
    for (why, set) in ways {
        set(&mut a, true);
        a.run_for(60);
        again(&mut a);
        a.run_for(700);
        assert!(!a.screens[0].butters() && a.newer.fresh && a.newer.held.is_some_and(|h| h.why == why), "{why}: {:?}", a.newer.held.map(|h| h.why));
        set(&mut a, false);
        let since = std::time::Instant::now();
        // Something always happens at some time. Here it is this.
        while !a.screens[0].butters() {
            assert!(since.elapsed() < Duration::from_millis(3000), "{why}: it is lost");
            a.dirty |= topic::CLOCK;
            a.run_for(20);
        }
        println!("{why}: it comes {} ms after that is over", since.elapsed().as_millis());
        assert!(!a.newer.fresh && a.newer.held.is_none());
        a.run_for(1800);
        a.bubble_goes();
    }
    // Those two are looked at anew all the time, and on this desktop there is nothing.
    a.covered = vec![1];
    assert_eq!(a.hidden_by(), Some("something is full screen"));
    (a.covered, a.game) = (vec![], true);
    assert_eq!(a.hidden_by(), Some("a game runs"));
    a.game = false;
    a.covered = vec![2];
    assert_eq!(a.hidden_by(), None, "full screen on another screen is in nobody's way");
    a.covered.clear();
    // After a long time it is about nothing any more, and the block just stands there. So it does with animations off.
    a.newer.busy = Some(Busy { locked: true, ..Default::default() });
    again(&mut a);
    a.newer.kept = std::time::Instant::now().checked_sub(KEEPS);
    a.run_for(300);
    assert!(!a.newer.fresh && !a.st.update.landing && a.newer.held.is_none() && !a.waiting(Tick::Lure));
    a.newer.busy = Some(Busy::default());
    a.motion.reduced = true;
    again(&mut a);
    a.run_for(300);
    assert!(!a.newer.fresh && !a.screens[0].butters() && a.screens[0].lights().0 == 0 && !a.st.update.landing);
}

/// A sign that is due while a panel is open is given once that is closed, and none is lost.
#[test]
#[ignore = "needs a desktop"]
fn a_sign_waits_for_a_panel() {
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory { ran: Version::own().to_string(), ..Default::default() });
    a.run_for(600);
    a.open(What::Start, Some(1), None);
    a.run_for(400);
    let b = program("0.99.0", "well");
    *shop().latest.lock().unwrap() = Some(answer("0.99.0", "slow", &b));
    a.look_for_update();
    until(&mut a, 3000, "nothing was found", |a| a.st.update.sign() == Some(Sign::Offer));
    a.run_for(2200);
    assert!(a.memory.spoken == 0 && a.newer.held.is_some_and(|h| h.why == "a panel is open") && !a.screens[0].talks());
    a.close(false);
    until(&mut a, 2000, "it is lost", |a| a.screens[0].talks());
    assert!(a.memory.spoken == 1 && a.newer.held.is_none());
}

/// Three screens: the packet, what it says and the butter are on the main one only, and the others do not even make room for them.
#[test]
#[ignore = "needs a desktop"]
fn only_on_the_main_screen() {
    let Some(_queue) = with_screens(&[7, 8, 9]) else { return };
    let mut a = begin(&Memory { ran: "0.0.5".into(), ..Default::default() });
    let mains = |a: &App| a.screens.iter().map(|s| (s.m.id == 7, s.packet().is_some(), s.talks(), s.butters())).collect::<Vec<_>>();
    let only = |a: &App| mains(a).iter().all(|m| m.0 || (m.1, m.2, m.3) == (false, false, false));
    a.run_for(100);
    assert!(a.screens.len() == 3 && a.st.main == 7, "{:?}", mains(&a));
    let wide = |a: &App| a.screens.iter().map(|s| s.island(Island::Status).map_or(0.0, |r| r.w)).collect::<Vec<_>>();
    let mut seen = [false; 3];
    let since = std::time::Instant::now();
    while since.elapsed() < Duration::from_millis(6000) {
        a.run_for(10);
        assert!(only(&a) && a.screens.iter().all(|s| s.m.id == 7 || s.lights().0 == 0), "{:?}", mains(&a));
        let m = mains(&a).into_iter().find(|m| m.0).unwrap();
        seen = [seen[0] || m.1, seen[1] || m.2, seen[2] || m.3];
    }
    assert_eq!(seen, [true; 3], "the main one has all of them");
    let w = wide(&a);
    assert!(w[0] > w[1] + 10.0 && w[1] == w[2], "{w:?}");

    // Something is full screen there, so its bar is gone. The offer waits, and does not go to another screen instead.
    let own = Version::own();
    a.st.update = Update {
        release: Some(smooth_core::release::Release {
            version: Version(own.0, own.1 + 1, 0),
            day: None,
            body: String::new(),
            url: String::new(),
            api: String::new(),
            size: 1,
            sum: String::new(),
            page: String::new(),
        }),
        ..Default::default()
    };
    a.memory.spoken = 0;
    a.dirty |= topic::UPDATE;
    until(&mut a, 5000, "it does not stop", |a| !a.screens[0].talks());
    let covers = |a: &mut App, on: bool| {
        a.covered = if on { vec![7] } else { vec![] };
        a.aside();
    };
    covers(&mut a, true);
    a.lure();
    assert!(a.memory.spoken == 0 && a.waiting(Tick::Lure) && mains(&a).iter().all(|m| !m.2), "{:?}", mains(&a));
    covers(&mut a, false);
    a.lure();
    assert!(a.memory.spoken == 1 && only(&a) && mains(&a)[0].2, "{:?}", mains(&a));
    // And if that happens while it is saying something, nothing is left floating over it.
    covers(&mut a, true);
    a.run_for(20);
    assert!(mains(&a).iter().all(|m| !m.2) && !a.waiting(Tick::Bubble), "{:?}", mains(&a));
}

/// The notes: they open on the first scene and go on by themselves until somebody touches anything, there is never more than one scene, and once
/// they are closed nothing is left of them.
#[test]
#[ignore = "needs a desktop"]
fn one_scene_after_the_other() {
    use crate::showcase::Sight;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory { ran: "0.0.5".into(), ..Default::default() });
    a.run_for(300);
    let md = crate::render::told(&["clock", "themes", "clips"], true);
    a.st.update.papers = vec![smooth_core::paper::read(Version::own(), None, &md, "fr")];
    let shows = |a: &App| a.screens[0].showcase().and_then(|s| s.shows());
    let count = |a: &App| a.screens[0].showcase().map_or(0, |s| s.count());
    let key = |a: &mut App, k: VIRTUAL_KEY| {
        win::push(Ev::Key(k.0));
        a.run_for(60);
    };
    a.open(What::Update, Some(1), None);
    a.run_for(700);
    assert!(shows(&a) == Some(Sight::Clock) && a.st.update.runs && a.waiting(Tick::Turn), "{:?}", shows(&a));
    until(&mut a, 7000, "it does not go on", |a| shows(a) == Some(Sight::Themes));
    a.run_for(900);
    assert_eq!(count(&a), 1, "the one before is gone");
    // The keyboard: from now on it stays.
    key(&mut a, VK_DOWN);
    assert!(shows(&a) == Some(Sight::Clips) && !a.st.update.runs && !a.waiting(Tick::Turn), "{:?}", shows(&a));
    a.run_for(1500);
    assert!(a.waiting(Tick::Perform) && count(&a) == 1);
    // Quickly there and back again.
    for k in [VK_UP, VK_UP, VK_DOWN, VK_DOWN, VK_UP] {
        key(&mut a, k);
    }
    assert_eq!(shows(&a), Some(Sight::Themes));
    a.run_for(900);
    assert_eq!(count(&a), 1);
    // The last page is only to be read, and nothing is done by itself there.
    key(&mut a, VK_END);
    a.run_for(900);
    assert!(count(&a) == 0 && a.st.update.page == 4 && !a.waiting(Tick::Perform), "{}", a.st.update.page);
    key(&mut a, VK_ESCAPE);
    a.run_for(900);
    assert!(a.panel().is_none() && a.screens[0].showcase().is_none());

    // The same when the pointer comes to them. Then they are closed in the middle of a scene.
    a.open(What::Update, Some(1), None);
    a.run_for(700);
    assert!(a.st.update.runs && a.st.update.page == 0);
    let (s, r) = (&a.screens[0], a.screens[0].pop_rect().unwrap());
    let ev = Ev::Move(s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32);
    win::push(ev);
    a.run_for(100);
    assert!(!a.st.update.runs && !a.waiting(Tick::Turn));
    a.turn_to(1, true);
    a.run_for(2500);
    a.close(false);
    a.run_for(2500);
    assert!(a.panel().is_none() && !a.waiting(Tick::Perform) && !a.waiting(Tick::Turn));
}

/// The notes of this version, by somebody who comes from the one before: they go through the scenes, stop at the question and wait there. A no
/// leads on and is remembered, a yes opens the welcome, and without an answer it is there the next time.
#[test]
#[ignore = "needs a desktop"]
fn the_notes_ask_once() {
    use crate::showcase::{Seat, Sight};
    if !crate::bench::alone(module_path!(), "the_notes_ask_once") {
        return;
    }
    let Some(_queue) = on_a_desk() else { return };
    let mut a = begin(&Memory { ran: "0.1.0".into(), ..Default::default() });
    let md = include_str!("../../../../CHANGELOG.md").split("\n## ").nth(1).and_then(|t| t.split_once('\n')).unwrap().1;
    a.st.update.papers = vec![smooth_core::paper::read(Version::own(), None, md, "fr")];
    let asks = || store::load::<Memory>(&update::memory_file()).unwelcomed;
    let seat = |a: &App| a.screens[0].showcase().and_then(|s| s.seat());
    a.run_for(500);
    assert!(asks() && a.may_ask_again());
    a.open(What::Update, Some(1), None);
    a.run_for(1300);
    assert_eq!(seat(&a), Some(Seat::Dot));
    for (i, s) in [Sight::Mails, Sight::Tabs, Sight::Volume, Sight::Tips].into_iter().enumerate() {
        until(&mut a, 9000, "it does not go on", |a| a.screens[0].showcase().and_then(|c| c.shows()) == Some(s));
        assert!(a.st.update.page == i && a.st.update.runs, "{s:?}");
        // All of it has been seen before the next one comes.
        until(&mut a, s.stays().as_millis() as u64 - 100, &format!("{s:?} is not through"), |a| a.screens[0].showcase().is_some_and(|c| c.over()));
    }
    until(&mut a, 9000, "the question does not come", |a| a.st.update.page == 4);
    a.run_for(4000);
    assert!(a.st.update.page == 4 && !a.waiting(Tick::Turn) && !a.waiting(Tick::Perform) && asks());
    assert_eq!(seat(&a), Some(Seat::Asks));
    // Closed without a word.
    a.close(false);
    a.run_for(900);
    assert!(asks() && a.panel().is_none());
    a.open(What::Update, Some(1), None);
    a.run_for(500);
    assert!(a.st.update.asks);
    a.turn_to(4, true);
    a.run_for(1500);
    let key = a.keyboard();
    a.act(Act::Again(false), key);
    a.run_for(2500);
    assert!(a.st.update.page == 5 && a.panel() == Some(&What::Update) && !asks() && a.st.tour.is_none());
    assert_eq!(seat(&a), Some(Seat::End));
    // There and back in a hurry: it ends where it belongs.
    for i in [0, 4, 5, 4, 0, 5, 0] {
        a.turn_to(i, true);
        a.run_for(130);
    }
    a.run_for(2500);
    assert_eq!(seat(&a), Some(Seat::Dot));
    a.close(false);
    a.run_for(900);
    a.open(What::Update, Some(1), None);
    a.run_for(500);
    assert!(!a.st.update.asks && crate::views::update::pages(&a.st, a.screens[0].ctx) == 5, "it is asked again");
    a.close(false);
    a.run_for(600);
    // And a yes.
    a.memory.unwelcomed = true;
    a.open(What::Update, Some(1), None);
    a.run_for(500);
    a.turn_to(4, true);
    a.run_for(1200);
    let key = a.keyboard();
    a.act(Act::Again(true), key);
    // The page closes, and the welcome does not keep anybody waiting.
    until(&mut a, 700, "the welcome does not come", |a| matches!(a.panel(), Some(What::Welcome(_))));
    a.run_for(2500);
    assert_eq!((a.panel().filter(|p| **p == What::Update), a.st.tour.is_some_and(|t| t.again), asks()), (None, true, false));
}
