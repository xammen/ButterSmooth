// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pins of Start and their folders in the whole program, on a desktop nobody sees, one test at a time:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell pins_live::<test> -- --ignored --nocapture`.
//! `the_whole_way` writes its film to the folder in `SMOOTH_FILM`.
use crate::app::{file, App, Run, Tick};
use crate::overlay::Slot;
use crate::pins::Pin;
use crate::reel::{Camera, Frame};
use crate::state::*;
use crate::views::{pins as view, topic};
use crate::win::{self, Button, Ev};
use smooth_compose::tally;
use smooth_core::config::{Config, Glass, Island, Start, Theme};
use smooth_core::folders::{Folders, Key, Place};
use smooth_platform::util::Monitor;
use std::time::Instant;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_core::{w, PCWSTR};
use windows_numerics::{Vector2, Vector3};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

/// The window, and where in it.
type Move = (isize, i32, i32);
struct Hand {
    a: App,
    at: (i32, i32),
    /// What happens is filmed.
    film: Option<(Camera, Vec<Frame>)>,
    _queue: windows::System::DispatcherQueueController,
}
/// Start open, with the first pins of made-up apps.
fn start(look: Start, screens: usize, dark: bool) -> Option<Hand> {
    std::env::var_os("SMOOTH_HOME")?;
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothPins"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let one = |i: usize| Monitor { id: 1 + i as isize, name: String::new(), x: -30000 + 3000 * i as i32, y: -20000, w: 1920, h: 1440, scale: 1.5, primary: i == 0 };
    crate::bench::SCREENS.set((0..screens).map(one).collect());
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass, c.look.start) = (false, false, Glass::Solid, look);
    c.look.theme = if dark { Theme::Dark } else { Theme::Light };
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    // The list of what is really on this PC comes first, and once.
    let (mut n, mut since) = (0, Instant::now());
    while since.elapsed().as_secs() < 3 {
        a.run_for(100);
        if a.st.apps.len() != n {
            (n, since) = (a.st.apps.len(), Instant::now());
        }
    }
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    let mut made = crate::render::demo(dark, None, None);
    crate::render::pick(&mut made, "day").unwrap();
    (a.st.apps, a.st.pins.folders) = (made.apps.clone(), Folders { offered: true, ..Default::default() });
    let pins: Vec<String> = a.st.apps.iter().take(12).map(|x| x.id.clone()).collect();
    assert_eq!(pins.len(), 12);
    a.st.cfg.bar.start_pins = Some(pins);
    a.st.cfg.bar.icons.extend(made.cfg.bar.icons);
    a.st.pins.offer = false;
    a.open(What::Start, None, None);
    a.run_for(1200);
    // Nothing of whoever runs this is on the page. With Start its apps are read again.
    a.st.apps = made.apps;
    (a.st.user, a.st.recent, a.st.todos, a.st.spaces) = ("Ada".into(), made.recent, made.todos, made.spaces);
    a.dirty |= topic::ALL;
    a.run_for(800);
    Some(Hand { a, at: (-29000, -19990), film: None, _queue: queue })
}
impl Hand {
    fn wait(&mut self, ms: u64) {
        let a = &mut self.a;
        match &mut self.film {
            Some((camera, film)) => camera.roll(ms, film, || a.run_for(1)).unwrap(),
            None => a.run_for(ms),
        }
        if self.film.is_some() {
            self.a.turn();
            self.a.settle();
        }
    }
    fn slot(&self) -> (usize, Slot) {
        self.a.front().expect("nothing is open")
    }
    fn input(&self) -> isize {
        self.a.screens[self.slot().0].input
    }
    fn pins(&self) -> Vec<String> {
        self.a.st.cfg.bar.start_pins.clone().unwrap()
    }
    /// The middle of the icon of a pin, in pixels of the desktop.
    fn of(&self, k: &Key) -> (i32, i32) {
        self.point(k, (0.0, 0.0))
    }
    fn point(&self, k: &Key, off: (f32, f32)) -> (i32, i32) {
        let (n, slot) = self.slot();
        let (s, set) = (&self.a.screens[n], view::set(&self.a.st));
        let f = s.surface(slot).unwrap();
        let (area, scroll) = f.page.list().unwrap_or_else(|| panic!("no list in {:?} at {slot:?}, panel {:?}, typed {:?}", f.what, self.a.panel(), self.a.st.draft(Field::Search)));
        let l = view::lay(&self.a.st, set, view::from(&self.a.st), area.w);
        let m = view::middle(set, l.cell(k).unwrap_or_else(|| panic!("{k:?} is not there")).r);
        let (x, y) = (f.rect.x + area.x + m.0 + off.0, f.rect.y + area.y - scroll + m.1 + off.1);
        (s.m.x + (x * s.scale) as i32, s.m.y + (y * s.scale) as i32)
    }
    fn go(&mut self, to: (i32, i32), ms: u64) {
        let (w, from, steps) = (self.input(), self.at, (ms / 16).max(4));
        for i in 1..=steps {
            // As a hand does: slowly off, and slowly there.
            let t = i as f64 / steps as f64;
            let t = t * t * (3.0 - 2.0 * t);
            let p = |a: i32, b: i32| a + ((b - a) as f64 * t) as i32;
            win::push(Ev::Move(w, p(from.0, to.0), p(from.1, to.1)));
            self.wait(12);
        }
        self.at = to;
    }
    fn press(&mut self) {
        win::push(Ev::Press(self.input(), Button::Left, self.at.0, self.at.1));
        self.wait(40);
    }
    fn release(&mut self) {
        win::push(Ev::Release(self.input(), Button::Left, self.at.0, self.at.1));
        self.wait(40);
    }
    fn take(&mut self, k: &Key) {
        let at = self.of(k);
        self.go(at, 200);
        self.press();
        self.go((at.0 + 14, at.1 + 6), 60);
        assert_eq!(
            self.a.st.pins.held.as_ref().map(|h| h.key.clone()),
            Some(k.clone()),
            "it is in the hand; panel {:?}, menu {}, typed {:?}, pressed {}",
            self.a.panel(),
            self.a.shown.menu.is_some(),
            self.a.st.draft(Field::Search),
            !matches!(self.a.grab, crate::input::Grab::None)
        );
    }
    fn click(&mut self, k: &Key) {
        let at = self.of(k);
        self.go(at, 150);
        self.press();
        self.release();
        self.wait(500);
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        win::push(Ev::Key(k.0));
        self.wait(60);
    }
    /// With Ctrl, Shift and Alt, which nobody holds here.
    fn chord(&mut self, k: VIRTUAL_KEY, (ctrl, shift, alt): (bool, bool, bool)) {
        assert!(self.a.pins_key(k, ctrl, shift, alt), "{k:?} does nothing");
        self.wait(450);
    }
    fn write(&mut self, s: &str, each: u64) {
        for c in s.chars() {
            // The key comes first. One that means nothing does for signs that have none of their own.
            win::push(Ev::Key(if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() as u16 } else { 0xe8 }));
            win::push(Ev::Char(c));
            self.wait(each);
        }
    }
    fn folder(&self, id: u32) -> Option<(String, Vec<String>)> {
        self.a.st.board().folder(id).map(|f| (f.name.clone(), f.apps.clone()))
    }
    /// The pin the keyboard is on.
    fn focus(&self) -> Option<Act> {
        let (w, slot, p) = self.a.focus?;
        self.a.screens[self.a.screens.of_window(w)?].surface(slot)?.page.spot(p).map(|s| s.act.clone())
    }
}
fn app(id: &str) -> Key {
    Key::App(id.into())
}

