// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Several screens with different bars, from the first picture to the last. Nothing of the real screens is touched: these
//! are far away from them.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell each_screen -- --ignored --nocapture`.
use crate::acts::At;
use crate::app::{file, App, Run, Tick};
use crate::bench::{stage, SCREENS};
use crate::overlay::{Side, Slot};
use crate::state::*;
use crate::views::topic;
use crate::win::{self, Ev};
use smooth_core::config::{Config, Island, Island::*, Others, Width};
use smooth_core::screens::Reach;
use smooth_platform::util::Monitor;

/// The first one is the main one. Two of them are of the same make.
pub fn desk() -> Vec<Monitor> {
    let one = |n: i32, make: &str, w: i32, h: i32, scale: f32| Monitor {
        id: n as isize,
        name: format!(r"\\?\DISPLAY#{make}#5&1&0&UID{n}#{{e6f07b5f}}"),
        x: -30000 + n * 5000,
        y: -20000,
        w,
        h,
        scale,
        primary: n == 1,
    };
    vec![one(1, "AOC1", 2560, 1440, 1.0), one(2, "DEL3", 2560, 1440, 1.25), one(3, "DEL3", 1440, 2560, 1.0)]
}
pub fn begin(order: &[Island]) -> (windows::System::DispatcherQueueController, App) {
    let queue = stage();
    SCREENS.set(desk());
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard, c.ai.t3, c.ai.codex) = ("fr".into(), true, false, false, false, false);
    c.bar.order = order.to_vec();
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    // The apps that are open are found out about in the meantime.
    a.run_for(3000);
    (queue, a)
}
/// What can be seen on a screen, from left to right.
pub fn on(a: &App, m: isize) -> Vec<Island> {
    let Some(s) = a.screen(m) else { return vec![] };
    let mut all: Vec<_> = s.bar.iter().map(|b| (b.0, b.1.glass.target().rect.x)).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1));
    all.into_iter().map(|b| b.0).collect()
}
fn places(a: &App, m: isize) -> Vec<f32> {
    a.screen(m).unwrap().bar.iter().map(|b| b.1.glass.target().rect.x).collect()
}

