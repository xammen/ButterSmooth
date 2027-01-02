// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The toolbox in the whole program, on a desktop nobody sees, with the mouse and the keys.
//! `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 cargo test -p smooth-shell toolbox_live -- --ignored --nocapture`, one test at a time.
use crate::app::{file, App, Run, Tick};
use crate::guise::Guise;
use crate::overlay::Slot;
use crate::shoot::{Aim, Shooting};
use crate::state::Act;
use crate::toolbox::Tool;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Glass, Island};
use smooth_platform::util::Monitor;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_core::{w, PCWSTR};

mod afloat;
mod editor;
mod opening;
mod popup;
mod safe;

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

/// Three screens of different size, all of them where numbers are negative.
pub fn three() -> Vec<Monitor> {
    let screen = |id, x, y, w, h, scale| Monitor { id, name: String::new(), x, y, w, h, scale, primary: id == 1 };
    vec![screen(1, -30000, -20000, 2560, 1440, 1.25), screen(2, -27440, -20000, 1920, 1080, 1.0), screen(3, -31440, -20600, 1440, 2560, 1.5)]
}
/// The whole program with these screens, on a desktop of its own.
pub fn begin(screens: Vec<Monitor>, set: impl FnOnce(&mut Config)) -> (App, impl Sized) {
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothTools"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    crate::bench::SCREENS.set(screens);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.bar.order = vec![Island::Apps, Island::Toolbox, Island::Status];
    set(&mut c);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.run_for(1000);
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    (a, queue)
}
pub fn key(a: &mut App, k: VIRTUAL_KEY) {
    win::push(Ev::Key(k.0));
    a.run_for(60);
}
/// Whether two actions of the toolbox are the same.
fn same(a: &Act, b: &Act) -> bool {
    match (a, b) {
        (Act::Toolbox, Act::Toolbox) => true,
        (Act::Use(a), Act::Use(b)) => a == b,
        (Act::Shoot(a), Act::Shoot(b)) => a == b,
        (Act::Speak(a), Act::Speak(b)) => a == b,
        _ => false,
    }
}
/// Where the button for this is, on the screen with that number: its window, and a point of the desktop.
pub fn button(a: &App, n: usize, act: &Act) -> Option<(isize, i32, i32)> {
    let s = &a.screens[n];
    let r = [Slot::Guise, Slot::Bar(Island::Toolbox)].into_iter().find_map(|slot| {
        let f = s.surface(slot)?;
        f.page.order().into_iter().filter_map(|p| s.spot(slot, p)).find(|(x, _)| same(&x.act, act)).map(|(_, r)| r)
    })?;
    Some((s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32))
}
pub fn click(a: &mut App, (h, x, y): (isize, i32, i32)) {
    win::push(Ev::Move(h, x, y));
    a.run_for(20);
    win::push(Ev::Press(h, Button::Left, x, y));
    a.run_for(20);
    win::push(Ev::Release(h, Button::Left, x, y));
    a.run_for(60);
}
pub fn press(a: &mut App, n: usize, act: Act) {
    // The bar may still be on its way there, on a computer with much else to do.
    until(a, &format!("there is a button for that ({:?}, {:?}, {:?})", a.st.guise, a.st.toolbox.open, a.work.view()), |a| button(a, n, &act).is_some());
    let at = button(a, n, &act).unwrap();
    click(a, at);
}