fn by_hand(look: Start, screens: usize, reduced: bool) {
    let Some(mut h) = start(look, screens, true) else { return };
    h.a.motion.reduced = reduced;
    let all = h.pins();
    let p: Vec<Key> = all.iter().map(|x| app(x)).collect();

    // Another order: behind the fourth one.
    h.take(&p[0]);
    let to = h.point(&p[3], (40.0, 0.0));
    h.go(to, 250);
    h.wait(400);
    assert_eq!(h.a.st.pins.held.as_ref().unwrap().gap, Some(Place::Top(3)), "the others have made room");
    h.release();
    h.wait(600);
    let mut want = all.clone();
    let first = want.remove(0);
    want.insert(3, first);
    assert_eq!(h.pins(), want);
    assert!(h.a.st.pins.held.is_none() && h.a.st.pins.lands.is_none() && h.a.panel() == Some(&What::Start), "and nothing was started");

    // Esc puts it back, and so does letting go outside.
    h.take(&p[5]);
    let to = h.of(&p[1]);
    h.go(to, 200);
    h.key(VK_ESCAPE);
    h.release();
    h.wait(500);
    assert_eq!((h.pins(), h.a.panel()), (want.clone(), Some(&What::Start)));

    // A folder is made by letting go at once, without waiting for anything.
    h.take(&p[5]);
    let to = h.of(&p[1]);
    h.go(to, 200);
    assert_eq!(h.a.st.pins.held.as_ref().unwrap().onto, Some(p[1].clone()));
    h.release();
    h.wait(900);
    let (name, apps) = h.folder(1).expect("a folder");
    assert_eq!(apps, [all[1].clone(), all[5].clone()]);
    assert!(!name.is_empty() && h.a.st.pins.open == Some(1) && h.a.st.field == Some(Field::Folder), "it is open, and its name can be written");
    h.write("Travail", 20);
    h.key(VK_RETURN);
    h.wait(400);
    assert_eq!(h.folder(1).unwrap().0, "Travail");
    assert_eq!((h.a.st.pins.open, h.a.panel()), (Some(1), Some(&What::Start)));

    // It opens under what hangs over it, which can be put between those that are in it.
    h.click(&Key::Folder(1));
    assert_eq!(h.a.st.pins.open, None);
    h.take(&p[7]);
    let to = h.of(&Key::Folder(1));
    h.go(to, 250);
    h.wait(1300);
    assert_eq!(h.a.st.pins.open, Some(1), "it opens under the hand");
    let to = h.point(&p[1], (40.0, 0.0));
    h.go(to, 250);
    h.wait(400);
    h.release();
    h.wait(600);
    assert_eq!(h.folder(1).unwrap().1, [all[1].clone(), all[7].clone(), all[5].clone()]);
    // The search finds what is in it.
    let name = h.a.st.app_name(&all[7]);
    h.a.st.pins.open = None;
    h.a.dirty |= topic::VIEW;
    h.wait(300);
    h.write(&name, 5);
    h.wait(500);
    assert!(h.a.st.pins.held.is_none());
    assert!(h.a.st.results.iter().any(|x| matches!(&x.act, Act::Launch(id) if *id == all[7])), "the search finds {name}");
    h.a.st.drafts.remove(&Field::Search);
    h.a.refresh_search();
    h.a.dirty |= topic::ALL;
    h.wait(500);

    // Out again by hand, and with one left it is a folder no more. Then all of it is taken back, a step at a time from here.
    h.click(&Key::Folder(1));
    for q in [7, 5] {
        h.take(&p[q]);
        let to = h.point(&p[2], (-42.0, 0.0));
        h.go(to, 300);
        h.wait(400);
        h.release();
        h.wait(700);
    }
    assert_eq!((h.folder(1), h.a.st.pins.open), (None, None));
    assert_eq!(h.pins().len(), 12);
    h.chord(VK_Z, (true, false, false));
    assert_eq!(h.folder(1).unwrap(), ("Travail".into(), vec![all[1].clone(), all[5].clone()]));

    // Uninstalled: the folder goes with it, and nothing else.
    h.a.gone_from_folders(&all[5]);
    let left: Vec<String> = h.pins().into_iter().filter(|x| *x != all[5]).collect();
    h.a.set(|c| c.bar.start_pins = Some(left));
    h.wait(400);
    assert_eq!((h.folder(1), h.pins().len()), (None, 11));

    // The keys. The pointer has gone away.
    win::push(Ev::Leave(h.input()));
    h.wait(100);
    let q: Vec<Key> = h.pins().iter().map(|x| app(x)).collect();
    let on = |h: &Hand, k: &Key| match (h.focus(), k) {
        (Some(Act::Launch(a)), Key::App(b)) => a == *b,
        (Some(Act::Pins(Pin::Open(a))), Key::Folder(b)) => a == *b,
        _ => false,
    };
    for _ in 0..40 {
        h.key(VK_TAB);
        if on(&h, &q[0]) {
            break;
        }
    }
    assert!(on(&h, &q[0]), "the Tab key comes to the first pin");
    h.chord(VK_RIGHT, (false, true, true));
    assert_eq!((h.pins()[1].clone(), on(&h, &q[0])), (all_id(&q[0]), true), "it moves, and the keyboard stays on it");
    h.chord(VK_RIGHT, (true, true, false));
    let id = h.a.st.board().home(&all_id(&q[0])).expect("a folder");
    assert_eq!((h.a.st.pins.open, h.a.st.field), (Some(id), Some(Field::Folder)));
    h.key(VK_RETURN);
    h.wait(400);
    assert!(on(&h, &Key::Folder(id)), "Enter leads back to the folder");
    h.key(VK_ESCAPE);
    h.wait(400);
    assert!(h.a.st.pins.open.is_none() && h.a.panel() == Some(&What::Start) && on(&h, &Key::Folder(id)), "Esc closes the folder first");
    h.key(VK_RETURN);
    h.wait(500);
    assert_eq!(h.a.st.pins.open, Some(id));
    let inside = h.folder(id).unwrap().1;
    assert!(on(&h, &app(&inside[0])), "and in it goes");
    // Out over the edge of the folder.
    h.chord(VK_UP, (false, true, true));
    assert_eq!((h.folder(id), h.pins().len()), (None, 11));
    h.key(VK_ESCAPE);
    h.wait(400);
    assert!(h.a.panel() != Some(&What::Start) || h.a.focus.is_none());

    // What is written to the disk is what was there.
    h.a.save();
    let kept: Folders = serde_json::from_str(&std::fs::read_to_string(file("folders.json")).unwrap()).unwrap();
    assert!(kept.all.is_empty() && kept.offered);
}
fn all_id(k: &Key) -> String {
    if let Key::App(id) = k {
        id.clone()
    } else {
        panic!()
    }
}
#[test]
#[ignore = "the whole program, on a desktop of its own"]
fn by_hand_in_the_band() {
    by_hand(Start::Band, 1, false);
}
#[test]
#[ignore = "the whole program, on a desktop of its own"]
fn by_hand_in_the_plain_one() {
    by_hand(Start::Plain, 2, false);
}
#[test]
#[ignore = "the whole program, on a desktop of its own"]
fn by_hand_without_animations() {
    by_hand(Start::Band, 2, true);
}