#[test]
#[ignore = "needs a desktop"]
fn each_screen_has_its_own_bar() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let all = [Apps, Memory, Cpu, Music, System, Status];
    let seen = [Apps, Memory, Cpu, System, Status];
    let (_queue, mut a) = begin(&all);
    // As it was in the file: the same everywhere.
    for m in [1, 2, 3] {
        assert_eq!(on(&a, m), seen, "{m}");
    }
    assert!(a.waiting(Tick::Stats));

    // One of them gets lighter, and nothing moves on the others.
    let was = [places(&a, 1), places(&a, 2)];
    for i in [Memory, Cpu, Music] {
        a.arrange_row(3, |r| r.take_off(i));
    }
    a.run_for(700);
    assert_eq!((on(&a, 1), on(&a, 2), on(&a, 3)), (seen.to_vec(), seen.to_vec(), vec![Apps, System, Status]));
    assert_eq!([places(&a, 1), places(&a, 2)], was);

    // The song is not on that bar. Its panel opens there all the same, over the clock.
    a.st.track = crate::render::demo(true, None, None).track;
    a.dirty |= topic::MEDIA;
    a.run_for(700);
    assert!(on(&a, 2).contains(&Music) && !on(&a, 3).contains(&Music));
    a.st.mini = true;
    for m in [3, 2] {
        a.open(What::Player, Some(m), None);
        a.run_for(500);
        let p = a.shown.panel.clone().unwrap();
        let (clock, at) = (a.screen(m).unwrap().ctx.w, p.from);
        assert!(at.w > 0.0 && at.x >= 0.0 && at.right() <= clock, "{m}: {at:?}");
        let grown = if m == 3 { Status } else { Music };
        assert_eq!(crate::overlay::panel_owner(&a.st, m, &p.what), Some(grown));
        a.close(false);
        a.run_for(400);
    }
    for w in [What::Start, What::Home, What::Quick(Quick::Main), What::Mail, What::Clips, What::Weather, What::Widget(Memory)] {
        a.open(w.clone(), Some(3), None);
        let from = a.shown.panel.as_ref().unwrap().from;
        assert!(from.w > 0.0 && from.y > 0.0, "{w:?} has no place: {from:?}");
        a.run_for(150);
        a.close(false);
        a.run_for(150);
    }

    // No bar on the second one. It goes, and those on the others do not even move.
    let (was, plugs) = ([places(&a, 1), places(&a, 3)], a.st.plugs.clone());
    a.set(|c| c.bar.switch(&plugs, 2, false));
    a.run_for(20);
    assert_eq!((a.screens.len(), a.st.main), (2, 1));
    a.run_for(1200);
    assert_eq!([places(&a, 1), places(&a, 3)], was);
    a.open(What::Home, Some(2), None);
    assert!(a.shown.panel.as_ref().unwrap().monitor != 2, "there is nothing to open it on");
    a.close(false);
    a.set(|c| c.bar.switch(&plugs, 2, true));
    a.run_for(1800);
    assert_eq!((a.screens.len(), on(&a, 2).contains(&Memory)), (3, true));

    // Pulled out and put back, with other numbers, and another one as the main screen.
    let mut some = desk();
    (some[2].id, some[1].id) = (40, 41);
    a.pretend = vec![some[0].clone()];
    win::push(Ev::Display);
    a.run_for(1500);
    assert_eq!(a.screens.len(), 1);
    a.pretend = vec![some[0].clone(), some[2].clone(), some[1].clone()];
    win::push(Ev::Display);
    a.run_for(2500);
    assert_eq!((on(&a, 40), on(&a, 41).contains(&Memory)), (vec![Apps, System, Status], true));
    (some[0].primary, some[2].primary) = (false, true);
    a.pretend = vec![some[2].clone(), some[0].clone(), some[1].clone()];
    win::push(Ev::Display);
    a.run_for(2500);
    assert!(on(&a, 40).contains(&Memory) && a.st.main == 40, "the main screen has the main bar");

    // Nobody measures what nobody sees.
    a.pretend = desk();
    win::push(Ev::Display);
    a.run_for(2500);
    a.set(|c| c.bar.order = vec![Apps, Music, System, Status]);
    a.run_for(300);
    assert!(!a.waiting(Tick::Stats));
    a.arrange_row(3, |r| r.add(Cpu));
    a.run_for(300);
    assert!(a.waiting(Tick::Stats) && !on(&a, 1).contains(&Cpu));
    a.set(|c| c.bar.switch(&plugs, 3, false));
    a.run_for(1500);
    assert!(!a.waiting(Tick::Stats), "it is on a bar that is not there");
    a.set(|c| c.bar.switch(&plugs, 3, true));
    a.run_for(1500);
    assert!(a.waiting(Tick::Stats) && a.screens.iter().all(|s| s.side == Side::Here));

    // Everything at once, for every screen.
    (a.st.arranging, a.st.reach) = (Some(3), Reach::Everywhere);
    a.arrange_row(3, |r| r.add(Clips));
    a.arrange_row(3, |r| r.size(System, Width::Wide));
    (a.st.arranging, a.st.reach) = (None, Reach::Here);
    a.run_for(700);
    for m in [1, 2, 3] {
        assert!(on(&a, m).contains(&Clips) && a.st.width_on(m, System) == Width::Wide, "{m}");
    }
    let plugs = a.st.plugs.clone();
    a.set(|c| c.bar.lighten(&plugs));
    a.run_for(700);
    assert_eq!((on(&a, 2), on(&a, 3), a.st.cfg.bar.others), (vec![Apps, Status], vec![Apps, Status], Others::Light));
    assert!(a.screen(2).unwrap().surface(Slot::Bar(Clips)).is_none() && on(&a, 1).contains(&Clips));
    assert_eq!((a.dirty, a.beating), (0, false), "and then it is quiet");
}