#[test]
#[ignore = "needs a desktop"]
fn the_box_opens_and_closes() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |_| {});
    for n in 0..a.screens.len() {
        let id = a.screens[n].m.id;
        press(&mut a, n, Act::Toolbox);
        assert_eq!(a.st.toolbox.open, Some(id));
        a.run_for(500);
        // The same button, Escape, and a click beside it.
        press(&mut a, n, Act::Toolbox);
        assert_eq!(a.st.toolbox.open, None);
        press(&mut a, n, Act::Toolbox);
        key(&mut a, VK_ESCAPE);
        assert_eq!(a.st.toolbox.open, None);
        press(&mut a, n, Act::Toolbox);
        let s = &a.screens[n];
        let r = s.island(Island::Status).unwrap();
        let at = (s.input, s.m.x + ((r.x + 3.0) * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32);
        click(&mut a, at);
        assert_eq!(a.st.toolbox.open, None);
        a.close(false);
        a.run_for(400);
        // One of the tools: the bar is that, and itself again.
        press(&mut a, n, Act::Toolbox);
        a.run_for(300);
        press(&mut a, n, Act::Use(Tool::Read));
        assert_eq!((a.st.guise, a.st.toolbox.open), (Some((id, Guise::Pick)), None));
        assert_eq!(a.st.shoot.aim, Aim::Text);
        a.run_for(500);
        press(&mut a, n, Act::Shoot(Shooting::Aim(Aim::Color)));
        assert_eq!(a.st.shoot.aim, Aim::Color);
        assert!(crate::uia::encode(Slot::Guise, crate::surface::Place::Chrome(3)) > 0);
        press(&mut a, n, Act::Shoot(Shooting::Cancel));
        assert_eq!(a.st.guise, None);
        a.run_for(500);
        assert!(a.screens[n].surface(Slot::Guise).is_none());
        // With the keys only.
        press(&mut a, n, Act::Toolbox);
        a.run_for(100);
        press(&mut a, n, Act::Use(Tool::Shot));
        a.run_for(100);
        key(&mut a, VK_RIGHT);
        key(&mut a, VK_RIGHT);
        key(&mut a, VK_RETURN);
        assert_eq!(a.st.shoot.aim, Aim::Screen);
        key(&mut a, VK_ESCAPE);
        assert_eq!(a.st.guise, None);
        a.run_for(300);
    }
    assert!(a.waiting(Tick::Minute) || a.timers.len() <= 2, "nothing goes on afterwards");
}

use crate::shoot::{Part, Pen, Said};
use smooth_platform::clipboard::{Kept, KEPT};
use std::time::{Duration, Instant};

fn here() -> crate::acts::At {
    crate::acts::At { monitor: 1, slot: Slot::Pop, from: smooth_core::rect(0.0, 0.0, 0.0, 0.0), x: 0.0, y: 0.0 }
}
fn copied() -> Vec<Kept> {
    KEPT.lock().unwrap().clone()
}
/// Let it run until this is so.
fn until(a: &mut App, what: &str, mut f: impl FnMut(&mut App) -> bool) -> Duration {
    let begun = Instant::now();
    while !f(a) {
        assert!(begun.elapsed() < Duration::from_secs(6), "{what} never happens");
        a.run_for(5);
    }
    begun.elapsed()
}
/// The sheet of a screen, where the hand goes from and to on it, in pixels of that screen.
fn drag(a: &mut App, n: usize, from: (i32, i32), to: (i32, i32)) {
    let m = a.screens[n].m.clone();
    let win = a.work.windows().into_iter().find(|w| w.0 == m.id).expect("nothing lies over that screen").1;
    let at = |p: (i32, i32)| (m.x + p.0, m.y + p.1);
    let ((fx, fy), (tx, ty)) = (at(from), at(to));
    win::push(Ev::Move(win, fx, fy));
    a.run_for(10);
    win::push(Ev::Press(win, Button::Left, fx, fy));
    for i in 1..=4 {
        win::push(Ev::Move(win, fx + (tx - fx) * i / 4, fy + (ty - fy) * i / 4));
        a.run_for(10);
    }
    win::push(Ev::Release(win, Button::Left, tx, ty));
    a.run_for(10);
}
fn begin_tool(a: &mut App, n: usize, t: Tool) {
    press(a, n, Act::Toolbox);
    a.run_for(200);
    press(a, n, Act::Use(t));
    let all = a.screens.len();
    until(a, "the screens stand still", |a| a.work.windows().len() == all);
}
fn files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|f| f.path()).collect()).unwrap_or_default()
}

