// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The questions of the very first start in a real program, on a desktop nobody sees and with pretended screens.
use super::*;
use crate::app::{file, Run};
use smooth_core::config::{Config, Glass, Island};
use smooth_core::tour::Choice;
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

fn desk(name: PCWSTR, screens: i32) -> Option<windows::System::DispatcherQueueController> {
    std::env::var_os("SMOOTH_HOME")?;
    let one = |i: i32| Monitor { id: 1 + i as isize, name: String::new(), x: -30000 + 2000 * i, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: i == 0 };
    crate::bench::SCREENS.set((0..screens).map(one).collect());
    let _ = std::fs::create_dir_all(smooth_platform::util::data_dir());
    unsafe {
        let desk = CreateDesktopW(name, PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).ok()
    }
}
fn begin(name: PCWSTR, screens: i32) -> Option<(windows::System::DispatcherQueueController, App)> {
    let queue = desk(name, screens)?;
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex) = (false, false);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
    a.run_for(1500);
    assert!(a.panel().is_none() && a.st.tour.is_none(), "a trial asks nothing by itself");
    a.tour_goes_on();
    until(&mut a, 3000, "it does not come", |a| at(a) == Some(Moment::Style));
    a.run_for(120);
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
    if !crate::bench::alone(module_path!(), "from_the_first_question_to_the_last") {
        return;
    }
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
    assert!(a.tour_key(VK_LEFT, false) && a.st.cfg.look.scheme == "ember", "the arrows choose too");

    assert!(a.tour_key(VK_RETURN, false));
    a.run_for(300);
    assert_eq!(at(&a), Some(Moment::Clock));
    let face = a.st.cfg.home.face;
    assert!(a.tour_key(VK_RIGHT, false) && a.st.cfg.home.face != face && at(&a) == Some(Moment::Clock));
    go(&mut a, Go::Next);
    assert_eq!(at(&a), Some(Moment::Widgets));
    let before = a.st.cfg.bar.order.clone();
    go(&mut a, Go::Put(Island::Cpu, true));
    go(&mut a, Go::Put(Island::Clips, true));
    go(&mut a, Go::Put(Island::Clips, false));
    assert!(a.st.cfg.bar.row.has(Island::Cpu) && !a.st.cfg.bar.row.has(Island::Clips));
    assert!(before.iter().all(|i| a.st.cfg.bar.order.contains(i)), "nothing else has gone");

    go(&mut a, Go::Next);
    assert_eq!(at(&a), Some(Moment::Music));
    go(&mut a, Go::Source(1));
    assert!(a.st.tour.unwrap().source == Some(1) && at(&a) == Some(Moment::Music));
    go(&mut a, Go::Next);
    assert_eq!(at(&a), Some(Moment::Extras));
    let took = until(&mut a, 2500, "nothing happens by itself", |a| a.st.tour.is_some_and(|t| t.copied && t.fired));
    println!("the popper goes off after {took} ms");
    // Another window comes to the front: all but the block makes room, and a click on that brings it back.
    a.tour_aside();
    a.run_for(900);
    let n = a.screens.iter().position(|s| s.m.id == a.st.main).unwrap();
    assert!(a.panel().is_none() && a.st.tour.is_some() && !a.screens[n].is_laid() && !a.waiting(Tick::Tour));
    let (w, h) = (1920, 1080);
    assert!((0..w).step_by(8).any(|x| (h - 160..h).step_by(8).any(|y| a.screens[n].on_actor(x as f32, y as f32))), "nothing leads back");
    a.tour_returns();
    a.run_for(200);
    assert!(at(&a) == Some(Moment::Extras) && a.screens[n].is_laid());

    // Something has all of the screen, or the bar is being arranged: the welcome is in the bar at once, and back at the same step when
    // that is over. It leaves the keyboard to whoever has it.
    // There is no film here, so what is in front may not be asked about meanwhile.
    a.covered = vec![a.st.main];
    a.tour_folds();
    a.settle();
    assert!(a.panel().is_none() && !a.screens[n].is_laid() && a.st.tour.is_some_and(|t| t.folded && t.at == Moment::Extras));
    a.tour_goes_on();
    assert!(a.panel().is_none(), "it comes back over a film");
    a.covered.clear();
    a.tour_may_come();
    until(&mut a, 1500, "it does not come back after a film", |a| at(a) == Some(Moment::Extras));
    a.run_for(100);
    assert!(a.screens[n].is_laid() && a.st.tour.is_some_and(|t| t.quiet && t.stands()));
    a.act(Act::Arrange(true), key);
    a.run_for(400);
    assert!(a.st.arranging.is_some() && a.panel().is_none() && !a.screens[n].is_laid());
    a.end_arrange(false);
    until(&mut a, 1500, "it does not come back after arranging", |a| at(a) == Some(Moment::Extras));
    // The program ends in the middle, and goes on there the next time.
    crate::disk::finish();
    a.st.tour = None;
    a.tour_begins();
    assert!(a.st.tour.is_some_and(|t| t.at == Moment::Extras && !t.fresh));

    go(&mut a, Go::Next);
    assert_eq!((at(&a), others(&a)), (Some(Moment::Ready), Some(Choice::Same)));
    go(&mut a, Go::Others(Choice::Light));
    assert_eq!((at(&a), others(&a)), (Some(Moment::Ready), Some(Choice::Light)));
    // Somebody does not want it to start with Windows, and the computer is started anew before they have come to the end.
    assert!(a.st.tour.is_some_and(|t| t.boot && !t.said));
    go(&mut a, Go::Boot);
    crate::disk::finish();
    a.st.tour = None;
    a.tour_begins();
    assert!(a.st.tour.is_some_and(|t| t.at == Moment::Ready && !t.boot && t.said), "a no has become a yes");
    // The Windows key can be tried: Start takes the place of the card, and gives it back.
    let main = a.st.main;
    a.open(What::Start, Some(main), None);
    a.run_for(500);
    assert!(a.panel() == Some(&What::Start) && a.st.tour.is_some());
    a.close(true);
    let took = until(&mut a, 1500, "the card does not come back", |a| at(a) == Some(Moment::Ready));
    println!("back {took} ms after Start has closed");

    assert!(!welcomed());
    go(&mut a, Go::Next);
    a.run_for(1200);
    assert!(a.panel().is_none() && a.st.tour.is_none() && a.shown.tip.is_none() && welcomed());
    assert_eq!(crate::install::autostart(), starts, "a copy with a borrowed folder does not start with Windows");
    a.tour_goes_on();
    assert!(a.panel().is_none(), "nor is it ever asked again");
    assert!(![Tick::Tour, Tick::Shows].into_iter().any(|t| a.waiting(t)));
    until(&mut a, 2500, "something is left of it", |a| a.screens.iter().all(|s| !s.is_laid() && s.in_the_air() == 0));
    crate::disk::finish();
    assert!(!left().exists() && a.screens.iter().all(|s| !s.is_laid() && s.in_the_air() == 0), "something is left of it");
}