/// The bar of one screen, arranged with the pointer and the keys.
#[test]
#[ignore = "needs a desktop"]
fn a_widget_follows_the_hand() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let row = [Apps, Memory, Cpu, System, Status];
    let (_queue, mut a) = begin(&[Apps, Memory, Cpu, Music, System, Status]);
    // On the one whose pixels are of another size.
    let m = 2;
    a.arrange(m);
    a.run_for(700);
    let n = a.screens.iter().position(|s| s.m.id == m).unwrap();
    let at = |a: &App, i: Island| {
        let (s, r) = (&a.screens[n], a.screens[n].island(i).unwrap());
        (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
    };
    let mid = |a: &App, i: Island| at(a, i).0;
    let to = |a: &mut App, x: i32, y: i32, ms: u64| {
        win::push(Ev::Move(a.screens[n].input, x, y));
        a.run_for(ms);
    };
    let grab = |a: &mut App, i: Island| {
        let (x, y) = at(a, i);
        win::push(Ev::Press(a.screens[n].input, crate::win::Button::Left, x, y));
        a.run_for(30);
        (x, y)
    };
    let drop = |a: &mut App, x: i32, y: i32| {
        win::push(Ev::Release(a.screens[n].input, crate::win::Button::Left, x, y));
        a.run_for(700);
    };
    // The buttons for it are over the bar, in the middle of the screen, and push nothing aside.
    let tools = a.screens[n].island(Tools).unwrap();
    assert!((tools.cx() - a.screens[n].ctx.w / 2.0).abs() <= 1.0 && tools.bottom() < a.screens[n].island(Apps).unwrap().y, "{tools:?}");
    let press = |a: &mut App, label: &str| {
        let (act, r) = {
            let page = &a.screens[n].surface(Slot::Bar(Tools)).unwrap().page;
            let p = page.order().into_iter().find(|p| page.spot(*p).is_some_and(|s| s.label == label)).unwrap_or_else(|| panic!("no {label}"));
            (page.spot(p).unwrap().act.clone(), a.screens[n].spot(Slot::Bar(Tools), p).unwrap().1)
        };
        a.act(act, At { monitor: m, slot: Slot::Bar(Tools), from: r, x: r.cx(), y: r.cy() });
        a.run_for(300);
    };

    // From the first pixel, and one for one.
    let (x, y) = grab(&mut a, Cpu);
    for d in [1, 2, 3, 7] {
        to(&mut a, x + d, y, 30);
        assert!((mid(&a, Cpu) - x - d).abs() <= 1, "{d}: {} for {}", mid(&a, Cpu), x + d);
    }
    // Before the other one, and let go there: only here.
    let goal = mid(&a, Memory) - 90;
    to(&mut a, goal, y, 60);
    drop(&mut a, goal, y);
    // The music has its place while its bar is arranged.
    let there = |a: &App| -> Vec<Island> { on(a, m).into_iter().filter(|i| *i != Tools).collect() };
    assert_eq!((there(&a), on(&a, 1), on(&a, 3)), (vec![Apps, Cpu, Memory, Music, System, Status], row.to_vec(), row.to_vec()));
    // The Escape key puts it back and arranging goes on. The next one ends it.
    let (_, y) = grab(&mut a, Cpu);
    let goal = mid(&a, System) + 60;
    to(&mut a, goal, y, 60);
    assert_ne!(there(&a)[1], Cpu);
    win::push(Ev::Key(VK_ESCAPE.0));
    a.run_for(700);
    assert_eq!((there(&a)[1], a.st.arranging, a.shown.held), (Cpu, Some(m), None));
    // The pointer leaves for the next screen: what it had stays, and nothing hangs on it any more.
    let (_, y) = grab(&mut a, Memory);
    let edge = a.screens[n].m.x + a.screens[n].m.w;
    for x in [edge - 300, edge - 2, edge + 40, edge + 400] {
        to(&mut a, x, y, 60);
    }
    assert!(a.shown.held.is_none() && matches!(a.grab, crate::input::Grab::None) && a.st.joining.is_none());
    a.run_for(700);
    assert_eq!(a.st.arranging, Some(m));
    let all = there(&a);
    assert!(all.iter().all(|i| a.screens[n].island(*i).unwrap().right() < a.screens[n].ctx.w), "{all:?}");
    // For every screen now, and the choice does not stay.
    press(&mut a, "Tous les écrans");
    a.arrange_row(m, |r| r.take_off(System));
    a.run_for(700);
    assert!([1, 2, 3].iter().all(|m| !on(&a, *m).contains(&System)));
    press(&mut a, "Terminé");
    a.run_for(500);
    assert_eq!((a.st.arranging, on(&a, m).contains(&Tools)), (None, false));
    a.arrange(m);
    assert_eq!(a.st.reach, Reach::Here);
    a.run_for(500);
    win::push(Ev::Key(VK_ESCAPE.0));
    a.run_for(700);
    assert_eq!((a.st.arranging, a.dirty, a.beating), (None, 0, false));
}