/// From the click to the clipboard, the corner of the screen, the file, the touching up, and back.
#[test]
#[ignore = "needs a desktop"]
fn a_picture_is_taken_and_touched_up() {
    let Some(home) = std::env::var_os("SMOOTH_HOME") else { return };
    let dir = std::path::Path::new(&home).join("Mes captures");
    let own = dir.to_string_lossy().into_owned();
    let (mut a, _queue) = begin(three(), |c| {
        c.tools.folder = own;
        c.feeds.clipboard = true;
    });
    for n in 0..a.screens.len() {
        let (m, k) = (a.screens[n].m.clone(), a.screens[n].scale);
        let (had, saved) = (copied().len(), files(&dir));
        begin_tool(&mut a, n, Tool::Shot);
        let frozen = a.work.opening_took.as_ref().unwrap().screens[0][2];
        a.run_for(300);
        // Over the page and the chat, where there is text.
        let (from, to) = (((60.0 * k) as i32, (250.0 * k) as i32), ((420.0 * k) as i32, (400.0 * k) as i32));
        drag(&mut a, n, from, to);
        until(&mut a, "it is copied", |a| a.work.took[0].is_some());
        assert_eq!(a.st.guise, None);
        let Some(Kept::Picture(p, true)) = copied().get(had).cloned() else { panic!("not in the clipboard, or not marked") };
        assert_eq!((p.w as i32, p.h as i32), (to.0 - from.0, to.1 - from.1));
        safe::lands(&mut a);
        assert!(a.float_tells());
        assert_eq!(files(&dir).len(), saved.len(), "it is a file before anybody has said so");
        let f = safe::last(&a);
        assert_eq!((f.screen, f.pinned, f.shows, f.counts), (m.id, false, true, true));
        safe::presses(&mut a, f.id, Part::Pin, Button::Left);
        safe::presses(&mut a, f.id, Part::Save, Button::Left);
        // Until it is whole it has another name.
        let whole = |f: &std::path::PathBuf| f.extension().is_some_and(|e| e == "png");
        until(&mut a, "it is saved", |_| files(&dir).len() == saved.len() + 1 && files(&dir).iter().all(whole));
        until(&mut a, "it is listed", |a| a.st.stash.items.iter().filter(|i| i.shot()).count() == n + 1);
        let file = files(&dir).into_iter().find(|f| !saved.contains(f)).unwrap();
        println!("{n}: frozen after {frozen:.0} ms, copied {:?} after letting go, {file:?}", a.work.took[0].unwrap());
        until(&mut a, "all of it is given back", |a| a.work.is_empty());
        // Back up, a cover over the text, and home again.
        let first = std::fs::read(&file).unwrap();
        safe::opened(&mut a);
        let (view, zoom) = a.work.view().unwrap();
        assert_eq!((view.w as i32, view.h as i32, zoom), (to.0 - from.0, to.1 - from.1, 1.0), "not in its own size");
        let from = (view.x as i32, view.y as i32);
        press(&mut a, n, Act::Shoot(Shooting::Pen(Pen::Blur)));
        drag(&mut a, n, (from.0 + 30, from.1 + 40), (from.0 + 330, from.1 + 180));
        assert!(a.st.shoot.undo);
        key(&mut a, VK_RETURN);
        until(&mut a, "the new one is copied", |_| copied().len() == had + 2);
        let Some(Kept::Picture(q, true)) = copied().last().cloned() else { panic!("Windows may keep it") };
        assert_eq!((q.w, q.h), (p.w, p.h));
        let row = |p: &smooth_platform::image::Pixels, y: usize| p.bgra[(y * p.w as usize + 40) * 4..(y * p.w as usize + 300) * 4].to_vec();
        assert!((60..160).any(|y| row(&p, y) != row(&q, y)), "nothing is covered");
        until(&mut a, "it has taken the place of the first", |_| std::fs::read(&file).is_ok_and(|b| b != first && b.starts_with(b"\x89PNG")));
        until(&mut a, "in the list as well", |a| a.st.stash.items.iter().filter(|i| i.shot()).count() == n + 1);
        assert_eq!(files(&dir).len(), saved.len() + 1);
        safe::lands(&mut a);
        // Escape leaves it as it was, and copies nothing.
        safe::opened(&mut a);
        assert!(!a.st.shoot.undo, "what was covered could be uncovered");
        drag(&mut a, n, (from.0 + 30, from.1 + 40), (from.0 + 330, from.1 + 180));
        key(&mut a, VK_ESCAPE);
        assert!(!a.st.shoot.held && a.work.view().is_some(), "the first time only what is selected is let go of");
        key(&mut a, VK_ESCAPE);
        safe::lands(&mut a);
        a.run_for(200);
        assert_eq!((copied().len(), a.st.guise), (had + 2, None));
        assert!(!a.float_tells());
        until(&mut a, "all of it is given back", |a| a.work.is_empty());
    }
}

