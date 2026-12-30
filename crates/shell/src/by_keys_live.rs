// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar, its menus and its small ways in the whole program, on a desktop nobody sees and with windows of its own:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell by_keys_live::<test> -- --ignored --nocapture`.
use crate::app::{file, App, Run, Tick};
use crate::overlay::Slot;
use crate::state::*;
use crate::ui::Role;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::keys::{Key, With};
use smooth_platform::util::{id, Monitor};
use smooth_platform::wins;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{w, HSTRING, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

struct Hand {
    a: App,
    _queue: windows::System::DispatcherQueueController,
}
fn begin(screens: i32) -> Option<Hand> {
    std::env::var_os("SMOOTH_HOME")?;
    let queue = unsafe {
        // One for each test, or those beside it would find its windows.
        let name = HSTRING::from(format!("ButterSmoothKeys{}", std::process::id()));
        let desk = CreateDesktopW(PCWSTR(name.as_ptr()), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let screen = |n: i32| Monitor { id: n as isize, name: String::new(), x: -30000 + n * 5000, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: n == 1 };
    crate::bench::SCREENS.set((1..=screens).map(screen).collect());
    let _ = std::fs::create_dir_all(smooth_platform::util::data_dir());
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard, c.look.glass) = ("fr".into(), true, false, false, Glass::Solid);
    (c.ai.t3, c.ai.codex, c.resume.on) = (false, false, false);
    c.bar.order = vec![Island::Apps, Island::Memory, Island::Status];
    c.bar.pins = Some(vec!["Notes".into(), "Photos".into()]);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    // The thread that looks for windows would do so on the desktop of whoever sits here. In here only `App::windows` looks.
    a.list = std::sync::mpsc::channel().0;
    a.run_for(1200);
    a.windows();
    a.run_for(300);
    Some(Hand { a, _queue: queue })
}
/// Windows as programs have them, all of one app. The first one is the one in front.
fn open(n: usize) -> Vec<isize> {
    let one = |i: usize| unsafe {
        let title = HSTRING::from(format!("Fenêtre {i}"));
        let h = CreateWindowExW(Default::default(), w!("STATIC"), &title, WS_OVERLAPPEDWINDOW, 40 * i as i32, 40, 640, 400, None, None, None, None).unwrap();
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        id(h)
    };
    let mut all: Vec<isize> = (0..n).rev().map(one).collect();
    all.reverse();
    all
}
impl Hand {
    fn key(&mut self, k: VIRTUAL_KEY) {
        win::push(Ev::Key(k.0));
        self.a.run_for(60);
    }
    /// What the keyboard is on.
    fn on(&self) -> Option<(Slot, Act, String)> {
        let (w, slot, p) = self.a.focus?;
        let s = self.a.screens[self.a.index(w)?].spot(slot, p)?.0;
        Some((slot, s.act.clone(), s.label.clone()))
    }
    fn app(&self) -> Option<String> {
        match self.on()?.1 {
            Act::App(id) => Some(id),
            _ => None,
        }
    }
    fn menu(&self) -> Option<Menu> {
        match &self.a.shown.menu.as_ref()?.what {
            What::Menu(m) => Some(m.clone()),
            _ => None,
        }
    }
    fn labels(&self, slot: Slot) -> Vec<String> {
        let s = self.a.screens.iter().find_map(|s| s.surface(slot)).expect("it is not there");
        s.page.out.spots.iter().filter(|s| s.role != Role::Text).map(|s| s.label.clone()).collect()
    }
    /// The middle of the place with that label.
    fn place(&self, slot: Slot, is: impl Fn(&crate::ui::Spot) -> bool) -> (isize, i32, i32) {
        for s in &self.a.screens {
            let Some(f) = s.surface(slot) else { continue };
            if let Some(p) = f.page.order().into_iter().find(|p| f.page.spot(*p).is_some_and(&is)) {
                let r = s.spot(slot, p).unwrap().1;
                return (s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32);
            }
        }
        panic!("no such place at {slot:?}");
    }
    fn click(&mut self, b: Button, (w, x, y): (isize, i32, i32)) {
        for e in [Ev::Move(w, x, y), Ev::Press(w, b, x, y), Ev::Release(w, b, x, y)] {
            win::push(e);
            self.a.run_for(30);
        }
        self.a.run_for(120);
    }
}

#[test]
#[ignore = "needs a desktop"]
fn along_the_bar_without_a_mouse() {
    let Some(mut h) = begin(1) else { return };
    let mine = open(2);
    h.a.windows();
    h.a.run_for(200);
    let ours = h.a.st.owner[&mine[0]].clone();
    // To the first app, and pressed again to the next one, around and back.
    h.a.key(Key::Bar(false));
    h.a.run_for(80);
    assert!(h.a.walking && h.a.panel().is_none());
    let all: Vec<String> = h.a.st.tasks_on(1).iter().map(|t| t.id.clone()).collect();
    assert_eq!(h.app(), Some(all[0].clone()));
    for want in all[1..].iter().chain(&all[..1]) {
        h.a.key(Key::Bar(false));
        h.a.run_for(40);
        assert_eq!(h.app().as_ref(), Some(want));
    }
    h.a.key(Key::Bar(true));
    h.a.run_for(40);
    assert_eq!(h.app(), all.last().cloned());

    // With the arrows everything is reached once, from left to right and around.
    h.key(VK_HOME);
    let first = h.on().unwrap();
    assert_eq!(first.2, "Démarrer");
    let (mut seen, mut slots) = (vec![first.2.clone()], vec![]);
    for _ in 0..60 {
        h.key(VK_RIGHT);
        let on = h.on().expect("the keyboard is nowhere");
        if on.2 == first.2 {
            break;
        }
        slots.push(on.0);
        seen.push(on.2);
    }
    println!("{seen:?}");
    assert!(seen.len() > all.len() + 2 && seen.len() < 60);
    assert!(slots.contains(&Slot::Bar(Island::Memory)) && slots.contains(&Slot::Bar(Island::Status)));
    assert_eq!(h.on().unwrap().2, first.2);
    h.key(VK_LEFT);
    assert_eq!(h.on().unwrap().2, *seen.last().unwrap());
    // Tab goes by widgets.
    h.key(VK_HOME);
    let mut each = vec![];
    for _ in 0..3 {
        h.key(VK_TAB);
        each.push(h.on().unwrap().0);
    }
    assert_eq!(each, [Slot::Bar(Island::Memory), Slot::Bar(Island::Status), Slot::Bar(Island::Apps)]);

    // The menu key opens the menu of what it is on, and Escape leads back to it, and then off the bar.
    h.key(VK_APPS);
    assert_eq!(h.menu(), Some(Menu::Tools));
    h.key(VK_DOWN);
    assert_eq!(h.on().unwrap().2, "Applications installées");
    win::push(Ev::Char('g'));
    h.a.run_for(60);
    assert_eq!(h.on().unwrap().2, "Gestionnaire de périphériques");
    win::push(Ev::Char('G'));
    h.a.run_for(60);
    assert_eq!(h.on().unwrap().2, "Gestion des disques");
    h.key(VK_ESCAPE);
    assert!(h.menu().is_none() && h.a.walking);
    assert_eq!(h.on().map(|o| o.2), Some("Démarrer".into()));
    h.key(VK_ESCAPE);
    assert!(!h.a.walking && h.a.focus.is_none());
    h.key(VK_RIGHT);
    assert!(h.a.focus.is_none(), "off the bar the keys are nobody's");

    // Up shows the windows of an app, and Enter opens what it is on.
    h.a.key(Key::Bar(false));
    while h.app() != Some(ours.clone()) {
        h.key(VK_RIGHT);
    }
    h.key(VK_UP);
    assert_eq!(h.a.panel(), Some(&What::Windows(ours.clone())));
    assert!(!h.a.walking && !h.a.soft);
    h.key(VK_ESCAPE);
    assert!(h.a.panel().is_none());
    h.a.key(Key::Bar(false));
    h.key(VK_TAB);
    h.key(VK_RETURN);
    assert_eq!(h.a.panel(), Some(&What::Widget(Island::Memory)));
    h.key(VK_ESCAPE);
    // The mouse takes over.
    h.a.key(Key::Bar(false));
    h.a.run_for(40);
    let at = h.place(Slot::Bar(Island::Memory), |_| true);
    h.click(Button::Left, at);
    assert!(!h.a.walking && h.a.panel() == Some(&What::Widget(Island::Memory)));
    h.a.close(true);
    // Somebody else has the keyboard.
    h.a.key(Key::Bar(false));
    h.a.run_for(40);
    win::push(Ev::Active(h.a.screens[0].input, false));
    h.a.run_for(60);
    assert!(!h.a.walking && h.a.focus.is_none());
}

#[test]
#[ignore = "needs a desktop"]
fn numbers_with_other_keys_and_the_tools() {
    let Some(mut h) = begin(1) else { return };
    let mine = open(3);
    h.a.windows();
    h.a.run_for(200);
    let ours = h.a.st.owner[&mine[0]].clone();
    let n = h.a.st.tasks_on(1).iter().position(|t| t.id == ours).unwrap();
    h.a.key(Key::App(n, With::Alt));
    h.a.run_for(200);
    assert_eq!(h.menu(), Some(Menu::App(ours.clone())));
    h.key(VK_ESCAPE);
    assert!(h.menu().is_none());
    h.a.key(Key::App(n, With::Ctrl));
    h.a.run_for(200);
    // A number nobody has does nothing.
    for with in [With::None, With::Shift, With::Ctrl, With::Alt, With::Admin] {
        h.a.key(Key::App(9, with));
    }
    h.a.run_for(60);
    assert!(h.menu().is_none() && h.a.panel().is_none());

    for _ in 0..2 {
        h.a.key(Key::Tools);
        h.a.run_for(120);
        assert_eq!(h.menu(), Some(Menu::Tools));
        h.a.key(Key::Tools);
        h.a.run_for(120);
        assert!(h.menu().is_none());
    }
    // From an open panel as well, and by the right button on Start.
    h.a.key(Key::Win);
    h.a.run_for(300);
    h.a.key(Key::Tools);
    h.a.run_for(200);
    assert!(h.a.panel().is_none() && h.menu() == Some(Menu::Tools));
    h.key(VK_ESCAPE);
    let at = h.place(Slot::Bar(Island::Apps), |s| s.label == "Démarrer");
    h.click(Button::Right, at);
    assert_eq!(h.menu(), Some(Menu::Tools));
    println!("{:?}", h.labels(Slot::Menu));
}

#[test]
#[ignore = "needs a desktop"]
fn the_windows_stay_without_alt() {
    let Some(mut h) = begin(1) else { return };
    let mine = open(4);
    h.a.windows();
    h.a.run_for(200);
    h.a.key(Key::Stay(false));
    h.a.run_for(300);
    let chosen = |h: &Hand| h.a.st.switch[h.a.st.selected];
    assert!(h.a.staying && h.a.panel() == Some(&What::Switch) && h.a.st.switch.len() == 4);
    let was = chosen(&h);
    h.a.run_for(500);
    assert!(h.a.panel() == Some(&What::Switch) && chosen(&h) == was, "it waits");
    h.key(VK_TAB);
    let next = chosen(&h);
    assert_ne!(next, was);
    h.a.key(Key::Stay(true));
    assert_eq!(chosen(&h), was);
    h.key(VK_ESCAPE);
    assert!(h.a.panel().is_none() && !h.a.staying && h.a.st.switch.is_empty());
    h.a.key(Key::Stay(false));
    h.a.run_for(200);
    h.key(VK_RIGHT);
    let to = chosen(&h);
    h.key(VK_RETURN);
    h.a.run_for(200);
    assert!(h.a.panel().is_none() && !h.a.staying);
    assert!(mine.contains(&to) && wins::exists(to));
    // Alt+Tab while they stay: from now on Alt decides, as ever.
    h.a.key(Key::Stay(false));
    h.a.run_for(100);
    h.a.key(Key::Switch { back: false, new: true });
    assert!(!h.a.staying);
    h.a.key(Key::SwitchDone);
    h.a.run_for(100);
    assert!(h.a.panel().is_none());
    // Somewhere else is clicked.
    h.a.key(Key::Stay(false));
    h.a.run_for(100);
    win::push(Ev::Active(h.a.screens[0].input, false));
    h.a.run_for(100);
    assert!(h.a.panel().is_none() && !h.a.staying);
}

/// Another text size in Windows, while a panel is open: all of it is larger, and works as before.
#[test]
#[ignore = "needs a desktop"]
fn the_text_size_of_windows() {
    let Some(mut h) = begin(2) else { return };
    let bar = |h: &Hand| h.a.screens.iter().find(|s| s.m.id == 1).map(|s| (s.scale, s.island(Island::Apps).unwrap().h * s.scale)).unwrap();
    let was = bar(&h);
    let at = h.place(Slot::Bar(Island::Memory), |_| true);
    h.click(Button::Left, at);
    for (text, scale) in [(1.2, 1.2), (2.25, 1.3), (1.0, 1.0)] {
        let size = h.a.st.size();
        h.a.st.look.text = text;
        h.a.grow(size);
        h.a.run_for(400);
        let now = bar(&h);
        assert_eq!(now.0, scale);
        assert!((now.1 - was.1 * scale).abs() <= 1.5, "{was:?} {now:?}");
        assert_eq!(h.a.panel(), Some(&What::Widget(Island::Memory)));
    }
    let at = h.place(Slot::Bar(Island::Memory), |_| true);
    h.click(Button::Left, at);
    assert!(h.a.panel().is_none());
}

/// The menu on the picture of a window, with the mouse: the pictures stay as long as it is open, and what it says is done.
#[test]
#[ignore = "needs a desktop"]
fn the_menu_of_a_window() {
    let Some(mut h) = begin(1) else { return };
    let mine = open(2);
    h.a.windows();
    h.a.run_for(200);
    let ours = h.a.st.owner[&mine[0]].clone();
    let look = smooth_platform::frames::look;
    // A pointer that rests on the app, and then goes to a picture.
    let app = h.place(Slot::Bar(Island::Apps), |s| matches!(&s.act, Act::App(id) if *id == ours));
    let show = |h: &mut Hand| {
        win::push(Ev::Move(app.0, app.1, app.2));
        h.a.run_for(700);
        assert_eq!(h.a.panel(), Some(&What::Windows(ours.clone())));
        assert!(h.a.soft);
        let at = h.place(Slot::Pop, |s| matches!(s.act, Act::Window(w) if w == mine[1]));
        h.click(Button::Right, at);
        assert_eq!(h.menu(), Some(Menu::Window(mine[1])));
    };
    let choose = |h: &mut Hand, label: &str| {
        let at = h.place(Slot::Menu, |s| s.label == label);
        h.click(Button::Left, at);
        h.a.run_for(300);
        assert!(h.menu().is_none() && h.a.panel().is_none(), "{label}");
    };
    show(&mut h);
    h.a.run_for(800);
    assert!(h.a.panel().is_some() && h.menu().is_some(), "the picture goes away under its menu");
    assert_eq!(h.labels(Slot::Menu), ["Réduire", "Agrandir", "Fermer"]);
    choose(&mut h, "Réduire");
    assert!(look(mine[1]).minimized && !look(mine[0]).minimized);
    h.a.windows();
    h.a.run_for(100);
    show(&mut h);
    assert_eq!(h.labels(Slot::Menu), ["Restaurer", "Agrandir", "Fermer"]);
    choose(&mut h, "Restaurer");
    assert!(!look(mine[1]).minimized);
    show(&mut h);
    choose(&mut h, "Agrandir");
    assert!(look(mine[1]).maximized);
    // Escape closes the menu. The pointer is on nothing any more, so the pictures follow.
    show(&mut h);
    assert_eq!(h.labels(Slot::Menu), ["Restaurer", "Réduire", "Fermer"]);
    win::push(Ev::Move(app.0, app.1 - 900, app.2 - 700));
    h.a.run_for(400);
    assert!(h.a.panel().is_some());
    h.key(VK_ESCAPE);
    h.a.run_for(400);
    assert!(h.menu().is_none() && h.a.panel().is_none());
    // The same from the menu of the app, for both at once.
    h.click(Button::Right, app);
    assert_eq!(h.menu(), Some(Menu::App(ours.clone())));
    choose(&mut h, "Réduire toutes les fenêtres");
    assert!(mine.iter().all(|w| look(*w).minimized));
    h.a.windows();
    h.a.run_for(100);
    h.click(Button::Right, app);
    choose(&mut h, "Restaurer toutes les fenêtres");
    assert!(mine.iter().all(|w| !look(*w).minimized));
    show(&mut h);
    choose(&mut h, "Fermer");
    assert!(!wins::exists(mine[1]) && wins::exists(mine[0]));
}

/// The button for some music, with a player that has only this window and plays nothing.
#[test]
#[ignore = "needs a desktop"]
fn the_music_button_brings_the_player_that_was_used_last() {
    if !crate::bench::alone(module_path!(), "the_music_button_brings_the_player_that_was_used_last") {
        return;
    }
    let Some(mut h) = begin(1) else { return };
    let mine = open(1);
    h.a.windows();
    let id = h.a.st.owner[&mine[0]].clone();
    h.a.st.apps.push(smooth_platform::apps::App { id: id.clone(), name: "Stand-in".into(), ..Default::default() });
    (h.a.st.track, h.a.st.heard_out) = (None, true);
    h.a.set(|c| {
        c.music.source = id.clone();
        c.music.idle = smooth_core::config::Idle::Button;
        c.bar.order = vec![Island::Apps, Island::Music, Island::Status];
    });
    h.a.run_for(400);
    assert_eq!(h.a.st.source().as_deref(), Some(id.as_str()));
    unsafe {
        let _ = ShowWindow(smooth_platform::util::hwnd(mine[0]), SW_SHOWMINNOACTIVE);
    }
    h.a.windows();
    h.a.run_for(200);
    assert!(wins::minimized(mine[0]));
    let at = h.place(Slot::Bar(Island::Music), |s| matches!(s.act, Act::PutOn));
    h.click(Button::Left, at);
    h.a.run_for(300);
    assert!(!wins::minimized(mine[0]), "it does not come");
    assert!(h.a.st.track.is_none(), "nothing plays by itself");
}