/// Whether the others could do with less is asked once, on one of them.
#[test]
#[ignore = "needs a desktop"]
fn the_others_are_offered_less_once() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let row = [Apps, Memory, Cpu, Music, System, Status];
    let (_queue, mut a) = begin(&row);
    a.think_of_others();
    assert!(a.waiting(Tick::Others) && a.st.guests.others.is_none(), "not while somebody only wants to see their bar");
    // Not over an open panel.
    a.open(What::Home, Some(1), None);
    a.about_others();
    assert!(a.st.guests.others.is_none() && a.waiting(Tick::Others) && !a.st.cfg.bar.others_offered);
    a.close(false);
    a.run_for(500);
    a.about_others();
    a.run_for(1200);
    let asks = |a: &App| [1, 2, 3].map(|m| on(a, m).contains(&Music));
    assert_eq!((asks(&a), a.st.cfg.bar.others_offered), ([false, true, false], true));
    let page = &a.screen(2).unwrap().surface(Slot::Bar(Music)).unwrap().page;
    assert!(page.order().into_iter().filter_map(|p| page.spot(p)).any(|s| s.label == "Oui" && matches!(s.act, Act::Lighten(true))));
    // No is no.
    a.lightened(false);
    a.run_for(900);
    assert_eq!((asks(&a), on(&a, 2).len()), ([false; 3], 5));
    a.about_others();
    assert!(a.st.guests.others.is_none() && !a.waiting(Tick::Others));
    // Whoever arranges them meanwhile has answered.
    let again = |a: &mut App| {
        a.set(|c| c.bar.others_offered = false);
        a.about_others();
        a.run_for(900);
        assert!(a.st.guests.others.is_some());
    };
    again(&mut a);
    a.arrange_row(3, |r| r.take_off(Cpu));
    assert!(a.st.guests.others.is_none());
    let plugs = a.st.plugs.clone();
    a.set(|c| c.bar.follow(&plugs, 3));
    // Nobody has said anything.
    again(&mut a);
    a.about_others();
    a.run_for(700);
    assert_eq!((asks(&a), on(&a, 2).len()), ([false; 3], 5));
    // Yes: the others keep the apps and the clock, and the main one all it had.
    again(&mut a);
    a.lightened(true);
    a.run_for(900);
    assert_eq!((on(&a, 1).len(), on(&a, 2), on(&a, 3)), (5, vec![Apps, Status], vec![Apps, Status]));
    assert_eq!((a.dirty, a.beating, a.waiting(Tick::Others)), (0, false, false));
}

/// The page of the settings about the bar, used by its buttons.
#[test]
#[ignore = "needs a desktop"]
fn the_settings_are_about_one_screen() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin(&[Apps, Memory, Cpu, Music, System, Status]);
    let press = |a: &mut App, label: &str, detail: &str| {
        let s = a.screens.own.as_ref().unwrap();
        let page = &s.surface(Slot::Sheet).unwrap().page;
        let spots: Vec<_> = page.order().into_iter().filter_map(|p| page.spot(p)).collect();
        let Some(act) = spots.iter().find(|s| s.label == label && s.detail.contains(detail)).map(|s| s.act.clone()) else {
            panic!("no {label} ({detail}) among {:?}", spots.iter().map(|s| (&s.label, &s.detail)).collect::<Vec<_>>())
        };
        let at = At { monitor: s.m.id, slot: Slot::Sheet, from: Default::default(), x: 0.0, y: 0.0 };
        a.act(act, at);
        a.run_for(700);
    };
    a.open(What::Settings(Page::Bar), None, None);
    a.run_for(1200);
    press(&mut a, "Écran vertical", "");
    assert_eq!(a.st.on_desk(), 3);
    for i in ["Mémoire", "Processeur", "Musique"] {
        press(&mut a, i, "");
    }
    assert_eq!((on(&a, 3), on(&a, 2).len(), a.st.row_on(3).has(Music)), (vec![Apps, System, Status], 5, false));
    press(&mut a, "Large", "Réseau");
    assert!(a.st.width_on(3, System) == Width::Wide && a.st.width_on(1, System) == Width::Normal);
    // Its bar goes, and the switch stays there to bring it back.
    press(&mut a, "Écran vertical", "");
    let switch = |a: &mut App, on: bool| {
        let plugs = a.st.plugs.clone();
        assert_ne!(a.st.cfg.bar.on(&plugs, 3), on);
        a.set(|c| c.bar.switch(&plugs, 3, on));
        a.run_for(1500);
    };
    switch(&mut a, false);
    assert!(a.screens.len() == 2 && a.screens.own.is_some(), "the window of the settings stays");
    switch(&mut a, true);
    assert_eq!(on(&a, 3), [Apps, System, Status]);
    press(&mut a, "Comme l’écran principal", "");
    assert_eq!(on(&a, 3), on(&a, 1));
    // The right button on a widget.
    let says = |a: &App, m, i| crate::views::menu::says(&a.st, m, i);
    assert!(says(&a, 3, Cpu).contains(&"Masquer sur cet écran".into()) && !says(&a, 3, Cpu).contains(&"Comme l’écran principal".into()));
    assert!(says(&a, 1, Cpu).contains(&"Garder seulement sur cet écran".into()) && says(&a, 3, Music).contains(&"Masquer sur cet écran".into()));
    assert!(!says(&a, 1, Status).iter().any(|s| s.starts_with("Masquer")) && !says(&a, 1, Music).iter().any(|s| s.starts_with("Masquer")));
    a.arrange_row(3, |r| r.take_off(Cpu));
    assert!(says(&a, 3, Memory).contains(&"Comme l’écran principal".into()));
    // From the settings it is the chosen screen that is arranged.
    press(&mut a, "Écran de droite", "");
    press(&mut a, "Organiser", "");
    assert_eq!(a.st.arranging, Some(2));
}