/// A window by itself, all of a screen, its text, and a colour; with the mouse and without.
#[test]
#[ignore = "needs a desktop"]
fn everything_can_be_taken() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |c| c.tools.save = false);
    for n in 0..a.screens.len() {
        let (m, k) = (a.screens[n].m.clone(), a.screens[n].scale);
        let of = |x: f32, y: f32| ((x * m.w as f32) as i32, (y * m.h as f32) as i32);
        // The page, by a point where nothing covers it: all of it is there.
        begin_tool(&mut a, n, Tool::Shot);
        let (x, y) = of(0.2, 0.6);
        let win = a.work.windows().into_iter().find(|w| w.0 == m.id).unwrap().1;
        win::push(Ev::Move(win, m.x + x, m.y + y));
        a.run_for(300);
        let had = copied().len();
        drag(&mut a, n, (x, y), (x, y));
        until(&mut a, "it is copied", |_| copied().len() > had);
        let Some(Kept::Picture(p, _)) = copied().last().cloned() else { panic!() };
        assert_eq!((p.w as i32, p.h as i32), of(0.58, 0.72));
        let at = |p: &smooth_platform::image::Pixels, x: u32, y: u32| p.bgra[((y * p.w + x) * 4) as usize..][..4].to_vec();
        assert_eq!(at(&p, p.w - 20, p.h / 2), [0xf2, 0xf6, 0xf7, 255], "the chat still lies over it");
        assert_eq!(at(&p, 0, 0)[3], 0, "its corners are not round");
        a.run_for(700);
        // All of the screen, with the keys alone.
        begin_tool(&mut a, n, Tool::Shot);
        press(&mut a, n, Act::Shoot(Shooting::Aim(Aim::Screen)));
        a.focus = None;
        key(&mut a, VK_RETURN);
        until(&mut a, "it is copied", |_| copied().len() > had + 1);
        let Some(Kept::Picture(p, _)) = copied().last().cloned() else { panic!() };
        assert_eq!((p.w as i32, p.h as i32), (m.w, m.h));
        a.run_for(700);
        // Text: two lines of the page.
        begin_tool(&mut a, n, Tool::Read);
        a.last = (m.x + x, m.y + y);
        println!("{n}: a screen of {} by {} is read in {:?}", m.w, m.h, until(&mut a, "it is read ahead", |a| a.work.has_read(m.id)));
        let page = of(0.04, 0.05);
        let line = |i: f32| page.1 + ((246.0 + 25.0 * i) * k) as i32;
        drag(&mut a, n, (page.0 + (10.0 * k) as i32, line(2.0) - 2), (page.0 + (400.0 * k) as i32, line(4.0) - 4));
        let took = a.work.took[1].unwrap();
        let Some(Kept::Text(t)) = copied().last().cloned() else { panic!("no text") };
        println!("{n}: {t:?} {took:?} after letting go");
        assert!(t.contains("La boucle fait 9 km") && t.contains("trois heures") && t.lines().count() == 2, "{t}");
        until(&mut a, "it says so", |a| matches!((&a.st.guise, &a.st.shoot.said), (Some((_, Guise::Say)), Some(Said::Text(_)))));
        until(&mut a, "that has been read", |a| a.st.guise.is_none());
        // Nothing is there, and that is said.
        begin_tool(&mut a, n, Tool::Read);
        drag(&mut a, n, of(0.7, 0.02), of(0.9, 0.1));
        until(&mut a, "it says so", |a| a.st.shoot.said == Some(Said::NoText));
        until(&mut a, "that has been read", |a| a.st.guise.is_none());
        // A colour.
        begin_tool(&mut a, n, Tool::Shot);
        press(&mut a, n, Act::Shoot(Shooting::Aim(Aim::Color)));
        drag(&mut a, n, of(0.01, 0.9), of(0.01, 0.9));
        assert!(matches!(copied().last(), Some(Kept::Text(t)) if t == "#1A2A78"), "{:?}", copied().last());
        until(&mut a, "it says so", |a| matches!(a.st.shoot.said, Some(Said::Color(_))));
        until(&mut a, "that has been read", |a| a.st.guise.is_none());
        // A right click ends it.
        begin_tool(&mut a, n, Tool::Shot);
        let win = a.work.windows()[0].1;
        win::push(Ev::Press(win, Button::Right, m.x + 9, m.y + 9));
        a.run_for(500);
        assert!(a.work.is_empty() && a.st.guise.is_none());
    }
}