/// All that is written down, but for what the program writes by itself while it runs.
fn written() -> Vec<(String, Vec<u8>)> {
    crate::disk::finish();
    let ours = ["config.toml", "tour.json", "update.json", "tips.json"];
    ours.iter().filter_map(|n| Some((n.to_string(), std::fs::read(file(n)).ok()?))).collect()
}
/// Somebody who has had the program for long, and has set it up as they like it.
fn settled() -> Config {
    use smooth_core::config::{Face, Mailbox, Width};
    let mut c = Config::default();
    (c.general.language, c.general.updates, c.feeds.clipboard, c.look.glass, c.general.welcomed) = ("fr".into(), false, false, Glass::Solid, true);
    (c.ai.t3, c.ai.codex) = (false, false);
    (c.look.scheme, c.home.face, c.music.source) = ("paper".into(), Face::Ring, smooth_core::sites::TUBE.into());
    c.bar.order = vec![Island::Music, Island::Cpu, Island::Apps, Island::Disk, Island::Mail, Island::System, Island::Status];
    c.bar.resize(Island::Cpu, Width::Compact);
    c.bar.resize(Island::Disk, Width::Wide);
    // Nobody is asked for these: it is switched off.
    c.mail.accounts = vec![Mailbox { server: "imap.example".into(), user: "lea@example.com".into(), name: "Voile".into(), colour: 2, ..Default::default() }];
    c.mail.offered = true;
    c
}
/// Whoever goes through it once more finds every choice as it is, and may stop at any moment in any way: nothing is lost, nothing is set
/// back, and what was only looked at is not written down.
#[test]
#[ignore = "needs a desktop"]
fn once_more_and_nothing_is_lost() {
    if !crate::bench::alone(module_path!(), "once_more_and_nothing_is_lost") {
        return;
    }
    let Some(_queue) = desk(w!("ButterSmoothTourB"), 2) else { return };
    settled().save(&file("config.toml")).unwrap();
    smooth_core::store::save(&crate::update::memory_file(), &smooth_core::release::Memory { ran: "0.1.0".into(), anew: true, ..Default::default() }).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
    a.run_for(1200);
    let starts = crate::install::autostart();
    a.arrived();
    assert!(a.st.update.asks, "whoever comes from 0.1.0 is asked");
    // Yes, out of the notes: they close, and the card comes.
    let main = a.st.main;
    a.open(What::Update, Some(main), None);
    a.run_for(500);
    let key = a.keyboard();
    a.act(Act::Again(true), key);
    until(&mut a, 4000, "it does not come", |a| at(a) == Some(Moment::Style));
    assert!(!a.memory.unwelcomed && a.welcoming() && a.st.cfg.general.welcomed);
    assert!(a.st.tour.is_some_and(|t| t.source == Some(0) && t.boot == a.st.autostart), "it begins with what there is");
    a.act(Act::Tour(Go::Skip), key);
    a.run_for(300);
    let (all, was) = (a.st.cfg.clone(), written());
    assert_eq!(all, settled(), "a look at the first card changes nothing");
    assert!(was.iter().all(|w| w.0 != "tour.json"));

    let ways = ["skip", "escape", "film", "game", "restart"];
    let steps = [Moment::Style, Moment::Clock, Moment::Widgets, Moment::Music, Moment::Extras, Moment::Ready];
    for (n, step) in steps.iter().enumerate() {
        for way in ways {
            let what = format!("{way} on {step:?}");
            a.tour_again();
            until(&mut a, 4000, &what, |a| at(a) == Some(Moment::Style));
            (0..n).for_each(|_| go(&mut a, Go::Next));
            assert_eq!(at(&a), Some(*step), "{what}: an installed copy is not asked to install");
            a.run_for(150);
            match way {
                "skip" => go(&mut a, Go::Skip),
                "escape" => assert!(a.tour_key(VK_ESCAPE, false)),
                "film" | "game" => {
                    (a.game, a.covered) = (way == "game", vec![a.st.main]);
                    a.tour_folds();
                    a.run_for(200);
                    assert!(a.panel().is_none() && a.st.tour.is_some(), "{what}");
                    assert_eq!((&a.st.cfg, &written()), (&all, &was), "{what}, while it is there");
                    a.game = false;
                    a.covered.clear();
                    a.tour_may_come();
                    until(&mut a, 2500, &what, |a| at(a) == Some(*step));
                    go(&mut a, Go::Skip);
                }
                // The computer goes off: nothing of it is anywhere but in memory.
                _ => {
                    assert_eq!(written(), was, "{what}");
                    assert_eq!(Config::load(&file("config.toml")), all, "{what}");
                    a.st.tour = None;
                    a.close(true);
                }
            }
            a.run_for(60);
            assert!(a.st.tour.is_none() && a.panel().is_none() && !a.welcoming(), "{what}");
            assert_eq!(a.st.cfg, all, "{what}");
            assert_eq!(written(), was, "{what}");
        }
    }
    // Right through to the end, without a word: that is no new choice either, and no start with Windows.
    a.tour_again();
    until(&mut a, 4000, "it does not come", |a| at(a) == Some(Moment::Style));
    (0..6).for_each(|_| go(&mut a, Go::Next));
    a.run_for(400);
    assert!(a.st.tour.is_none() && a.st.cfg == all && written() == was);
    assert_eq!(crate::install::autostart(), starts);
    // They have a mailbox already: this opens it, and asks for no second one.
    a.tour_again();
    until(&mut a, 4000, "it does not come", |a| at(a) == Some(Moment::Style));
    (0..4).for_each(|_| go(&mut a, Go::Next));
    go(&mut a, Go::Mailbox);
    a.run_for(200);
    assert!(a.panel() == Some(&What::Mail) && a.st.guide.is_none() && a.st.cfg == all);
    a.close(true);
    until(&mut a, 2500, "it does not come back from the mails", |a| at(a) == Some(Moment::Extras));
    // The screen it is on is unplugged.
    let one = Monitor { id: 2, name: String::new(), x: -28000, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: true };
    a.pretend = vec![one];
    crate::win::push(crate::win::Ev::Display);
    a.run_for(1500);
    assert_eq!(a.st.plugs.len(), 1);
    until(&mut a, 4000, "it does not come on the screen that is left", |a| at(a) == Some(Moment::Extras));
    go(&mut a, Go::Skip);
    a.run_for(200);
    assert_eq!(a.st.cfg, all, "a screen less");
    // What is really chosen counts, as in the settings.
    a.tour_again();
    until(&mut a, 4000, "it does not come", |a| at(a) == Some(Moment::Style));
    a.tour_key(VK_RIGHT, false);
    go(&mut a, Go::Skip);
    assert!(a.st.cfg.look.scheme != "paper" && a.st.cfg.home == all.home && a.st.cfg.bar == all.bar && a.st.cfg.mail == all.mail);
}

