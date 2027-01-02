// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Finished downloads in the whole program, on a desktop nobody sees, with real files in a folder of their own.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell arrivals_live:: -- --ignored --nocapture --test-threads=1`, one test at a time.
//! With `SMOOTH_FILM=<folder>` the second one writes what it saw.
use crate::app::{file, App, Run, Tick};
use crate::arrivals::Arriving;
use crate::overlay::Slot;
use crate::state::*;
use crate::ui::Spot;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Config, Edge, Glass, Hide, Island};
use smooth_core::progress::{Kind, Load};
use smooth_platform::util::Monitor;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::WinRT::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

mod way;

const K: f32 = 1.5;

thread_local!(
    /// As if a window had come down to the edge of the screen.
    pub static JOINED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
);

struct Set {
    a: App,
    dir: PathBuf,
    _queue: windows::System::DispatcherQueueController,
}
impl Set {
    fn new(change: impl Fn(&mut Config)) -> Option<Set> {
        Set::with(K, change)
    }
    fn with(scale: f32, change: impl Fn(&mut Config)) -> Option<Set> {
        std::env::var_os("SMOOTH_HOME")?;
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothDownloads"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let dir = file("fetched");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Old one.pdf"), b"was here before").unwrap();
        // Nothing else in this process looks at it while the test begins.
        unsafe { std::env::set_var("SMOOTH_DOWNLOADS", &dir) };
        crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
        crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: (1400.0 * scale) as i32, h: (866.7 * scale) as i32, scale, primary: true }]);
        let mut c = Config::default();
        (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
        (c.ai.t3, c.ai.codex, c.look.glass, c.alerts.follow_windows) = (false, false, Glass::Solid, false);
        c.alerts.in_pill = false;
        c.bar.order = vec![Island::Apps, Island::Status];
        c.bar.pins = Some(
            ["Microsoft.Windows.Explorer", "MSEdge", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Microsoft.Paint_8wekyb3d8bbwe!App", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"]
                .map(String::from)
                .to_vec(),
        );
        change(&mut c);
        c.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
        a.run_for(1200);
        // What this computer has to say, and which programs are open on it, belongs in no film, and moves the bar meanwhile.
        a.list = std::sync::mpsc::channel().0;
        a.to.notes = None;
        a.st.toast = None;
        a.st.notes.clear();
        a.st.wins.clear();
        a.st.tasks.retain(|t| t.pinned);
        a.st.tasks.iter_mut().for_each(|t| t.windows.clear());
        a.st.devices.clear();
        a.dirty |= crate::views::topic::ALL;
        a.run_for(200);
        Some(Set { a, dir, _queue })
    }
    /// As a browser does it.
    fn fetch(&self, name: &str, bytes: &[u8]) {
        let part = self.dir.join(format!("{name}.crdownload"));
        std::fs::write(&part, bytes).unwrap();
        let mut mark = part.clone().into_os_string();
        mark.push(":Zone.Identifier");
        std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.example.org/a/page?with=words\r\nHostUrl=https://cdn.example.org/x\r\n").unwrap();
        std::fs::rename(part, self.dir.join(name)).unwrap();
    }
    fn until(&mut self, ms: u64, f: impl Fn(&App) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.a.run_for(20);
            if f(&self.a) {
                return true;
            }
        }
        false
    }
    fn names(&self) -> Vec<&str> {
        self.a.st.arrivals.shelf.items.iter().map(|a| a.name.as_str()).collect()
    }
    fn on(&self, id: u64) -> bool {
        self.a.screens[0].surface(Slot::Arrival(id as u16)).is_some()
    }
    /// The parcel in the bar, and its middle.
    fn parcel(&self) -> Option<(smooth_core::Rect, (i32, i32))> {
        let s = &self.a.screens[0];
        let r = s.surface(Slot::Bar(Island::Parcel)).filter(|_| s.shows(Island::Parcel))?.rect;
        Some((r, (s.m.x + (r.cx() * K) as i32, s.m.y + (r.cy() * K) as i32)))
    }
    fn drag(&mut self, (x, y): (i32, i32)) {
        let h = self.a.screens[0].input;
        self.to((x, y));
        win::push(Ev::Press(h, Button::Left, x, y));
        self.a.run_for(30);
        for i in 1..12 {
            win::push(Ev::Move(h, x - i * 30, y - i * 8));
            self.a.run_for(16);
        }
    }
    /// The bar under the parcel, with the pointer on it for long enough.
    fn open(&mut self) {
        let at = self.parcel().expect("no parcel").1;
        self.to(at);
        self.a.run_for(700);
        assert!(self.a.st.arrivals.open && !self.a.waiting(Tick::Arrivals), "the list opens and the time stands still");
    }
    fn at(&self, id: u64, f: impl Fn(&Spot) -> bool) -> (i32, i32) {
        let s = &self.a.screens[0];
        let f0 = s.surface(Slot::Arrival(id as u16)).expect("it is not there");
        let r = f0.page.out.spots.iter().find(|s| f(s)).expect("no such place").r.offset(f0.rect.x, f0.rect.y);
        (s.m.x + (r.cx() * K) as i32, s.m.y + (r.cy() * K) as i32)
    }
    fn to(&mut self, (x, y): (i32, i32)) {
        win::push(Ev::Move(self.a.screens[0].input, x, y));
        self.a.run_for(30);
    }
    fn click(&mut self, b: Button, at: (i32, i32)) {
        let h = self.a.screens[0].input;
        self.to(at);
        win::push(Ev::Press(h, b, at.0, at.1));
        self.a.run_for(30);
        win::push(Ev::Release(h, b, at.0, at.1));
        self.a.run_for(60);
    }
    fn leave(&mut self) {
        // Windows would say that a pointer which is not here has left, so it only goes elsewhere.
        self.to((-29000, -19500));
        self.a.run_for(400);
    }
}
fn whole(s: &Spot) -> bool {
    s.take.is_some()
}