/// Every pen, on one picture: what it leaves on it, and what is left of it after taking it back.
#[test]
#[ignore = "needs a desktop"]
fn every_pen_draws() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |c| c.tools.save = false);
    let lies = |a: &mut App| {
        safe::opened(a);
        let v = a.work.view().unwrap().0;
        (v.x as i32, v.y as i32)
    };
    let newest = || {
        let Some(Kept::Picture(p, _)) = copied().last().cloned() else { panic!("no picture") };
        p
    };
    let k = a.screens[0].scale;
    let (from, to) = (((60.0 * k) as i32, (250.0 * k) as i32), ((420.0 * k) as i32, (400.0 * k) as i32));
    begin_tool(&mut a, 0, Tool::Shot);
    drag(&mut a, 0, from, to);
    safe::lands(&mut a);
    a.run_for(300);
    let first = newest();
    for pen in [Pen::Ring, Pen::Arrow, Pen::Marker, Pen::Blur] {
        // Drawn and taken back it is the picture it was, to the last pixel.
        let had = copied().len();
        let from = lies(&mut a);
        press(&mut a, 0, Act::Shoot(Shooting::Pen(pen)));
        press(&mut a, 0, Act::Shoot(Shooting::Ink(2)));
        assert_eq!((a.st.shoot.pen, a.st.shoot.ink), (pen, 2));
        drag(&mut a, 0, (from.0 + 40, from.1 + 30), (from.0 + 260, from.1 + 120));
        assert!(a.st.shoot.undo, "{pen:?} leaves nothing");
        press(&mut a, 0, Act::Shoot(Shooting::Undo));
        assert!(!a.st.shoot.undo);
        key(&mut a, VK_ESCAPE);
        safe::lands(&mut a);
        assert_eq!(copied().len(), had);
        a.run_for(200);
    }
    // A mark, the text without leaving, and then only a part of it.
    let from = lies(&mut a);
    press(&mut a, 0, Act::Shoot(Shooting::Pen(Pen::Ring)));
    drag(&mut a, 0, (from.0 + 40, from.1 + 30), (from.0 + 260, from.1 + 120));
    let had = copied().len();
    press(&mut a, 0, Act::Shoot(Shooting::Copy));
    until(&mut a, "its text is copied", |_| copied().len() > had);
    assert!(matches!(copied().last(), Some(Kept::Text(t)) if t.contains("km")), "{:?}", copied().last());
    until(&mut a, "it is there again to be drawn on", |a| matches!(a.st.guise, Some((_, Guise::Edit))));
    a.run_for(500);
    assert!(a.st.shoot.undo, "the ring is lost");
    press(&mut a, 0, Act::Shoot(Shooting::Pen(Pen::Crop)));
    drag(&mut a, 0, (from.0 + 40, from.1 + 30), (from.0 + 340, from.1 + 160));
    let had = copied().len();
    press(&mut a, 0, Act::Shoot(Shooting::Keep));
    until(&mut a, "it is copied", |_| copied().len() > had);
    let p = newest();
    assert!((p.w as i32 - 300).abs() <= 1 && (p.h as i32 - 130).abs() <= 1, "{} x {}", p.w, p.h);
    assert_ne!(first.crop((40, 30, p.w, p.h)).bgra, p.bgra);
    until(&mut a, "all of it is given back", |a| a.work.is_empty());
}