/// A download: installing comes first, and whoever only tries it hears of that once more and never again. Nothing is installed here.
#[test]
#[ignore = "needs a desktop"]
fn a_download_is_asked_first_and_reminded_once() {
    if !crate::bench::alone(module_path!(), "a_download_is_asked_first_and_reminded_once") {
        return;
    }
    use crate::resume::Ask;
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTourA"), 1) else { return };
    // Until here it was one that is installed.
    assert_eq!(at(&a), Some(Moment::Style));
    a.st.adrift = true;
    go(&mut a, Go::Back);
    assert_eq!(at(&a), Some(Moment::Install));
    let asks = |a: &App| a.st.guests.hint.as_ref().is_some_and(|h| h.what == Ask::Install);
    for next in [Moment::Style, Moment::Clock, Moment::Widgets, Moment::Music, Moment::Extras, Moment::Ready] {
        go(&mut a, Go::Next);
        assert_eq!(at(&a), Some(next));
    }
    go(&mut a, Go::Next);
    a.run_for(600);
    let when = a.st.cfg.general.install_asks;
    assert!((when - util::now() - tour::REMINDS).abs() < 60 && a.waiting(Tick::Install) && !asks(&a));
    a.consider_installing();
    assert!(!asks(&a) && a.waiting(Tick::Install), "it is too early");
    a.set(|c| c.general.install_asks = 1);
    a.ask_to_install(true);
    assert!(!asks(&a) && a.st.cfg.general.install_asks == 1, "nobody is there");
    a.ask_to_install(false);
    a.run_for(300);
    assert!(asks(&a) && a.st.cfg.general.install_asks == 0);
    a.reply(crate::resume::Reply::No);
    a.cancel(Tick::Install);
    a.think_of_installing();
    a.ask_to_install(false);
    assert!(!asks(&a) && !a.waiting(Tick::Install), "once is once");
    // Somebody has installed it by hand meanwhile.
    a.set(|c| c.general.install_asks = 1);
    a.st.adrift = false;
    a.ask_to_install(false);
    assert!(!asks(&a) && a.st.cfg.general.install_asks == 0);
}