#[test]
#[ignore = "needs a desktop"]
fn from_the_folder_to_the_bar_and_away() {
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 5) else { return };
    // What nobody has fetched does not come, nor what was there.
    std::fs::write(s.dir.join("Letter.txt"), b"written by a program").unwrap();
    s.fetch("Billets.pdf", b"%PDF-1.4 tickets");
    let begun = Instant::now();
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()), "nothing came");
    println!("on the shelf {:?} after it was finished", begun.elapsed());
    s.a.run_for(700);
    assert_eq!(s.names(), ["Billets.pdf"]);
    let one = s.a.st.arrivals.shelf.items[0].clone();
    assert_eq!((one.bytes, one.site.as_deref()), (16, Some("example.org")), "without the rest of the address");
    assert!(s.parcel().is_some() && !s.on(one.id) && s.a.waiting(Tick::Arrivals), "in the bar, and no list");

    // On the pointer the time stands still, but with one alone nothing unfolds.
    let (was, at) = s.parcel().unwrap();
    s.to(at);
    s.a.run_for(700);
    assert!(!s.a.st.arrivals.open && s.a.screens[0].arrivals_area().is_none() && !s.a.waiting(Tick::Arrivals));
    s.leave();
    // More of them: the parcel stays as wide as it is, and the bar grows over it.
    s.fetch("photo.png", b"no picture at all");
    s.fetch("setup.exe", b"MZ");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 3));
    s.a.run_for(500);
    assert_eq!(s.parcel().unwrap().0, was);
    let ids: Vec<u64> = s.a.st.arrivals.shown();
    s.open();
    assert!(!s.on(ids[0]) && ids[1..].iter().all(|id| s.on(*id)), "the newest is the parcel, and not there twice");
    let y = |s: &Set, id| s.a.screens[0].surface(Slot::Arrival(id as u16)).unwrap().rect;
    let (one, two) = (y(&s, ids[1]), y(&s, ids[2]));
    assert!((one.x, one.w) == (was.x, was.w) && (was.y - one.bottom()).abs() < 4.0 && two.bottom() == one.y, "on the bar, as wide as the parcel, the nearest first: {one:?} {two:?} {was:?}");
    // Something that is said beside the clock comes and goes meanwhile, and the bar with it.
    let bar = |s: &Set| s.a.screens[0].surface(Slot::Bar(Island::Apps)).unwrap().rect;
    let before = bar(&s);
    let pins = s.a.st.cfg.bar.pins.clone();
    s.a.set(|c| c.bar.pins.as_mut().unwrap().truncate(1));
    s.a.run_for(1000);
    let now = s.parcel().unwrap().0;
    assert!(bar(&s) != before && (now.cx() - was.cx()).abs() <= 1.0 && s.a.st.arrivals.open, "{now:?} {was:?}");
    assert_eq!(y(&s, ids[1]).x, now.x, "the list goes along with it");
    s.a.set(|c| c.bar.pins.clone_from(&pins));
    s.a.run_for(5000);
    assert_eq!(s.names().len(), 3, "nothing goes from under the pointer");
    // From the parcel to the list over it without the list closing on the way.
    let top = s.at(ids[2], whole);
    s.to(top);
    s.a.run_for(400);
    assert!(s.a.st.arrivals.open);
    // A program is shown, never started, neither in the list nor from the bar.
    let exe = s.a.st.arrivals.shelf.items.iter().find(|a| a.name == "setup.exe").unwrap().id;
    assert_eq!(exe, ids[0]);
    s.fetch("last.txt", b"words");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 4));
    s.a.run_for(400);
    assert!(s.on(exe) && y(&s, exe).bottom() > y(&s, ids[1]).bottom(), "it has gone up from the parcel into the list");
    let shown = Slot::Arrival(exe as u16);
    let last = s.a.st.arrivals.newest().unwrap();
    s.a.arrival(Arriving::Hide(last));
    assert!(s.until(1000, |a| a.screens[0].surface(Slot::Arrival(exe as u16)).is_none()), "and back down");
    s.a.run_for(400);
    for slot in [shown, Slot::Bar(Island::Parcel)].into_iter().filter(|x| s.a.screens[0].surface(*x).is_some()) {
        let page = &s.a.screens[0].surface(slot).unwrap().page.out.spots;
        assert!(page.iter().all(|s| !matches!(s.act, Act::Arrival(Arriving::Open(_)))) && page.iter().any(|s| matches!(s.act, Act::Reveal(_))));
    }

    // Taken, and let go of over nothing: it is back.
    let at = s.at(ids[1], whole);
    s.drag(at);
    assert!(s.a.taking.is_some() && s.a.st.arrivals.held == Some(ids[1]) && !s.on(ids[1]), "it hangs on the pointer");
    s.a.taken(false);
    s.a.run_for(900);
    assert!(s.a.taking.is_none() && s.names().len() == 3 && s.a.st.arrivals.held.is_none() && s.parcel().is_some(), "nobody took it");
    // Taken for good. The file stays where it is.
    s.leave();
    s.open();
    let at = s.at(ids[1], whole);
    let name = s.a.st.arrivals.shelf.get(ids[1]).unwrap().name.clone();
    s.drag(at);
    s.a.taken(true);
    s.a.run_for(600);
    assert!(s.names().len() == 2 && !s.on(ids[1]) && s.dir.join(name).exists());

    // Its menu holds the list open, and closes with a step back.
    s.leave();
    s.open();
    let at = s.at(ids[2], whole);
    s.click(Button::Right, at);
    s.a.run_for(300);
    assert!(matches!(s.a.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::Arrival(_)))));
    s.a.run_for(800);
    assert!(s.a.st.arrivals.open);
    win::push(Ev::Key(0x1b));
    s.a.run_for(200);
    assert!(s.a.shown.menu.is_none());

    // Taken away with its cross, and the next one is under the pointer that has not moved.
    s.fetch("more.pdf", b"%PDF");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 3));
    s.a.run_for(400);
    let cross = s.at(ids[0], |s| matches!(s.act, Act::Arrival(Arriving::Hide(_))));
    let (gone, next) = (s.a.st.arrivals.shelf.get(ids[0]).unwrap().path.clone(), ids[2]);
    s.click(Button::Left, cross);
    s.a.run_for(600);
    assert!(s.names().len() == 2 && std::path::Path::new(&gone).exists(), "only from here");
    assert!(matches!(s.a.hover, Some((_, Slot::Arrival(n), _)) if n as u64 == next) && s.a.st.arrivals.open, "{:?}", s.a.hover);
    // The last but one goes: the bar is what it was.
    let more = s.a.st.arrivals.newest().unwrap();
    s.a.arrival(Arriving::Hide(more));
    s.a.run_for(700);
    assert!(s.names().len() == 1 && s.a.screens[0].arrivals_area().is_none() && !s.on(next));
    // Gone from the folder, gone from here.
    s.fetch("again.pdf", b"%PDF");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 2));
    std::fs::remove_file(s.dir.join("again.pdf")).unwrap();
    assert!(s.until(2000, |a| a.st.arrivals.shelf.items.len() == 1));

    // While the computer is locked or a game runs the time stands still, and they are there afterwards.
    s.leave();
    s.a.run_for(500);
    assert!(!s.a.st.arrivals.open && !s.on(next) && s.a.waiting(Tick::Arrivals), "it runs again");
    win::push(Ev::Locked(true));
    s.fetch("While away.zip", b"PK");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 2));
    s.a.run_for(5500);
    assert!(s.names().len() == 2 && s.a.st.arrivals.on.is_none() && !s.a.waiting(Tick::Arrivals));
    win::push(Ev::Locked(false));
    s.a.run_for(500);
    assert!(s.parcel().is_some() && s.a.waiting(Tick::Arrivals), "both are there afterwards");
    // Nobody is at them: they go by themselves, and then nothing waits for anything.
    assert!(s.until(7000, |a| a.st.arrivals.shelf.items.is_empty()));
    s.a.run_for(900);
    assert!(s.parcel().is_none() && !s.a.waiting(Tick::Arrivals) && !s.a.waiting(Tick::Fan) && s.a.arrival_faces.is_empty());
    assert_eq!(std::fs::read_dir(&s.dir).unwrap().count(), 8, "of the files none was touched");
}