/// A key of somebody's own: chosen, given to another tool, taken away, and never left half chosen.
#[test]
#[ignore = "needs a desktop"]
fn a_tool_has_a_key_of_its_own() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |c| c.tools.save = false);
    let of = |a: &App| (a.st.cfg.tools.shot_key.clone(), a.st.cfg.tools.text_key.clone());
    let give = |a: &mut App, t: Tool, k: u16| {
        a.act(Act::Hear(t), here());
        assert_eq!(a.st.toolbox.hears, Some(t));
        win::push(Ev::Heard(k));
        a.run_for(60);
    };
    a.open(crate::state::What::Settings(crate::state::Page::Keys), None, None);
    a.run_for(300);
    assert_eq!(of(&a), Default::default(), "nobody has asked for a key");
    give(&mut a, Tool::Read, b'T' as u16);
    assert_eq!((of(&a).0.as_str(), a.st.toolbox.hears), ("", None));
    let key_of = of(&a).1;
    assert!(!key_of.is_empty() && a.st.toolbox.keys[1].name.ends_with('T'));
    assert!(a.st.toolbox.keys[1].note.is_some(), "it does not say what is lost");
    // Ctrl alone is on the way to the whole of it, and Escape leaves everything as it was.
    give(&mut a, Tool::Shot, 0x11);
    assert_eq!(a.st.toolbox.hears, Some(Tool::Shot));
    win::push(Ev::Heard(0x1B));
    a.run_for(60);
    assert_eq!((of(&a), a.st.toolbox.hears), ((String::new(), key_of.clone()), None));
    // It can only do one thing.
    give(&mut a, Tool::Shot, b'T' as u16);
    assert_eq!(of(&a), (key_of, String::new()));
    give(&mut a, Tool::Shot, 0x2E);
    assert_eq!(of(&a), Default::default());
    // Whoever closes the settings is not listened to any more.
    a.act(Act::Hear(Tool::Shot), here());
    a.close_window();
    a.run_for(300);
    assert_eq!(a.st.toolbox.hears, None);
    // And this is what it does.
    win::push(Ev::Hotkey(1));
    a.run_for(300);
    assert!(matches!(a.st.guise, Some((_, Guise::Pick))) && a.st.shoot.aim == Aim::Text);
    key(&mut a, VK_ESCAPE);
    until(&mut a, "all of it is given back", |a| a.work.is_empty());
}

/// Without animations nothing flies.
#[test]
#[ignore = "needs a desktop"]
fn it_lands_without_flying() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |c| c.tools.save = false);
    for reduced in [true, false] {
        a.motion.reduced = reduced;
        begin_tool(&mut a, 0, Tool::Shot);
        drag(&mut a, 0, (80, 300), (500, 520));
        let begun = Instant::now();
        safe::lands(&mut a);
        let took = begun.elapsed();
        assert!(!reduced || took < Duration::from_millis(250), "{took:?}");
        until(&mut a, "all of it is given back", |a| a.work.is_empty());
        a.run_for(300);
        safe::opened(&mut a);
        key(&mut a, VK_ESCAPE);
        safe::lands(&mut a);
        a.run_for(300);
    }
}

/// What a screenshot takes is given back, and nothing goes on after it.
#[test]
#[ignore = "needs a desktop; measures"]
fn a_picture_leaves_nothing_behind() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = begin(three(), |c| c.tools.save = false);
    let mib = || smooth_platform::report::memory() as f64 / f64::from(1 << 20);
    let once = |a: &mut App, at: i32| {
        KEPT.lock().unwrap().clear();
        begin_tool(a, 0, Tool::Shot);
        a.run_for(300);
        let during = mib();
        drag(a, 0, (80, 300), (500 + at, 520));
        safe::lands(a);
        until(a, "all of it is given back", |a| a.work.is_empty());
        let id = safe::last(a).id;
        safe::presses(a, id, Part::Close, Button::Left);
        a.run_for(3000);
        KEPT.lock().unwrap().clear();
        during
    };
    // The first time wakes what stays: the reader of Windows, threads, fonts.
    let begun = mib();
    once(&mut a, 0);
    let before = mib();
    let during = (1..=4).map(|i| once(&mut a, i)).fold(0.0, f64::max);
    let after = mib();
    println!("private memory: {begun:.0} MiB, after the first {before:.0}, during one {during:.0}, after four more {after:.0}");
    println!("still to come: {:?}", a.timers.iter().map(|t| (t.0, t.1.saturating_duration_since(Instant::now()).as_secs())).collect::<Vec<_>>());
    assert!(after - before < 15.0, "something of it stays");
}