/// The one film: a folder is made, named, closed, opened, and one is taken out of it.
#[test]
#[ignore = "needs a desktop; writes a film"]
fn the_whole_way() {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dark = std::env::var_os("SMOOTH_FILM_LIGHT").is_none();
    let Some(mut h) = start(Start::Band, 1, dark) else { return };
    let (n, slot) = h.slot();
    let (gfx, r) = (h.a.gfx.clone(), h.a.screens[n].surface(slot).unwrap().rect);
    let size = (((r.w + 40.0) * 1.5) as usize, ((r.h + 40.0) * 1.5) as usize);
    let root = h.a.screens[n].off().unwrap();
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
    stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    root.SetOffset(Vector3 { X: -((r.x - 20.0) * 1.5).round(), Y: -((r.y - 20.0) * 1.5).round(), Z: 0.0 }).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    h.film = Some((Camera::new(stage).unwrap(), vec![]));
    let p: Vec<Key> = h.pins().iter().map(|x| app(x)).collect();
    h.at = h.point(&p[8], (0.0, 60.0));
    h.wait(500);
    h.take(&p[8]);
    let to = h.of(&p[2]);
    h.go(to, 600);
    h.wait(450);
    h.release();
    h.wait(900);
    h.write("Travail", 90);
    h.wait(300);
    h.key(VK_RETURN);
    h.wait(700);
    h.take(&p[5]);
    let to = h.point(&p[8], (40.0, 0.0));
    h.go(to, 600);
    h.wait(400);
    h.release();
    h.wait(700);
    h.click(&Key::Folder(1));
    h.wait(300);
    h.click(&Key::Folder(1));
    h.take(&p[2]);
    let to = h.point(&p[1], (-42.0, 0.0));
    h.go(to, 600);
    h.wait(450);
    h.release();
    h.wait(900);
    let film = h.film.take().unwrap().1;
    let mut gaps: Vec<f32> = film.windows(2).map(|f| f[1].ms - f[0].ms).filter(|g| *g < 60.0).collect();
    gaps.sort_by(f32::total_cmp);
    println!("{} pictures of {size:?}; between two of them: median {:.1} ms, 99 of 100 under {:.1} ms", film.len(), gaps[gaps.len() / 2], gaps[gaps.len() * 99 / 100]);
    let mut all = [size.0 as u32, size.1 as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    let t0 = film.get(1).map_or(0.0, |f| f.ms);
    for f in &film {
        all.extend((f.ms - t0).to_le_bytes());
        all.extend(&f.px);
    }
    let path = std::path::Path::new(&dir).join(if dark { "way" } else { "way-light" });
    std::fs::write(path.with_extension("raw"), all).unwrap();
    std::fs::write(path.with_extension("json"), format!("{{\"light\":{},\"ground\":{},\"taskbar\":[[0,0]],\"room\":[[0,0]]}}", !dark, if dark { "[9,9,11]" } else { "[226,230,235]" })).unwrap();
}

/// What it costs with forty pins, and that nothing is painted while nothing happens.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_it_costs() {
    let Some(mut h) = start(Start::Band, 1, true) else { return };
    let some = h.a.st.apps.clone();
    let mut pins = h.pins();
    for i in 0..40 - pins.len() {
        let like = some[i % some.len()].clone();
        pins.push(format!("many{i}"));
        h.a.st.apps.push(smooth_platform::apps::App { id: format!("many{i}"), ..like });
    }
    h.a.set(|c| c.bar.start_pins = Some(pins.clone()));
    h.wait(1500);
    let mut took: Vec<(&str, Vec<f64>)> = vec![];
    let mut did = |h: &mut Hand, what: &'static str, f: &mut dyn FnMut(&mut Hand, &mut Option<Move>)| {
        let mut at = None;
        f(h, &mut at);
        let t = Instant::now();
        // Events of the mouse wait for the next picture. Here it is about what they cost.
        if let Some((w, x, y)) = at.take() {
            h.a.moved(w, x, y);
        }
        h.a.turn();
        h.a.settle();
        let ms = t.elapsed().as_secs_f64() * 1e3;
        match took.iter_mut().find(|x| x.0 == what) {
            Some(x) => x.1.push(ms),
            None => took.push((what, vec![ms])),
        }
    };
    for round in 0..6 {
        let k = app(&pins[20 + round]);
        h.take(&k);
        let (a, b) = (h.point(&app(&pins[1]), (40.0, 0.0)), h.of(&app(&pins[8])));
        for i in 0..40 {
            let to = (b.0 + (a.0 - b.0) * i / 40, b.1 + (a.1 - b.1) * i / 40);
            did(&mut h, "a step of the hand", &mut |h, at| *at = Some((h.input(), to.0, to.1)));
            h.at = to;
            assert_eq!(h.a.last, to, "the step was taken");
        }
        h.a.st.pins.held.as_mut().unwrap().next_to(Place::Top(1));
        did(&mut h, "the others make room", &mut |h, _| h.a.pin_stays());
        h.wait(400);
        did(&mut h, "it is let go", &mut |h, _| win::push(Ev::Release(h.input(), Button::Left, h.at.0, h.at.1)));
        h.wait(600);
        let mut b = h.a.st.board();
        let id = b.drop(&k, &smooth_core::folders::Drop::Onto(app(&pins[0]))).unwrap_or(1);
        h.a.put_board(b);
        h.wait(400);
        did(&mut h, "a folder opens", &mut |h, _| h.a.pin(Pin::Open(id)));
        h.wait(500);
        did(&mut h, "and closes", &mut |h, _| h.a.pin(Pin::Open(id)));
        h.wait(500);
        h.a.pin(Pin::Dissolve(id));
        h.wait(400);
    }
    for (what, mut ms) in took {
        ms.sort_by(f64::total_cmp);
        println!("{what}: median {:.3} ms, worst {:.2} ms of {}", ms[ms.len() / 2], ms[ms.len() - 1], ms.len());
    }
    let quiet = |h: &mut Hand, what: &str| {
        h.wait(1500);
        let was = tally::sums();
        h.wait(2000);
        let n = tally::sums()[0] - was[0];
        println!("{what}, left alone for 2 s: {n} pieces painted");
        assert_eq!(n, 0);
    };
    quiet(&mut h, "open");
    let k = app(&pins[3]);
    h.take(&k);
    quiet(&mut h, "with one in the hand");
}