#[test]
#[ignore = "needs a desktop"]
fn straight_from_the_bar() {
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 5) else { return };
    // Somebody is about to click in the bar. Nothing moves away from under them, so it waits until they have gone.
    let clock = {
        let o = &s.a.screens[0];
        let r = o.surface(Slot::Bar(Island::Status)).unwrap().rect;
        (o.m.x + (r.cx() * K) as i32, o.m.y + (r.cy() * K) as i32)
    };
    s.to(clock);
    s.fetch("One.pdf", b"%PDF");
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()));
    s.a.run_for(5500);
    assert!(s.parcel().is_none() && s.names().len() == 1, "it waits, and its time too");
    s.leave();
    s.a.run_for(400);
    let (r, at) = s.parcel().expect("now it is there");
    // Held for a moment before it is dragged: that is no wish to arrange the bar.
    let h = s.a.screens[0].input;
    s.to(at);
    win::push(Ev::Press(h, Button::Left, at.0, at.1));
    s.a.run_for(900);
    assert!(s.a.st.arranging.is_none());
    for i in 1..12 {
        win::push(Ev::Move(h, at.0 - i * 20, at.1 - i * 20));
        s.a.run_for(16);
    }
    assert!(s.a.taking.is_some() && !s.a.st.arrivals.open && s.parcel().is_some_and(|p| p.0 == r), "its place stays while it is on its way");
    s.a.taken(false);
    s.a.run_for(900);
    assert_eq!(s.parcel().map(|p| p.0), Some(r));
    s.leave();
    s.drag(at);
    s.a.taken(true);
    s.a.run_for(900);
    assert!(s.names().is_empty() && s.parcel().is_none());

    // Many of them. About eight are seen, and the wheel brings the others.
    s.leave();
    for i in 0..18 {
        s.fetch(&format!("File {i}.zip"), b"PK");
    }
    assert!(s.until(6000, |a| a.st.arrivals.shelf.items.len() == 18), "{:?}", s.names());
    s.a.run_for(500);
    s.open();
    let o = &s.a.screens[0];
    let list: Vec<_> = s.a.st.arrivals.shown().into_iter().filter_map(|id| o.surface(Slot::Arrival(id as u16)).map(|c| c.rect)).collect();
    println!("{} of 18 in the list on a screen of {} points", list.len(), o.ctx.h);
    let area = o.arrivals_area().unwrap();
    assert!(list.len() <= 9 && area.h < 8.5 * 36.0 && area.y >= 0.0 && (area.bottom() - r.y).abs() < 4.0, "{area:?}");
    let (first, last) = (s.a.st.arrivals.above()[0], *s.a.st.arrivals.above().last().unwrap());
    assert!(s.on(first) && !s.on(last));
    let on = s.at(first, whole);
    s.to(on);
    for _ in 0..12 {
        win::push(Ev::Wheel(h, 120, on.0, on.1));
        s.a.run_for(30);
    }
    s.a.run_for(500);
    assert!(s.on(last) && !s.on(first) && s.a.st.arrivals.open);
    assert!(matches!(s.a.hover, Some((_, Slot::Arrival(n), _)) if n as u64 != first), "another one is under the pointer: {:?}", s.a.hover);
    // A click with the right button on the parcel names them.
    s.click(Button::Right, at);
    s.a.run_for(400);
    assert!(matches!(s.a.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::Arrivals))));
    s.a.close(false);
    // Whoever arranges the bar arranges its widgets, and the parcel is none of them.
    s.leave();
    s.a.st.arranging = Some(1);
    s.a.dirty |= crate::views::topic::ALL;
    s.a.run_for(500);
    assert!(s.parcel().is_none() && !s.a.waiting(Tick::Arrivals) && s.names().len() == 18);
    s.a.st.arranging = None;
    s.a.dirty |= crate::views::topic::ALL;
    s.a.run_for(500);
    assert!(s.parcel().is_some());
    // Do not disturb: only its picture.
    let wide = s.parcel().unwrap().0.w;
    s.a.set(|c| c.alerts.do_not_disturb = true);
    s.a.run_for(500);
    assert!(s.parcel().unwrap().0.w < wide / 2.0);
    // Switched off, nobody listens and nothing is left.
    s.a.set(|c| c.alerts.downloads = false);
    s.a.run_for(500);
    assert!(s.a.downloads.is_none() && s.names().is_empty() && s.parcel().is_none());
    s.fetch("Too late.pdf", b"%PDF");
    s.a.run_for(1500);
    assert!(s.names().is_empty());
}

