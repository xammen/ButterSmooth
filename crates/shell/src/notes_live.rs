// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The notifications in the whole program, with the mouse and with the keys, on a desktop nobody sees, one test at a time:
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell notes_live::<test> -- --ignored --nocapture`.
//! `the_film` writes to the folder in `SMOOTH_FILM`. Nobody's own notifications are read.
use crate::app::{file, App, Run, Tick};
use crate::notes::Noting;
use crate::overlay::Slot;
use crate::reel::{Camera, Frame};
use crate::state::*;
use crate::ui::Spot;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Glass, Island, Theme};
use smooth_platform::notify::{Cmd, Event};
use smooth_platform::util::Monitor;
use std::sync::mpsc::{channel, Receiver};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_core::{w, PCWSTR};
use windows_numerics::{Vector2, Vector3};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

struct Hand {
    a: App,
    at: (i32, i32),
    /// What Windows is asked for.
    asked: Receiver<Cmd>,
    film: Option<(Camera, Vec<Frame>)>,
    _queue: windows::System::DispatcherQueueController,
}
fn start(dark: bool) -> Option<Hand> {
    std::env::var_os("SMOOTH_HOME")?;
    let queue = unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothNotes"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 1920, h: 1440, scale: 1.5, primary: true }]);
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.look.theme = if dark { Theme::Dark } else { Theme::Light };
    c.bar.order = vec![Island::Apps, Island::Status];
    // Off, so that nobody asks Windows for the real ones.
    (c.home.notifications, c.alerts.in_pill, c.alerts.codes) = (false, false, false);
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    assert!(a.to.notes.is_none());
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    a.run_for(3000);
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    let (to, asked) = channel();
    a.to.notes = Some(to);
    (a.st.cfg.home.notifications, a.st.cfg.alerts.in_pill) = (true, true);
    let made = crate::render::demo(dark, None, None);
    a.st.apps = made.apps;
    a.st.cfg.bar.icons.extend(made.cfg.bar.icons);
    let mut h = Hand { a, at: (-29000, -19990), asked, film: None, _queue: queue };
    let mut all = crate::render::demo(dark, None, None);
    crate::notes::made(&mut all, "apps");
    h.tell(Event::All(all.notes, vec![]));
    Some(h)
}
impl Hand {
    fn wait(&mut self, ms: u64) {
        let a = &mut self.a;
        match &mut self.film {
            Some((camera, film)) => {
                camera.roll(ms, film, || a.run_for(1)).unwrap();
                a.turn();
                a.settle();
            }
            None => a.run_for(ms),
        }
    }
    fn tell(&mut self, e: Event) {
        self.a.link.send(crate::jobs::Msg::Notes(e));
        self.wait(500);
    }
    fn ids(&self) -> Vec<u32> {
        self.a.st.notes.iter().map(|n| n.id).collect()
    }
    /// The first place on a surface that does this, and its middle on the desktop.
    fn find(&self, slot: Slot, what: impl Fn(&Spot) -> bool) -> Option<(i32, i32)> {
        let s = &self.a.screens[0];
        let page = &s.surface(slot)?.page;
        let p = page.order().into_iter().find(|p| page.spot(*p).is_some_and(&what))?;
        let r = s.spot(slot, p)?.1;
        Some((s.m.x + ((r.x + r.w / 2.0) * s.scale) as i32, s.m.y + ((r.y + r.h / 2.0) * s.scale) as i32))
    }
    fn go(&mut self, to: (i32, i32), ms: u64) {
        let (w, from, steps) = (self.a.screens[0].input, self.at, (ms / 16).max(4));
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let t = t * t * (3.0 - 2.0 * t);
            let p = |a: i32, b: i32| a + ((b - a) as f64 * t) as i32;
            win::push(Ev::Move(w, p(from.0, to.0), p(from.1, to.1)));
            self.wait(12);
        }
        self.at = to;
    }
    fn click(&mut self, b: Button, slot: Slot, what: impl Fn(&Spot) -> bool) {
        let to = self.find(slot, what).expect("it is not there");
        self.go(to, 320);
        let w = self.a.screens[0].input;
        for e in [Ev::Press(w, b, to.0, to.1), Ev::Release(w, b, to.0, to.1)] {
            win::push(e);
            self.wait(50);
        }
        self.wait(600);
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        win::push(Ev::Key(k.0));
        self.wait(80);
    }
    fn focus(&self) -> Option<Act> {
        let (_, slot, p) = self.a.focus?;
        self.a.screens[0].spot(slot, p).map(|(s, _)| s.act.clone())
    }
    fn removed(&self) -> Vec<u32> {
        self.asked.try_iter().filter_map(|c| if let Cmd::Remove(id) = c { Some(id) } else { None }).collect()
    }
}
fn opens(id: u32) -> impl Fn(&Spot) -> bool {
    move |s| matches!(s.act, Act::NoteOpen(i) if i == id)
}
fn does(n: Noting) -> impl Fn(&Spot) -> bool {
    move |s| matches!(&s.act, Act::Noting(x) if *x == n)
}

#[test]
#[ignore = "needs a desktop"]
fn by_hand() {
    let Some(mut h) = start(true) else { return };
    assert_eq!(h.a.st.waiting(), 7);
    h.a.open(What::Notes, None, None);
    h.wait(700);
    assert_eq!(h.a.st.waiting(), 0, "they have been seen");

    // A long one is read in full where it lies, and is not opened by that.
    let short = h.a.screens[0].surface(Slot::Pop).unwrap().rect.h;
    h.click(Button::Left, Slot::Pop, does(Noting::Unfold(11)));
    assert!(h.a.st.noted.open.contains(&11) && h.ids().len() == 7 && h.a.panel() == Some(&What::Notes));
    assert!(h.a.screens[0].surface(Slot::Pop).unwrap().rect.h > short + 40.0);
    h.click(Button::Left, Slot::Pop, does(Noting::Unfold(11)));
    assert_eq!(h.a.screens[0].surface(Slot::Pop).unwrap().rect.h, short);

    // Muted from the menu of a row, and taken back with the button that stands there then.
    let who = h.a.st.sender(&h.a.st.notes[0]);
    h.click(Button::Right, Slot::Pop, opens(13));
    assert_eq!(h.a.shown.menu.as_ref().map(|m| &m.what), Some(&What::Menu(Menu::Note(13))));
    h.click(Button::Left, Slot::Menu, does(Noting::Mute(13)));
    assert_eq!((h.a.st.cfg.alerts.muted.clone(), h.a.panel()), (vec![who.clone()], Some(&What::Notes)));
    assert_eq!(h.ids().len(), 7, "nothing is lost");
    h.click(Button::Left, Slot::Pop, does(Noting::Undo));
    assert!(h.a.st.cfg.alerts.muted.is_empty() && h.a.st.noted.muted.is_none());

    // Whoever is muted says nothing beside the clock, and is not counted. Another one is.
    h.a.noting(Noting::Mute(11));
    h.a.close(false);
    h.wait(400);
    assert!(h.a.st.noted.muted.is_none(), "with the panel the way back is gone, and the settings have it");
    let mut more = h.a.st.notes.clone();
    let new = |id, n: &smooth_platform::notify::Note| smooth_platform::notify::Note { id, title: format!("Nouveau {id}"), ..n.clone() };
    more.insert(0, new(21, &more[0]));
    h.tell(Event::All(more.clone(), vec![21]));
    assert!(h.a.st.toast.is_none() && h.a.st.waiting() == 0 && h.a.st.bell());
    more.insert(0, new(22, &more[2]));
    h.tell(Event::All(more.clone(), vec![22]));
    assert_eq!(h.a.st.toast.as_ref().map(|t| t.note.id), Some(22));

    // From the one beside the clock: a click on what is said then takes it back.
    let chip = |s: &Spot| s.chip == Some(smooth_core::centre::Thing::Message);
    h.click(Button::Right, Slot::Bar(Island::Status), chip);
    h.click(Button::Left, Slot::Menu, does(Noting::Mute(22)));
    assert_eq!(h.a.st.cfg.alerts.muted.len(), 2);
    assert_eq!(h.a.st.toast.as_ref().map(|t| t.to.clone()), Some(To::Unmute));
    h.click(Button::Left, Slot::Bar(Island::Status), chip);
    assert!(h.a.st.cfg.alerts.muted == [who.clone()] && h.a.st.toast.is_none());
    h.a.noting(Noting::Unmute(who));

    // Windows is quiet, and so are we; unless it is only meant to keep its own to itself.
    h.tell(Event::Windows(Some(true)));
    more.insert(0, new(23, &more[2]));
    h.tell(Event::All(more.clone(), vec![23]));
    assert!(h.a.st.toast.is_none() && h.a.st.quiet() && h.a.st.waiting() > 0, "it waits behind the bell");
    h.a.noting(Noting::Once);
    more.insert(0, new(24, &more[2]));
    h.tell(Event::All(more, vec![24]));
    assert!(h.a.st.toast.as_ref().is_some_and(|t| t.note.id == 24) && h.a.st.once());
    let _ = h.removed();

    // The keys: Tab to the first one, its menu, Delete, and Ctrl+Z after muting.
    win::push(Ev::Leave(h.a.screens[0].input));
    h.a.open(What::Notes, None, None);
    h.wait(700);
    for _ in 0..12 {
        h.key(VK_TAB);
        if matches!(h.focus(), Some(Act::NoteOpen(_))) {
            break;
        }
    }
    let Some(Act::NoteOpen(id)) = h.focus() else { panic!("the Tab key never comes to a notification") };
    h.key(VK_APPS);
    h.wait(300);
    assert_eq!(h.a.shown.menu.as_ref().map(|m| &m.what), Some(&What::Menu(Menu::Note(id))));
    h.key(VK_ESCAPE);
    h.wait(300);
    assert!(matches!(h.focus(), Some(Act::NoteOpen(i)) if i == id), "{:?} {:?} {:?} {:?}", h.a.panel(), h.a.focus, h.a.led, h.a.shown.menu.is_some());
    assert_eq!(h.a.panel(), Some(&What::Notes));
    h.key(VK_DELETE);
    h.wait(400);
    assert!(!h.ids().contains(&id) && h.removed() == [id]);
    h.a.noting(Noting::Mute(13));
    h.wait(200);
    assert!(h.a.list_key(VK_Z, true) && h.a.st.cfg.alerts.muted.is_empty());

    // Away with one app, those of it that are not shown as well.
    h.a.open(What::Notes, None, None);
    h.wait(500);
    let left: Vec<u32> = h.ids().into_iter().filter(|i| !crate::views::notes::alike(&h.a.st, 11).contains(i)).collect();
    let first = crate::views::notes::alike(&h.a.st, 11)[0];
    h.click(Button::Left, Slot::Pop, does(Noting::Clear(first)));
    assert!(h.ids() == left && !left.is_empty() && h.a.panel() == Some(&What::Notes), "{left:?} {:?}", h.ids());
    h.a.dirty |= topic::ALL;
    h.wait(200);
}

#[test]
#[ignore = "needs a desktop"]
fn after_the_lock() {
    let Some(mut h) = start(true) else { return };
    h.a.st.seen = h.a.st.notes.iter().map(|n| n.id).collect();
    let mut more = h.a.st.notes.clone();
    let mut comes = |h: &mut Hand, id: u32, body: &str| {
        let n = smooth_platform::notify::Note { id, title: format!("Nouveau {id}"), body: body.into(), ..more[0].clone() };
        more.insert(0, n);
        h.tell(Event::All(more.clone(), vec![id]));
    };
    let lock = |h: &mut Hand, on: bool| {
        win::push(Ev::Locked(on));
        win::push(Ev::Visible(!on));
        h.wait(100);
    };
    let shown = |h: &Hand| h.a.st.toast.as_ref().map(|t| (t.note.id, t.to.clone()));

    // One: nothing behind the lock screen, and after it the message itself, for its full time.
    lock(&mut h, true);
    comes(&mut h, 31, "Coucou");
    assert!(h.a.st.toast.is_none() && h.a.missed == [31]);
    h.wait(1500);
    lock(&mut h, false);
    h.wait(1500);
    assert_eq!(shown(&h), Some((31, To::Sender)));
    let left = h.a.st.toast.as_ref().unwrap().until.duration_since(std::time::Instant::now()).as_secs_f32();
    assert!(left > h.a.st.cfg.alerts.seconds as f32 - 2.0, "{left}");
    h.a.st.toast = None;

    // Several, over two times locked: one line, once, and a click opens the list.
    lock(&mut h, true);
    comes(&mut h, 32, "Un");
    comes(&mut h, 33, "Deux");
    lock(&mut h, false);
    lock(&mut h, true);
    h.wait(1500);
    assert!(h.a.st.toast.is_none(), "locked again before it was said");
    comes(&mut h, 34, "Trois");
    lock(&mut h, false);
    h.wait(1500);
    assert_eq!(shown(&h), Some((0, To::List)));
    assert!(h.a.st.toast.as_ref().unwrap().note.title.starts_with("3 messages") && h.a.missed.is_empty());
    h.click(Button::Left, Slot::Bar(Island::Status), |s| s.chip == Some(smooth_core::centre::Thing::Message));
    assert!(h.a.panel() == Some(&What::Notes) && h.a.st.toast.is_none());
    h.a.close(false);
    h.wait(400);
    lock(&mut h, true);
    lock(&mut h, false);
    h.wait(1500);
    assert!(h.a.st.toast.is_none(), "told once only");

    // A login code stays with its own rules: offered when it comes, and not counted or shown again.
    h.a.st.cfg.alerts.codes = true;
    lock(&mut h, true);
    comes(&mut h, 35, "Your verification code is 482913");
    assert!(h.a.st.code.is_some() && h.a.missed.is_empty());
    h.a.st.code = None;
    lock(&mut h, false);
    h.wait(1500);
    assert!(h.a.st.toast.is_none() && h.a.st.code.is_none());

    // What has left the list is forgotten, and its number can be used again.
    lock(&mut h, true);
    comes(&mut h, 36, "Parti");
    let left = h.a.st.notes.iter().filter(|n| n.id != 36).cloned().collect();
    h.tell(Event::All(left, vec![]));
    assert!(h.a.missed.is_empty());
    lock(&mut h, false);

    // A balloon and its copy, in either order: the click still goes to the icon.
    for (id, first) in [(37, true), (38, false)] {
        lock(&mut h, true);
        let filed = smooth_platform::notify::Note { id, title: format!("Bulle {id}"), body: "Là".into(), at: smooth_platform::util::now(), ..h.a.st.notes[0].clone() };
        let mut icon = smooth_platform::tray::Icon::default();
        icon.hwnd = id as isize;
        let balloon = smooth_platform::notify::Note { id: 0, tray: Some(icon), ..filed.clone() };
        let mut all = h.a.st.notes.clone();
        all.insert(0, filed);
        if first {
            h.a.toast(balloon.clone());
        }
        h.tell(Event::All(all, vec![id]));
        if !first {
            h.a.toast(balloon);
        }
        lock(&mut h, false);
        h.wait(1500);
        assert_eq!(h.a.st.toast.as_ref().and_then(|t| Some((t.note.id, t.note.tray.as_ref()?.hwnd))), Some((id, id as isize)), "balloon first: {first}");
        assert!(h.a.balloons.is_empty());
        h.a.st.toast = None;
    }
}

#[test]
#[ignore = "needs a desktop; writes a film"]
fn the_film() {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dark = std::env::var_os("SMOOTH_FILM_LIGHT").is_none();
    let Some(mut h) = start(dark) else { return };
    h.a.open(What::Notes, None, None);
    h.wait(900);
    let (gfx, r) = (h.a.gfx.clone(), h.a.screens[0].surface(Slot::Pop).unwrap().rect);
    // The panel grows upwards from the bar. Its menu lies beside the pointer.
    let (w, high) = (r.w + 260.0, r.h + 170.0);
    let (x, y) = (r.x - 130.0, r.bottom() + 70.0 - high);
    let size = ((w * 1.5) as usize / 2 * 2, (high * 1.5) as usize / 2 * 2);
    let root = h.a.screens[0].off().unwrap();
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
    stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    root.SetOffset(Vector3 { X: -(x * 1.5).round(), Y: -(y * 1.5).round(), Z: 0.0 }).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    h.film = Some((Camera::new(stage).unwrap(), vec![]));
    h.wait(700);
    h.click(Button::Left, Slot::Pop, does(Noting::Unfold(11)));
    h.wait(900);
    h.click(Button::Left, Slot::Pop, does(Noting::Unfold(11)));
    h.click(Button::Left, Slot::Pop, |s| matches!(s.act, Act::Noting(Noting::Whole(_))));
    h.wait(400);
    h.click(Button::Left, Slot::Pop, |s| matches!(s.act, Act::Noting(Noting::Whole(_))));
    h.click(Button::Right, Slot::Pop, opens(13));
    h.click(Button::Left, Slot::Menu, does(Noting::Mute(13)));
    h.wait(700);
    h.click(Button::Left, Slot::Pop, does(Noting::Undo));
    h.click(Button::Left, Slot::Pop, |s| matches!(s.act, Act::Noting(Noting::Clear(_))));
    h.wait(900);
    let film = h.film.take().unwrap().1;
    let mut gaps: Vec<f32> = film.windows(2).map(|f| f[1].ms - f[0].ms).filter(|g| *g < 60.0).collect();
    gaps.sort_by(f32::total_cmp);
    println!("{} pictures of {size:?}; between two of them: median {:.1} ms, 99 of 100 under {:.1} ms", film.len(), gaps[gaps.len() / 2], gaps[gaps.len() * 99 / 100]);
    // Raw, one after the other, 60 in a second, each as long as it was there.
    let mut out = std::io::BufWriter::new(std::fs::File::create(std::path::Path::new(&dir).join(format!("notes-{}-{}x{}.raw", if dark { "dark" } else { "light" }, size.0, size.1))).unwrap());
    let (from, to) = (film[0].ms, film.last().unwrap().ms + 500.0);
    let mut i = 0;
    for n in 0..((to - from) * 0.06) as usize {
        while i + 1 < film.len() && film[i + 1].ms - from <= n as f32 / 0.06 {
            i += 1;
        }
        std::io::Write::write_all(&mut out, &film[i].px).unwrap();
    }
}