#[test]
#[ignore = "needs a desktop"]
fn one_screen_and_away_with_it() {
    if !crate::bench::alone(module_path!(), "one_screen_and_away_with_it") {
        return;
    }
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTour1"), 1) else { return };
    (0..5).for_each(|_| go(&mut a, Go::Next));
    assert_eq!(at(&a), Some(Moment::Ready));
    go(&mut a, Go::Back);
    assert_eq!(at(&a), Some(Moment::Extras));
    let bar = a.st.cfg.bar.clone();
    assert!(a.tour_key(VK_ESCAPE, false));
    a.run_for(500);
    let says = |a: &App| a.shown.tip.as_ref().is_some_and(|p| p.what == What::Tip(last_word().into()));
    assert!(a.panel().is_none() && a.st.tour.is_none() && welcomed() && says(&a));
    assert!(a.st.cfg.bar == bar, "everything stays as it was left");
    until(&mut a, 5500, "the last word does not go", |a| !says(a));
    a.run_for(500);
    assert!(![Tick::Tour, Tick::Shows].into_iter().any(|t| a.waiting(t)));
}

/// What the program uses in each step while nobody does anything, against the time before and after.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_the_welcome_uses() {
    if !crate::bench::alone(module_path!(), "what_the_welcome_uses") {
        return;
    }
    let Some((_queue, mut a)) = begin(w!("ButterSmoothTourU"), 1) else { return };
    let say = |a: &mut App, what: &str, settle: u64, time: u64| {
        a.run_for(settle);
        let was = crate::bench::used();
        a.run_for(time);
        let now = crate::bench::used();
        let mb = crate::bench::taken(std::process::id()).0;
        println!("{what:12} {:6.2} ms a second, the thread of the interface {:6.2}, {mb:.0} MB", (now[0] - was[0]) * 1000.0 / time as f64, (now[1] - was[1]) * 1000.0 / time as f64);
    };
    for m in ["style", "clock", "widgets", "music", "extras", "ready"] {
        say(&mut a, m, 2500, 3000);
        go(&mut a, Go::Next);
    }
    assert!(a.st.tour.is_none());
    say(&mut a, "closed", 3000, 5000);
    say(&mut a, "later", 5000, 5000);
}