/// A file that grows by itself while the program runs, as a browser writes it.
struct Grows {
    file: std::fs::File,
    part: PathBuf,
}
impl Grows {
    fn new(s: &Set, name: &str) -> Grows {
        let part = s.dir.join(format!("{name}.crdownload"));
        Grows { file: std::fs::File::create(&part).unwrap(), part }
    }
    fn to(&self, bytes: u64) {
        self.file.set_len(bytes).unwrap();
    }
    fn end(self) {
        drop(self.file);
        let mut mark = self.part.clone().into_os_string();
        mark.push(":Zone.Identifier");
        std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://cdn.example.org/x\r\n").unwrap();
        std::fs::rename(&self.part, self.part.with_extension("")).unwrap();
    }
}
impl Set {
    /// What the browser with this window says to the bar of Windows.
    fn browser(&mut self, exe: &str, hwnd: isize, says: Option<(Kind, u8)>) {
        if !self.a.st.wins.iter().any(|w| w.hwnd == hwnd) {
            self.a.st.wins.push(smooth_platform::wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: exe.into(), pid: 1, minimized: false, monitor: 1, size: (800.0, 600.0) });
        }
        self.a.st.loads.remove(&hwnd);
        self.a.st.loads.extend(says.map(|(kind, percent)| (hwnd, Load { kind, percent })));
        self.a.further();
    }
    fn far(&self) -> Option<&smooth_core::coming::Far> {
        self.a.st.arrivals.far.as_ref()
    }
}

#[test]
#[ignore = "needs a desktop"]
fn one_that_is_still_on_its_way() {
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 0) else { return };
    let butter = |s: &Set| s.a.screens[0].surface(Slot::Bar(Island::Parcel)).and_then(|p| p.page.out.butter);
    let edge = r"c:\programs\msedge.exe";
    // Nothing is said of one that is quick, and nobody knows how long this one is.
    let g = Grows::new(&s, "Film.mp4");
    g.to(1_000_000);
    s.a.run_for(1500);
    assert!(s.parcel().is_none() && s.far().is_none(), "too early");
    assert!(s.until(2000, |a| a.st.arrivals.far.is_some()));
    assert_eq!(s.far().unwrap().bytes, None, "it could be a place kept for all of it");
    g.to(48_000_000);
    s.a.run_for(800);
    let r = s.parcel().expect("it is on its way").0;
    let is = s.far().unwrap().clone();
    assert!(is.part.is_none() && is.bytes == Some(48_000_000) && is.name.as_deref() == Some("Film.mp4"), "{is:?}");
    assert!(butter(&s).is_some_and(|b| !b.known) && s.a.st.arrivals.sign.is_none(), "it calls nobody");
    // Now its browser says so. Only the parcel is told, and the bar stays as it is.
    s.browser(edge, 7001, Some((Kind::Running, 40)));
    assert_eq!(s.a.dirty & crate::views::topic::PLACES, 0, "that is one number, and no other bar");
    s.a.run_for(300);
    assert!(butter(&s).is_some_and(|b| b.known && b.way.target() == 0.4) && s.parcel().unwrap().0 == r);
    // It jumps, waits and fails.
    g.to(96_000_000);
    s.browser(edge, 7001, Some((Kind::Running, 80)));
    s.a.run_for(700);
    assert_eq!(butter(&s).unwrap().way.target(), 0.8);
    s.browser(edge, 7001, Some((Kind::Paused, 80)));
    s.a.run_for(300);
    assert!(butter(&s).unwrap().held && s.far().unwrap().kind == Kind::Paused);
    s.browser(edge, 7001, Some((Kind::Failed, 80)));
    s.a.run_for(300);
    assert!(s.far().unwrap().kind == Kind::Failed && s.parcel().unwrap().0 == r);
    // A second browser that fetches something: nobody knows whose number is whose.
    s.browser(edge, 7001, Some((Kind::Running, 81)));
    s.browser(r"c:\programs\chrome.exe", 7002, Some((Kind::Running, 10)));
    assert!(s.far().unwrap().part.is_none());
    s.browser(r"c:\programs\chrome.exe", 7002, None);
    assert_eq!(s.far().unwrap().part, Some(0.81));
    // It is there, and lies where it was.
    g.end();
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()));
    assert!(s.a.st.arrivals.way.as_ref().unwrap().ends.is_some() && s.far().is_none());
    s.browser(edge, 7001, None);
    s.a.run_for(2200);
    assert!(s.parcel().unwrap().0 == r && butter(&s).is_none() && s.a.screens[0].surface(Slot::Bar(Island::Parcel)).unwrap().page.rests(), "no butter is left behind");
    assert_eq!(s.names(), ["Film.mp4"]);

    // Two more, over one that is there: one parcel for both, and what was there is in the list.
    let (a, b) = (Grows::new(&s, "a.zip"), Grows::new(&s, "b.zip"));
    for i in 1..14u64 {
        a.to(i * 1_000_000);
        b.to(i * 2_000_000);
        s.a.run_for(200);
    }
    assert!(s.far().is_some_and(|f| f.files == 2 && f.name.is_none() && f.part.is_none()), "{:?}", s.far());
    let film = s.a.st.arrivals.newest().unwrap();
    s.open();
    assert!(s.on(film), "it is over those that come");
    s.leave();
    // One is taken back, the other is there: no word of the first is left.
    let gone = b.part.clone();
    drop(b);
    std::fs::remove_file(gone).unwrap();
    assert!(s.until(1000, |a| a.st.arrivals.far.as_ref().is_some_and(|f| f.files == 1)));
    a.end();
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 2));
    s.a.run_for(700);
    assert!(s.far().is_none() && s.parcel().unwrap().0 == r);
    // Alone and taken back: the parcel goes with it.
    s.a.arrival(Arriving::Clear);
    let c = Grows::new(&s, "c.zip");
    c.to(5_000_000);
    assert!(s.until(4000, |a| a.st.arrivals.far.is_some()));
    s.a.run_for(500);
    assert!(s.parcel().is_some());
    let gone = c.part.clone();
    drop(c);
    std::fs::remove_file(gone).unwrap();
    assert!(s.until(1000, |a| a.st.arrivals.far.is_none()));
    s.a.run_for(700);
    assert!(s.parcel().is_none());
    // Not wanted: nothing is said until it is there.
    s.a.set(|c| c.alerts.downloads_coming = false);
    s.a.run_for(300);
    let d = Grows::new(&s, "d.zip");
    d.to(5_000_000);
    s.a.run_for(3000);
    assert!(s.far().is_none() && s.parcel().is_none());
    d.end();
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 1));
}

/// What the whole program works while 200 MB come down in eight seconds: without a word about it, and with butter.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_the_butter_costs() {
    windows_core::link!("kernel32.dll" "system" fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32);
    let used = || {
        let mut n = 0;
        unsafe { QueryProcessCycleTime(HANDLE(-1isize as _), &mut n) };
        n as f64 / 1e6
    };
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 0) else { return };
    for on in [false, true] {
        s.a.set(|c| c.alerts.downloads_coming = on);
        s.a.run_for(1000);
        let was = used();
        s.a.run_for(8000);
        println!("nothing comes, {on}: {:.0} million cycles", used() - was);
        let g = Grows::new(&s, &format!("{on}.zip"));
        let was = used();
        for i in 1..=32u64 {
            g.to(i * 6_250_000);
            s.browser(r"c:\programs\msedge.exe", 7001, Some((Kind::Running, (i * 3) as u8)));
            s.a.run_for(250);
        }
        println!("200 MB come, {on}: {:.0} million cycles", used() - was);
        if on {
            let (st, motion) = (&mut s.a.st, s.a.motion);
            let was = used();
            for i in 0..100 {
                st.arrivals.way.as_mut().unwrap().said = i;
                s.a.screens[0].count(st, motion).unwrap();
            }
            println!("a hundred numbers: {:.1} million cycles", used() - was);
        }
        g.end();
        s.browser(r"c:\programs\msedge.exe", 7001, None);
        s.a.run_for(2500);
    }
}

#[test]
#[ignore = "needs a desktop"]
fn one_on_its_way_calls_no_hidden_bar() {
    let Some(mut s) = Set::new(|c| (c.alerts.downloads_seconds, c.alerts.seconds, c.bar.hide) = (0, 2, Hide::Always)) else { return };
    s.leave();
    s.a.run_for(1200);
    let g = Grows::new(&s, "Film.mp4");
    g.to(9_000_000);
    assert!(s.until(4000, |a| a.st.arrivals.far.is_some()));
    s.a.run_for(1000);
    assert!(s.parcel().is_none(), "it waits in the bar");
    g.end();
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()));
    s.a.run_for(600);
    assert!(s.parcel().is_some(), "now it is worth a look");
}

#[test]
#[ignore = "needs a desktop"]
fn a_bar_at_the_top_that_hides() {
    let Some(mut s) = Set::new(|c| (c.alerts.downloads_seconds, c.alerts.seconds, c.bar.hide, c.bar.edge) = (12, 2, Hide::Always, Edge::Top)) else { return };
    let apps = |s: &Set| s.a.screens[0].shows(Island::Apps);
    s.leave();
    s.a.run_for(1200);
    assert!(!apps(&s) && s.parcel().is_none(), "it hides");
    // It looks out with the clock for as long as a notification does, without the rest of the bar.
    s.fetch("One.pdf", b"%PDF");
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()));
    s.a.run_for(600);
    let (r, _) = s.parcel().expect("nobody would see it");
    assert!(!apps(&s) && r.y < 60.0);
    s.fetch("Two.pdf", b"%PDF");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 2));
    s.a.run_for(300);
    // The list hangs down from there, and as long as somebody is at it nothing goes.
    s.open();
    let id = s.a.st.arrivals.above()[0];
    let card = s.a.screens[0].surface(Slot::Arrival(id as u16)).unwrap().rect;
    assert!((card.y - r.bottom()).abs() < 4.0 && card.x == r.x, "{card:?} {r:?}");
    s.a.run_for(2500);
    assert!(s.parcel().is_some() && s.on(id));
    let at = s.at(id, whole);
    s.drag(at);
    assert!(s.a.taking.is_some());
    s.a.run_for(2500);
    assert!(s.parcel().is_some(), "where it goes back to is there while it is on its way");
    s.a.taken(false);
    s.leave();
    s.a.run_for(3000);
    assert!(s.parcel().is_none() && s.names().len() == 2, "away again, and it still waits in the bar");
    assert!(s.until(15000, |a| a.st.arrivals.shelf.items.is_empty()));
}

/// The list in every kind of bar as the compositor shows it, at rest and on its way, into the folder `SMOOTH_LOOKS`.
#[test]
#[ignore = "needs a desktop; writes pictures"]
fn looks() {
    use smooth_core::config::{BarStyle, Theme};
    use smooth_core::zones::Zone;
    use windows_numerics::{Vector2, Vector3};
    let Ok(dir) = std::env::var("SMOOTH_LOOKS") else { return };
    let dir = PathBuf::from(dir);
    type Look = (&'static str, fn(&mut Config), bool, bool);
    let kinds: [Look; 10] = [
        ("dock", |_| {}, false, true),
        ("dock-light", |c| c.look.theme = Theme::Light, false, true),
        ("strip", |_| {}, true, true),
        ("spread", |c| c.bar.zones.extend([(Island::Status, Zone::Right)]), false, true),
        ("spread-strip", |c| c.bar.zones.extend([(Island::Status, Zone::Right)]), true, true),
        ("glass", |c| c.look.glass = Glass::Live, false, true),
        ("top", |c| c.bar.edge = Edge::Top, false, false),
        ("islands", |c| c.bar.style = BarStyle::Islands, false, false),
        ("quiet", |c| c.alerts.do_not_disturb = true, false, true),
        ("islands-quiet", |c| (c.bar.style, c.alerts.do_not_disturb) = (BarStyle::Islands, true), false, false),
    ];
    // A bar elsewhere, or of another style, is another screen to the camera: those begin with it, one in a run.
    let only = std::env::var("SMOOTH_LOOK").ok();
    let begin = |c: &mut Config| {
        c.alerts.downloads_seconds = 0;
        kinds.iter().filter(|k| only.as_deref() == Some(k.0)).for_each(|k| k.1(c));
    };
    let Some(mut s) = Set::new(begin) else { return };
    let gfx = s.a.gfx.clone();
    const BOX: (f32, f32) = (640.0, 260.0);
    let root = s.a.screens[0].off().unwrap();
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: BOX.0 * K, Y: BOX.1 * K }).unwrap();
    stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    let camera = crate::reel::Camera::new(stage).unwrap();
    for n in ["Lettre au syndic.docx", "Billets de train Lyon - Annecy (aller et retour).pdf", "setup.exe", "photo.png"] {
        s.fetch(n, &vec![b'x'; 248_000]);
        s.a.run_for(150);
    }
    assert!(s.until(5000, |a| a.st.arrivals.shelf.items.len() == 4));
    let plain = s.a.st.cfg.clone();
    for (name, change, joined, _) in kinds.into_iter().filter(|k| only.as_ref().map_or(k.3, |o| o == k.0)) {
        s.leave();
        s.a.set(|c| *c = plain.clone());
        s.a.set(change);
        JOINED.set(joined);
        s.a.look_around();
        s.a.dirty |= crate::views::topic::ALL;
        s.a.run_for(900);
        let (r, at) = s.parcel().unwrap();
        let top = s.a.st.cfg.bar.edge == Edge::Top;
        let to = |v: f32| (v * K).round();
        root.SetOffset(Vector3 { X: to(BOX.0 * 0.62 - r.cx()), Y: if top { 0.0 } else { to(BOX.1) - 1300.0 }, Z: 0.0 }).unwrap();
        s.to(at);
        let mut frames = vec![];
        camera.roll(900, &mut frames, || s.a.run_for(4)).unwrap();
        s.leave();
        let mut back = vec![];
        s.to(at);
        s.a.run_for(700);
        s.to((-29000, -19500));
        camera.roll(700, &mut back, || s.a.run_for(4)).unwrap();
        let (w, h) = ((BOX.0 * K) as u32, (BOX.1 * K) as u32);
        let light = !s.a.st.pal.dark;
        let sheet = |frames: &[&crate::reel::Frame], what: &str| {
            let mut bgra = vec![];
            for f in frames {
                bgra.extend(f.px.as_chunks::<4>().0.iter().enumerate().flat_map(|(i, p)| {
                    let (x, a) = ((i as u32 % w) as f32 / w as f32, 1.0 - p[3] as f32 / 255.0);
                    let b = if light { [225.0, 205.0 - 20.0 * x, 190.0] } else { [110.0, 70.0 + 20.0 * x, 60.0 + 60.0 * x] };
                    [0, 1, 2].map(|c| (p[c] as f32 + b[c] * a).min(255.0) as u8).into_iter().chain([255])
                }));
            }
            let all = smooth_platform::image::Pixels { w, h: h * frames.len() as u32, bgra };
            smooth_platform::image::save_png(&dir.join(format!("{name}{what}.png")), &all).unwrap();
        };
        sheet(&[frames.last().unwrap()], "");
        // What moves, one after the other.
        let moving = |all: &[crate::reel::Frame]| -> Vec<usize> { (1..all.len()).filter(|i| all[*i].px != all[*i - 1].px).collect() };
        for (all, what) in [(&frames, "-opens"), (&back, "-closes")] {
            let m = moving(all);
            println!("{name}{what}: {} pictures, {} of them new, {:?}", all.len(), m.len(), m.iter().map(|i| all[*i].ms.round() as i32 - all[m[0]].ms.round() as i32).collect::<Vec<_>>());
            let some: Vec<_> = m.iter().step_by((m.len() / 6).max(1)).map(|i| &all[*i]).take(7).collect();
            sheet(&some, what);
        }
    }
}

/// How large the filmed end of the bar is.
const SHOT: (f32, f32) = (860.0, 480.0);
/// And how much of the screen is on its right.
const BESIDE: f32 = 170.0;
struct Film {
    s: Set,
    camera: crate::reel::Camera,
    out: std::io::BufWriter<std::fs::File>,
    last: f32,
    /// Where the pointer was, in points of the film, and whether its button was down.
    hand: Vec<(f32, f32, f32, bool)>,
    down: bool,
    cues: Vec<(f32, &'static str)>,
}
impl Film {
    fn corner(&self) -> (f32, f32) {
        let m = &self.s.a.screens[0].m;
        (m.x as f32 + m.w as f32 - (SHOT.0 + BESIDE) * K, m.y as f32 + m.h as f32 - SHOT.1 * K)
    }
    fn now(&self) -> f32 {
        self.camera.now().unwrap_or(0.0)
    }
    /// So long, with `f` from 0 to 1 on the way.
    fn roll(&mut self, ms: u64, mut f: impl FnMut(&mut App, f32)) {
        use std::io::Write;
        let begun = Instant::now();
        loop {
            let t = begun.elapsed().as_secs_f32() * 1000.0 / ms as f32;
            let (a, down) = (&mut self.s.a, self.down);
            let mut frames = vec![];
            self.camera
                .roll(10, &mut frames, || {
                    f(a, t.min(1.0));
                    a.run_for(4);
                })
                .unwrap();
            let c = self.corner();
            let at = self.s.a.last;
            self.hand.push((self.now(), (at.0 as f32 - c.0) / K, (at.1 as f32 - c.1) / K, down));
            // More than sixty a second nobody sees in a film.
            for f in frames {
                if f.ms - self.last >= 15.0 {
                    self.last = f.ms;
                    self.out.write_all(&f.ms.to_le_bytes()).unwrap();
                    self.out.write_all(&f.px).unwrap();
                }
            }
            if t >= 1.0 {
                return;
            }
        }
    }
    fn rest(&mut self, ms: u64) {
        self.roll(ms, |_, _| {});
    }
    /// The pointer goes there on a curve, as a hand does.
    fn glide(&mut self, ms: u64, to: (i32, i32), bow: f32) {
        let (from, h) = (self.s.a.last, self.s.a.screens[0].input);
        let mut was = from;
        self.roll(ms, |a, t| {
            let e = t * t * (3.0 - 2.0 * t);
            let up = (std::f32::consts::PI * e).sin() * bow;
            let at = ((from.0 as f32 + (to.0 - from.0) as f32 * e) as i32, (from.1 as f32 + (to.1 - from.1) as f32 * e - up) as i32);
            if at == was {
                return;
            }
            was = at;
            if a.taking.is_some() {
                a.last = at;
                a.drag_on();
            } else {
                win::push(Ev::Move(h, at.0, at.1));
            }
        });
    }
    fn end(mut self, dir: &std::path::Path) {
        use std::io::Write;
        self.cue("end");
        self.out.flush().unwrap();
        std::fs::write(dir.join("film.json"), serde_json::json!({ "size": [SHOT.0 * K, SHOT.1 * K], "k": K, "hand": self.hand, "cues": self.cues }).to_string()).unwrap();
    }
    fn cue(&mut self, what: &'static str) {
        let t = self.now();
        self.cues.push((t, what));
    }
}
/// What lies behind: a desk and the window of a chat, before and after something was dropped into it.
fn ground(st: &State, gfx: &smooth_compose::Gfx, photo: &smooth_compose::Bitmap, dropped: bool) -> Vec<u8> {
    use smooth_core::color::rgb;
    use smooth_core::rect;
    let ctx = crate::ui::Ctx { docked: false, apps: 0, monitor: 1, w: SHOT.0, h: SHOT.1, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    let ground = |p: &mut smooth_compose::Painter| {
        let dark = st.pal.dark;
        let ui = crate::ui::Ui::new(p, st, ctx);
        let desk = if dark { [rgb(0x1a2233), rgb(0x2b2a45)] } else { [rgb(0xb9cbe0), rgb(0xd8d3e4)] };
        ui.p.fill_gradient(ui.p.area(), 0.0, &[(0.0, desk[0]), (1.0, desk[1])], true);
        let c = ui.c;
        let r = rect(28.0, 26.0, 372.0, 366.0);
        ui.p.fill(r, 12.0, c.solid);
        ui.p.stroke(r, 12.0, 1.0, c.rim);
        ui.text("Camille", rect(48.0, 40.0, 200.0, 22.0), 14.0, 600, c.text);
        ui.p.fill(rect(28.0, 74.0, 372.0, 1.0), 0.0, c.line);
        let up = if dropped { 0.0 } else { 118.0 };
        ui.p.fill(rect(48.0, 90.0 + up, 214.0, 34.0), 17.0, c.track);
        ui.text("Tu m’envoies la photo du lac ?", rect(62.0, 97.0 + up, 200.0, 20.0), 12.5, 400, c.text);
        ui.p.fill(rect(318.0, 132.0 + up, 62.0, 34.0), 17.0, c.accent);
        ui.center("La voilà", rect(318.0, 132.0 + up, 62.0, 34.0), 12.5, 400, c.on_accent);
        if dropped {
            ui.p.image(photo, rect(216.0, 176.0, 164.0, 110.0), 14.0, 1.0);
        }
        ui.p.stroke(rect(44.0, 344.0, 340.0, 34.0), 17.0, 1.0, c.line);
        ui.text("Écrire à Camille", rect(60.0, 351.0, 200.0, 20.0), 12.5, 400, c.dim);
    };
    gfx.offscreen((SHOT.0 * K) as u32, (SHOT.1 * K) as u32, K, ground).unwrap()
}

/// Some come, one is dragged away, and the others go by themselves.
#[test]
#[ignore = "needs a desktop; writes a film"]
fn film() {
    use windows_numerics::{Vector2, Vector3};
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let (dir, light) = (PathBuf::from(dir), std::env::var_os("SMOOTH_FILM_LIGHT").is_some());
    let theme = if light { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
    let Some(mut s) = Set::new(|c| (c.alerts.downloads_seconds, c.alerts.in_pill, c.look.theme) = (5, false, theme)) else { return };
    s.a.run_for(800);
    let gfx = s.a.gfx.clone();
    let lake = crate::stand::of(r"c:\windows\web\screen\img104.jpg").unwrap();
    let photo = smooth_compose::Bitmap::new(lake.w, lake.h, lake.bgra.clone());
    smooth_platform::image::save_png(&file("lake.png"), &lake).unwrap();
    let mut lake = std::fs::read(file("lake.png")).unwrap();
    // As large as a photo is; nobody reads on after its end.
    lake.resize(3_420_000, 0);
    for (n, dropped) in [("before", false), ("after", true)] {
        std::fs::write(dir.join(format!("{n}.bgra")), ground(&s.a.st, &gfx, &photo, dropped)).unwrap();
    }
    let root = s.a.screens[0].off().unwrap();
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: SHOT.0 * K, Y: SHOT.1 * K }).unwrap();
    stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    let m = &s.a.screens[0].m;
    root.SetOffset(Vector3 { X: (SHOT.0 + BESIDE) * K - m.w as f32, Y: SHOT.1 * K - m.h as f32, Z: 0.0 }).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    let out = std::io::BufWriter::new(std::fs::File::create(dir.join("film.raw")).unwrap());
    let mut f = Film { camera: crate::reel::Camera::new(stage).unwrap(), s, out, last: -100.0, hand: vec![], down: false, cues: vec![] };
    let c = f.corner();
    let on = |x: f32, y: f32| ((c.0 + x * K) as i32, (c.1 + y * K) as i32);
    f.s.a.last = on(470.0, 250.0);
    f.rest(600);
    f.cue("begin");
    f.s.fetch("Lac d’Annecy.png", &lake);
    f.rest(1700);
    f.s.fetch("Billets de train.pdf", &vec![b' '; 248_000]);
    f.rest(900);
    f.s.fetch("Bail.pdf", &vec![b' '; 96_000]);
    f.rest(1700);
    assert_eq!(f.s.names().len(), 3);
    let ids = f.s.a.st.arrivals.shown();
    let parcel = f.s.parcel().unwrap().1;
    f.glide(650, (parcel.0 - 30, parcel.1), 20.0);
    f.rest(900);
    let photo = f.s.at(ids[2], whole);
    f.glide(480, (photo.0 - 60, photo.1 + 6), 0.0);
    f.rest(250);
    let (h, at) = (f.s.a.screens[0].input, f.s.a.last);
    f.down = true;
    win::push(Ev::Press(h, Button::Left, at.0, at.1));
    f.rest(120);
    f.glide(1100, on(214.0, 250.0), 60.0);
    f.rest(260);
    assert!(f.s.a.taking.is_some(), "it is not in the hand");
    f.down = false;
    f.s.a.taken(true);
    f.cue("dropped");
    f.rest(700);
    f.glide(700, on(330.0, 300.0), 0.0);
    assert!(f.s.until(1, |a| a.st.arrivals.shelf.items.len() == 2));
    f.cue("waits");
    let begun = Instant::now();
    while !f.s.names().is_empty() && begun.elapsed() < Duration::from_secs(8) {
        f.rest(50);
    }
    f.cue("gone");
    f.rest(1200);
    f.end(&dir);
}

#[test]
#[ignore = "needs a desktop"]
fn a_tip_over_the_parcel() {
    use smooth_core::tips::Tip;
    let Some(mut s) = Set::new(|_| {}) else { return };
    s.a.st.in_use = Default::default();
    s.a.tips.after(5);
    s.fetch("First.pdf", b"one");
    assert!(s.until(5000, |a| a.st.tip == Some(Tip::Take)), "a moment after it has come");
    s.a.run_for(400);
    assert!(s.a.st.tip_fits.get() && s.a.screens[0].surface(Slot::Arrival(0)).is_some(), "a line over the parcel");
    assert!(s.a.screens[0].arrivals_area().is_none() && s.a.screens[0].arrival_slots().is_empty(), "and nothing to click on");
    assert!(s.until(8000, |a| a.st.tip.is_none()), "it leaves by itself");
    assert!(!s.a.tips.unseen(Tip::Take) && s.until(1500, |a| a.screens[0].surface(Slot::Arrival(0)).is_none()));
    s.a.tips.after(24);
    s.fetch("Second.pdf", b"two");
    assert!(!s.until(2600, |a| a.st.tip.is_some()), "not again on the next day");
}
