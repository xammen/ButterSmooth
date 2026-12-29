// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Films of a panel opening and closing, as the compositor really moves it. The windows are far off
//! the desktop, so nobody sees them. Not part of the checks:
//! `SMOOTH_FILM=<folder> cargo test -p smooth-shell film::film -- --ignored`.
use crate::overlay::{Overlay, Panel, Shown};
use crate::state::*;
use crate::{render, views, win};
use smooth_compose::{Bitmap, Gfx};
use smooth_core::config::{BarStyle, Edge, Island};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::image::{save_png, Pixels};
use smooth_platform::util::{hwnd, Monitor};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "user32")]
extern "system" {
    fn PrintWindow(win: HWND, dc: HDC, flags: u32) -> i32;
}

const W: i32 = 1500;
const H: i32 = 860;
const NOTES: &str = "Notes";
const OTHER: &str = "Calculator";

fn wait(until: Instant) {
    unsafe {
        let mut m = MSG::default();
        loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if Instant::now() >= until {
                return;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    }
}
/// What the window shows right now, without what is behind it.
fn shoot(win: isize) -> Vec<u8> {
    shot(win, W, H)
}
pub fn shot(win: isize, w: i32, h: i32) -> Vec<u8> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let old = SelectObject(dc, b.into());
        assert!(PrintWindow(hwnd(win), dc, 2) != 0);
        let mut out = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        SelectObject(dc, old);
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        out
    }
}
/// Pictures side by side, each only its part `r`.
fn strip(to: &Path, shots: &[Vec<u8>], r: Rect) {
    let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
    let wide = shots.len() * (w + 6);
    let mut out = vec![255u8; wide * h * 4];
    for (i, s) in shots.iter().enumerate() {
        for l in 0..h {
            let (a, b) = (((y + l) * W as usize + x) * 4, (l * wide + i * (w + 6)) * 4);
            out[b..b + w * 4].copy_from_slice(&s[a..a + w * 4]);
        }
    }
    save_png(to, &Pixels { w: wide as u32, h: h as u32, bgra: out }).unwrap();
}

struct Set {
    o: Overlay,
    st: State,
    motion: Motion,
}
impl Set {
    fn new(gfx: &Rc<Gfx>, style: BarStyle, edge: Edge, floating: bool) -> Set {
        Set::at(gfx, style, edge, floating, 1.0, true)
    }
    fn at(gfx: &Rc<Gfx>, style: BarStyle, edge: Edge, floating: bool, scale: f32, dark: bool) -> Set {
        let mut st = render::demo(dark, None, None);
        st.cfg.bar.order = vec![Island::Cpu, Island::Memory, Island::Status, Island::Music, Island::Apps, Island::Disk, Island::Ai];
        (st.cfg.bar.style, st.cfg.bar.edge, st.cfg.bar.floating_panels) = (style, edge, floating);
        if let Ok(way) = std::env::var("SMOOTH_FILM_CONTROLS") {
            st.cfg.look.controls = smooth_core::config::Config::parse(&format!("[look]\ncontrols = \"{way}\"")).look.controls;
        }
        // A window to have a live picture of, as far away as the rest.
        let real = |kind: u32, w: i32, h: i32| unsafe {
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(ex, windows::core::w!("STATIC"), None, WS_POPUP | WINDOW_STYLE(kind), -20000, -18000, w, h, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            smooth_platform::util::id(h)
        };
        // SS_WHITERECT and SS_GRAYRECT
        for (was, id, (kind, w, h)) in [(61, NOTES, (6, 640, 400)), (21, OTHER, (5, 500, 700))] {
            let real = real(kind, w, h);
            st.wins.iter_mut().filter(|w| w.hwnd == was).for_each(|x| (x.hwnd, x.minimized, x.size) = (real, false, (w as f32, h as f32)));
            st.tasks.iter_mut().flat_map(|t| &mut t.windows).filter(|w| **w == was).for_each(|w| *w = real);
            st.owner.insert(real, id.into());
        }
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: W, h: H, scale, primary: false };
        let mut o = Overlay::new(gfx, &st, crate::overlay::Windows::new(&m).unwrap(), false, false).unwrap();
        // Some stripes, so that what is see-through can be told from what is not.
        let px: Vec<u8> = (0..240 * 140i32).flat_map(|i| if (i % 240 + i / 240) / 10 % 2 == 0 { [190, 130, 90, 255] } else { [150, 100, 170, 255] }).collect();
        let calm = std::env::var("SMOOTH_FILM_WALL").is_ok_and(|w| w == "calm");
        let px = if calm { (0..240 * 140i32).flat_map(|i| [(122 - i / 240 / 4) as u8, (92 + i % 240 / 8) as u8, (78 + i % 240 / 4) as u8, 255]).collect() } else { px };
        let wall = Bitmap::new(240, 140, px);
        o.scenery(&wall).unwrap();
        o.restyle(&st, Motion::default(), true, None, Duration::ZERO).unwrap();
        let mut s = Set { o, st, motion: Motion::default() };
        for _ in 0..2 {
            s.go(None);
            for k in s.st.wanted.borrow_mut().drain().collect::<Vec<_>>() {
                let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                s.st.icons.borrow_mut().insert(k, i);
            }
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
        }
        s.rest(900);
        s
    }
    /// Show this panel, or none, from now on.
    fn go(&mut self, w: Option<&What>) -> Instant {
        let panel = w.map(|w| Panel { what: w.clone(), monitor: 1, from: self.icon(w) });
        self.o.refresh(&self.st, self.motion, &Shown { panel, ..Default::default() }, 0).unwrap();
        Instant::now()
    }
    /// Where the bar is asked for it.
    fn icon(&self, w: &What) -> Rect {
        let i = match w {
            What::Widget(i) => *i,
            What::Quick(_) | What::Home => Island::Status,
            What::Windows(_) => Island::Apps,
            _ => Island::Music,
        };
        let r = self.o.island(i).unwrap();
        if i == Island::Apps {
            return rect(r.x + 200.0, r.y, 40.0, r.h);
        }
        r
    }
    fn rest(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            wait((Instant::now() + Duration::from_millis(10)).min(end));
            self.o.tick(Instant::now());
        }
    }
    /// Taking a picture takes a while, so it is played several times, and each time every third moment is taken.
    /// Also says how late the latest one was.
    fn film(&mut self, times: &[u64], first: Option<&What>, steps: &[(u64, Option<&What>)]) -> Vec<Vec<u8>> {
        const ROUNDS: usize = 3;
        let mut out = vec![vec![]; times.len()];
        let mut late = Duration::ZERO;
        for round in 0..ROUNDS {
            self.go(first);
            self.rest(520);
            let start = Instant::now();
            let mut left = steps.iter().peekable();
            for (i, t) in times.iter().enumerate().skip(round).step_by(ROUNDS) {
                while let Some((at, w)) = left.next_if(|s| s.0 <= *t) {
                    self.until(start + Duration::from_millis(*at));
                    self.go(*w);
                }
                let due = start + Duration::from_millis(*t);
                self.until(due);
                late = late.max(due.elapsed());
                out[i] = shoot(self.o.show);
            }
            self.go(None);
            self.rest(420);
        }
        println!("latest picture {late:?} behind");
        out
    }
    /// What closes takes no clicks, comes back as itself, and leaves nothing behind.
    fn behaves(&mut self, w: &What) {
        let on = |s: &Set| s.o.surface(crate::overlay::Slot::Pop).or(s.o.surface(crate::overlay::Slot::Sheet)).is_some_and(|f| f.what == *w);
        self.go(Some(w));
        self.rest(300);
        let floats = on(self);
        let r = [crate::overlay::Slot::Pop, crate::overlay::Slot::Sheet].iter().find_map(|x| self.o.surface(*x)).map(|f| f.rect);
        let live = matches!(w, What::Windows(_));
        assert_eq!(self.o.pictured(), (live as usize, false));
        for _ in 0..3 {
            self.go(None);
            self.rest(50);
            assert_eq!(self.o.pictured(), (live as usize, live));
            if let Some(r) = r {
                assert_eq!(self.o.leaving(), 1);
                assert!(self.o.hit(&self.st, r.cx(), r.y + 20.0).is_none(), "a panel that closes took a click");
            }
            self.go(Some(w));
            assert_eq!(on(self), floats);
            // Islands without room beside an open one leave the same way.
            assert!(!floats || self.o.leaving() == 0);
            self.rest(40);
        }
        self.go(None);
        self.rest(330);
        assert_eq!(self.o.leaving(), 0, "something was left behind");
        assert_eq!(self.o.pictured(), (0, false));
    }
    fn until(&mut self, t: Instant) {
        self.rest(t.saturating_duration_since(Instant::now()).as_millis() as u64);
        wait(t);
    }
}

#[test]
#[ignore]
fn film() {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    let only = std::env::var("SMOOTH_FILM_ONLY").unwrap_or_default();
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let times = [0, 30, 60, 90, 120, 150, 180, 210, 240, 300];
    let panels = [
        ("memory", What::Widget(Island::Memory)),
        ("limits", What::Widget(Island::Ai)),
        ("quick", What::Quick(Quick::Main)),
        ("home", What::Home),
        ("player", What::Player),
        ("windows", What::Windows(NOTES.into())),
    ];
    for (set, style, edge, floating) in [
        ("dock-bottom", BarStyle::Dock, Edge::Bottom, false),
        ("dock-top", BarStyle::Dock, Edge::Top, false),
        ("islands-bottom", BarStyle::Islands, Edge::Bottom, false),
        ("islands-floating", BarStyle::Islands, Edge::Bottom, true),
        ("islands-top", BarStyle::Islands, Edge::Top, false),
    ] {
        if !set.contains(only.split(':').next().unwrap()) {
            continue;
        }
        let mut s = Set::new(&gfx, style, edge, floating);
        let area = |s: &Set, w: &What| {
            let z = views::size(&s.st, &gfx.shared, s.o.ctx, w);
            let from = s.icon(w);
            let (w, h) = ((z.0 + 90.0).min(W as f32), (z.1 + 110.0).min(H as f32));
            let mid = matches!(edge, Edge::Top).then_some(0.0).unwrap_or(H as f32 - h);
            rect((from.cx() - w / 2.0).clamp(0.0, W as f32 - w).round(), mid, w, h)
        };
        for (name, w) in &panels {
            if !name.contains(only.split(':').nth(1).unwrap_or("")) {
                continue;
            }
            let r = area(&s, w);
            // The bars in it take their time.
            let times = if *name == "limits" { [0, 30, 60, 90, 120, 180, 240, 360, 500, 900] } else { times };
            s.behaves(w);
            strip(&dir.join(format!("{set}-{name}-close.png")), &s.film(&times, Some(w), &[(0, None)]), r);
            strip(&dir.join(format!("{set}-{name}-open.png")), &s.film(&times, None, &[(0, Some(w))]), r);
            if *name == "windows" {
                let other = What::Windows(OTHER.into());
                let wide = area(&s, &other);
                let r = if wide.w > r.w { wide } else { r };
                strip(&dir.join(format!("{set}-{name}-next.png")), &s.film(&times, Some(w), &[(0, Some(&other))]), r);
                strip(&dir.join(format!("{set}-{name}-previous.png")), &s.film(&times, Some(&other), &[(0, Some(w))]), r);
            }
            if *name == "memory" {
                strip(&dir.join(format!("{set}-{name}-again.png")), &s.film(&times, Some(w), &[(0, None), (60, Some(w))]), r);
                strip(&dir.join(format!("{set}-{name}-other.png")), &s.film(&times, Some(w), &[(0, None), (60, Some(&What::Widget(Island::Cpu)))]), r);
                strip(&dir.join(format!("{set}-{name}-half.png")), &s.film(&times, None, &[(0, Some(w)), (60, None)]), r);
            }
        }
    }
}

/// The list of batteries while the headphones drop out, the mouse runs low and a controller is switched off.
#[test]
#[ignore]
fn batteries() {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let mut s = Set::new(&gfx, BarStyle::Dock, Edge::Bottom, false);
    s.st.devices = render::demo_batteries();
    let what = What::Quick(Quick::Bluetooth);
    s.go(Some(&what));
    s.rest(700);
    let p = s.o.surface(crate::overlay::Slot::Pop).or(s.o.surface(crate::overlay::Slot::Sheet)).unwrap().rect;
    let r = rect(p.x.round(), p.y.round(), p.w.round(), p.h.round());
    let mut shots = vec![shoot(s.o.show)];
    (s.st.devices[1].connected, s.st.devices[1].battery) = (false, None);
    s.st.devices.pop();
    s.o.refresh(&s.st, s.motion, &Shown { panel: Some(Panel { what: what.clone(), monitor: 1, from: s.icon(&what) }), ..Default::default() }, u32::MAX).unwrap();
    let start = Instant::now();
    for t in [30, 70, 110, 150, 200, 280, 600] {
        s.until(start + Duration::from_millis(t));
        shots.push(shoot(s.o.show));
    }
    strip(&Path::new(&dir).join("batteries.png"), &shots, r);
}

/// The tab of the playlists: what shows at rest, under the pointer and with the keyboard, and what stays of it.
#[test]
#[ignore]
fn playlists() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    use crate::views::topic;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let mut s = Set::new(&gfx, BarStyle::Dock, Edge::Bottom, false);
    let what = render::spotify(&mut s.st, "spotify-playlists").unwrap();
    let all: Vec<_> = crate::views::spotify::shown(&s.st).iter().filter_map(|c| c.list()).collect();
    s.go(Some(&what));
    s.rest(600);
    let slot = [Slot::Pop, Slot::Sheet, Slot::Bar(Island::Music)].into_iter().find(|x| s.o.surface(*x).is_some_and(|f| f.what == what)).unwrap();
    let panel = s.o.surface(slot).unwrap().rect;
    // Each of them has three places: itself, the way to its songs, and its pin.
    let at = |s: &Set, i: usize| s.o.surface(slot).unwrap().page.place(Place::Body(i)).unwrap().offset(panel.x, panel.y);
    let point = |s: &mut Set, p: Option<usize>, keys: bool| {
        let over = p.map(|i| Over::List(all[i / 3].uri.clone()));
        if keys {
            s.st.kept = over
        } else {
            s.st.over = over
        }
        let place = p.map(Place::Body);
        s.o.with(&s.st, s.motion, slot, |cx, f| if keys { f.page.focus(cx, &f.what.clone(), place) } else { f.page.hover(cx, place) });
        let from = s.icon(&what);
        s.o.refresh(&s.st, s.motion, &Shown { panel: Some(Panel { what: what.clone(), monitor: 1, from }), ..Default::default() }, topic::SONGS).unwrap();
    };
    // How much light there is in a place, more or less than in another picture.
    let differs = |a: &[u8], b: &[u8], r: Rect| {
        let r = r.inset(5.0, 5.0);
        let px = (r.y as usize..r.bottom() as usize).flat_map(|y| (r.x as usize..r.right() as usize).map(move |x| (y * W as usize + x) * 4));
        px.filter(|i| a[*i..*i + 3].iter().zip(&b[*i..*i + 3]).any(|(a, b)| a.abs_diff(*b) > 24)).count()
    };
    let (door, pin) = (at(&s, 13), at(&s, 14));
    let mut film = vec![shoot(s.o.show)];
    let mut later = |s: &mut Set, ms: u64| {
        s.rest(ms);
        film.push(shoot(s.o.show));
        film.last().unwrap().clone()
    };
    let rest = later(&mut s, 0);
    point(&mut s, Some(12), false);
    later(&mut s, 30);
    let over = later(&mut s, 250);
    assert!(differs(&rest, &over, door) > 4 && differs(&rest, &over, pin) > 4, "both buttons are there");
    point(&mut s, Some(14), false);
    later(&mut s, 250);
    // Pinned while the pointer is on it: it never goes away meanwhile.
    s.st.cfg.music.toggle_pin(&all[4]);
    point(&mut s, Some(14), false);
    let now = later(&mut s, 0);
    assert!(differs(&rest, &now, pin) > 4, "the pin does not blink");
    later(&mut s, 200);
    point(&mut s, None, false);
    later(&mut s, 30);
    let left = later(&mut s, 250);
    assert!(differs(&rest, &left, pin) > 4 && differs(&rest, &left, door) == 0, "the pin stays, the other goes");
    // Now the keyboard, on another one.
    let other = (at(&s, 16), at(&s, 17));
    point(&mut s, Some(15), true);
    let keys = later(&mut s, 250);
    assert!(differs(&rest, &keys, other.0) > 4 && differs(&rest, &keys, other.1) > 4);
    point(&mut s, None, true);
    let end = later(&mut s, 250);
    assert_eq!(differs(&rest, &end, other.0) + differs(&rest, &end, other.1), 0);
    strip(&Path::new(&dir).join("playlists.png"), &film[1..], rect(panel.x, panel.y + 130.0, panel.w, 330.0));
}

/// The mark of Start as it really moves, in every way it can: pointed at, held down, opening, closing, turning round halfway,
/// again and again, without motion, and by chance. Whatever is seen has to be one of its pictures, pixel for pixel, and
/// nothing beside it may change.
#[test]
#[ignore = "needs a desktop; writes films"]
fn start_mark() {
    use crate::overlay::Slot;
    use crate::surface::{Place, Poke};
    use crate::views::bar::START;
    use smooth_core::butter::{room, Strip};
    use smooth_core::config::StartMotion as Way;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    /// The panel throws a shadow on the bar.
    const SHADE: u8 = 18;
    let sets = [
        ("100", BarStyle::Dock, Edge::Bottom, 1.0, true, false),
        ("100-light", BarStyle::Dock, Edge::Bottom, 1.0, false, false),
        ("125", BarStyle::Dock, Edge::Top, 1.25, true, true),
        ("150", BarStyle::Dock, Edge::Bottom, 1.5, true, true),
        ("150-islands", BarStyle::Islands, Edge::Bottom, 1.5, false, true),
        ("200-islands-top", BarStyle::Islands, Edge::Top, 2.0, true, false),
        // Joined with the clock it is a widget of its own.
        ("100-joined", BarStyle::Dock, Edge::Bottom, 1.0, true, true),
        ("150-joined-islands", BarStyle::Islands, Edge::Bottom, 1.5, true, true),
    ];
    let only = std::env::var("SMOOTH_FILM_ONLY").unwrap_or_default();
    for (set, style, edge, scale, dark, magnify) in sets.into_iter().filter(|s| only.is_empty() || s.0 == only) {
        let mut s = Set::at(&gfx, style, edge, false, scale, dark);
        s.st.cfg.bar.magnify = magnify;
        s.st.cfg.search.button = Way::Random;
        let joined = set.contains("joined");
        if joined {
            s.st.cfg.bar.join(Island::Start, Island::Status, false);
        }
        let slot = Slot::Bar(if joined { Island::Start } else { Island::Apps });
        s.o.restyle(&s.st, Motion::default(), true, None, Duration::ZERO).unwrap();
        s.go(None);
        s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
        s.rest(700);
        let (at, mark, place) = {
            let f = s.o.surface(slot).unwrap();
            let i = f.page.out.spots.iter().position(|s| s.pic.as_deref() == Some(START)).unwrap();
            let r = f.page.out.sprites.iter().find(|s| s.key == START).unwrap().r;
            (Place::Chrome(i), (crate::surface::px(r, scale), crate::surface::px(f.rect, scale)), f.page.place(Place::Chrome(i)).unwrap().offset(f.rect.x, f.rect.y))
        };
        let mark = mark.0.offset(mark.1.x, mark.1.y);
        // What is painted there, of a picture as large as the block with the room around it.
        let block = |s: &Set| {
            let (strip, k) = s.o.surface(slot).unwrap().page.block().pictures();
            assert_eq!(k, 1);
            let side = strip.n + 2 * room(strip.n);
            let to = |v: f32| (v + (mark.w - side as f32).div_euclid(2.0)) as i32;
            (strip.clone(), side, to(mark.x), to(mark.y))
        };
        let quiet = shoot(s.o.show);
        let px = |shot: &[u8], x: i32, y: i32| -> [u8; 3] { std::array::from_fn(|c| shot[((y * W + x) * 4) as usize + c]) };
        // The colours of the letters, as they come out of the camera at rest.
        let (rest, side, x0, y0) = block(&s);
        let inside = |x: i32, y: i32| (0..W).contains(&(x0 + x)) && (0..H).contains(&(y0 + y));
        let known: std::collections::HashMap<u8, [u8; 3]> = (0..side * side)
            .map(|i| (i % side, i / side))
            .filter(|(x, y)| rest.frames[0].at(*x, *y) != b'.' && inside(*x, *y))
            .map(|(x, y)| (rest.frames[0].at(x, y), px(&quiet, x0 + x, y0 + y)))
            .collect();
        assert!(known.len() >= 10, "{set}: {} tones", known.len());
        // How many pixels of a picture are not what they should be. Letters that are not in the block at rest are only
        // asked to be there.
        let wrong = |shot: &[u8], g: &smooth_core::butter::Grid| {
            let all = (0..side * side).map(|i| (i % side, i / side)).filter(|(x, y)| inside(*x, *y));
            all.filter(|(x, y)| {
                let (c, is, was) = (g.at(*x, *y), px(shot, x0 + x, y0 + y), px(&quiet, x0 + x, y0 + y));
                match known.get(&c) {
                    Some(k) => is.iter().zip(k).any(|(a, b)| a.abs_diff(*b) > SHADE),
                    None if c == b'.' => rest.frames[0].at(*x, *y) == b'.' && is.iter().zip(was).any(|(a, b)| a.abs_diff(b) > SHADE),
                    None => false,
                }
            })
            .count()
        };
        // Everything of the bar beside it, from the next icon on.
        let beside = |shot: &[u8]| -> Vec<[u8; 3]> {
            let from = ((place.right() + 6.0) * scale) as i32;
            (y0.max(0)..(y0 + side).min(H)).flat_map(|y| (from..from + (110.0 * scale) as i32).map(move |x| (x, y))).map(|(x, y)| px(shot, x, y)).collect()
        };
        let calm = beside(&quiet);
        let which = |s: &Set, shot: &[u8]| -> Vec<usize> {
            let (strip, ..) = block(s);
            (0..strip.frames.len()).filter(|i| wrong(shot, &strip.frames[*i]) == 0).collect()
        };
        let see = |s: &Set, what: &str| -> Vec<u8> {
            let shot = shoot(s.o.show);
            let is = beside(&shot);
            let far = is.iter().zip(&calm).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > SHADE)).count();
            if far > 0 {
                strip(&dir.join("start-wrong.png"), &[quiet.clone(), shot], rect((mark.x - 20.0).max(0.0), mark.y - 9.0 * scale, 200.0 * scale, mark.h + 18.0));
                panic!("{set} {what}: {far} pixels beside it have changed");
            }
            shot
        };
        let point = |s: &mut Set, p: Option<Place>| s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, p));
        let poke = |s: &mut Set, p: Poke| s.o.with(&s.st, s.motion, slot, |cx, f| f.page.poke(cx, START, p));
        let around = rect(mark.x - 10.0 * scale, mark.y - 9.0 * scale, mark.w + 20.0 * scale, mark.h + 18.0 * scale);
        let around = rect(around.x.round(), around.y.round().max(0.0), around.w.round(), around.h.round());
        let around = rect(around.x, around.y, around.w, around.h.min(H as f32 - around.y));
        assert!(which(&s, &quiet).contains(&Strip::REST), "{set}: not sharp at rest");
        for way in Way::ALL.iter().copied().filter(|w| *w != Way::Random) {
            s.st.cfg.search.button = way;
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            s.rest(60);
            let name = format!("{set} {way:?}");
            let mut film = vec![see(&s, &name)];
            let is = |s: &Set, shot: &[u8], i: usize, what: &str| {
                let n = wrong(shot, &block(s).0.frames[i]);
                assert!(n == 0, "{name}: {what}: {n} pixels are not what they should be");
            };
            // Follow it until it stands still. Each picture has to be one of its own, and they come in their order.
            let follow = |s: &mut Set, film: &mut Vec<Vec<u8>>, order: Vec<usize>, end: usize, what: &str| {
                let (from, mut last, mut seen) = (Instant::now(), 0, std::collections::HashSet::new());
                while from.elapsed() < Duration::from_millis(520) {
                    s.rest(4);
                    let shot = see(s, &name);
                    let is = which(s, &shot);
                    let next = (last..=order.len()).find(|i| is.contains(order.get(*i).unwrap_or(&end)));
                    if next.is_none() {
                        strip(&dir.join("start-wrong.png"), &[quiet.clone(), shot.clone()], around);
                    }
                    last = next.unwrap_or_else(|| panic!("{name}: {what}: after {:?} there is {is:?}, not one of {:?} {end}", from.elapsed(), &order[last..]));
                    seen.insert(last);
                    film.push(shot);
                }
                assert!(last == order.len(), "{name}: {what}: it does not come to an end");
                seen.len()
            };
            let order = |s: &Set, open: bool, now: Option<usize>| block(s).0.from(open, now).iter().map(|f| f.1).collect::<Vec<_>>();
            point(&mut s, Some(at));
            s.rest(300);
            film.push(see(&s, &name));
            is(&s, film.last().unwrap(), Strip::OVER, "pointed at");
            poke(&mut s, Poke::Down);
            s.rest(40);
            film.push(see(&s, &name));
            let first = order(&s, true, None)[0];
            is(&s, film.last().unwrap(), first, "held down");
            poke(&mut s, Poke::Up);
            s.go(Some(&What::Start));
            let all = order(&s, true, None);
            let seen = follow(&mut s, &mut film, all, Strip::HELD, "it opens");
            assert!(seen >= 5, "{name}: only {seen} pictures of it opening");
            point(&mut s, None);
            s.go(None);
            let all = order(&s, false, None);
            follow(&mut s, &mut film, all, Strip::REST, "it closes");
            strip(&dir.join(format!("start-{set}-{way:?}.png").to_lowercase()), &film.iter().step_by(2).cloned().collect::<Vec<_>>(), around);
            // Round halfway: on from what is there.
            let mut film = vec![];
            for (open, wait) in [(true, 110), (false, 70)] {
                s.go((!open).then_some(&What::Start));
                s.rest(450);
                let from = Instant::now();
                s.go(open.then_some(&What::Start));
                s.until(from + Duration::from_millis(wait));
                assert!(s.o.surface(slot).unwrap().page.block().moving());
                s.go((!open).then_some(&What::Start));
                let all = s.o.surface(slot).unwrap().page.block().turns_left();
                follow(&mut s, &mut film, all, if open { Strip::REST } else { Strip::HELD }, "it turns round");
            }
            s.go(None);
            strip(&dir.join(format!("start-{set}-{way:?}-half.png").to_lowercase()), &film.iter().step_by(3).cloned().collect::<Vec<_>>(), around);
            // Again and again: nothing is left to be done afterwards.
            for i in 0..10 {
                s.go((i % 2 == 0).then_some(&What::Start));
                s.rest(35);
            }
            s.rest(260);
            assert!(!s.o.surface(slot).unwrap().page.block().moving());
            is(&s, &see(&s, &name), Strip::REST, "after opening it many times");
            s.motion.reduced = true;
            s.go(Some(&What::Start));
            s.rest(35);
            is(&s, &see(&s, &name), Strip::HELD, "without motion");
            // New colours or a new language while it is open: it does not begin again.
            s.motion.reduced = false;
            s.o.restyle(&s.st, s.motion, true, None, Duration::ZERO).unwrap();
            s.go(Some(&What::Start));
            s.rest(35);
            is(&s, &see(&s, &name), Strip::HELD, "painted again while it is open");
            s.motion.reduced = true;
            s.go(None);
            s.rest(35);
            is(&s, &see(&s, &name), Strip::REST, "without motion");
            s.motion.reduced = false;
        }
        // By chance: never the same again at once, and it closes as it has opened.
        s.st.cfg.search.button = Way::Random;
        s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
        s.motion.reduced = true;
        let mut all = vec![];
        for _ in 0..24 {
            s.go(Some(&What::Start));
            let way = s.o.surface(slot).unwrap().page.block().way;
            s.go(None);
            assert_eq!(s.o.surface(slot).unwrap().page.block().way, way);
            assert_ne!(all.last(), Some(&way));
            all.push(way);
        }
        s.rest(35);
        assert!(which(&s, &see(&s, "by chance")).contains(&Strip::REST));
        assert!(Way::ALL.iter().filter(|w| all.contains(w)).count() >= 4, "{all:?}");
    }
}

/// The same for showing it to somebody: every picture there is of the bar around Start while the pointer comes, Start opens
/// and closes again, each with the moment it was first seen. `docs/identity/start-motion/built.mjs` makes films of them.
#[test]
#[ignore = "needs a desktop; writes films"]
fn start_shown() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    use crate::views::bar::START;
    use smooth_core::config::StartMotion as Way;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir).join("shown");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    for (scale, dark) in [(1.0, true), (1.0, false), (1.5, true), (1.5, false)] {
        let mut s = Set::at(&gfx, BarStyle::Dock, Edge::Bottom, false, scale, dark);
        s.st.cfg.bar.magnify = false;
        let slot = Slot::Bar(Island::Apps);
        let (at, r) = {
            let f = s.o.surface(slot).unwrap();
            let i = f.page.out.spots.iter().position(|s| s.pic.as_deref() == Some(START)).unwrap();
            (Place::Chrome(i), f.page.place(Place::Chrome(i)).unwrap().offset(f.rect.x, f.rect.y))
        };
        let r = rect(((r.x - 12.0) * scale).round(), ((r.cy() - 21.0) * scale).round(), (170.0 * scale).round(), (42.0 * scale).round());
        let r = rect(r.x, r.y, r.w, r.h.min(H as f32 - r.y));
        for way in Way::ALL.iter().copied().filter(|w| *w != Way::Random && (dark || *w == Way::Melt)) {
            s.st.cfg.search.button = way;
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            s.rest(300);
            let (from, mut last) = (Instant::now(), vec![]);
            let cues = [(400, 0), (900, 1), (2100, 2), (3000, 3)];
            for (end, what) in cues {
                while from.elapsed().as_millis() < end {
                    s.rest(3);
                    let ms = from.elapsed().as_millis();
                    let shot = shoot(s.o.show);
                    let part: Vec<u8> = (r.y as usize..r.bottom() as usize).flat_map(|y| shot[(y * W as usize + r.x as usize) * 4..][..r.w as usize * 4].to_vec()).collect();
                    if part != last {
                        let name = format!("{way:?}-{}-{}-{ms:04}.png", (scale * 100.0) as u32, if dark { "dark" } else { "light" }).to_lowercase();
                        save_png(&dir.join(name), &Pixels { w: r.w as u32, h: r.h as u32, bgra: part.clone() }).unwrap();
                        last = part;
                    }
                }
                if what < 3 {
                    if what > 0 {
                        s.go((what == 1).then_some(&What::Start));
                    }
                    s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, (what < 2).then_some(at)));
                }
            }
        }
    }
}

/// As large as it gets under the pointer, open, beside an icon that grows too: on every edge, with small and large icons. One
/// strip for each bar, with the five ways side by side.
#[test]
#[ignore = "needs a desktop; writes films"]
fn start_grown() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    use crate::views::bar::START;
    use smooth_core::config::StartMotion as Way;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    for (style, edge) in [(BarStyle::Dock, Edge::Bottom), (BarStyle::Dock, Edge::Top), (BarStyle::Islands, Edge::Bottom), (BarStyle::Islands, Edge::Top)] {
        let mut s = Set::at(&gfx, style, edge, false, 1.0, true);
        for icon in [16.0, 32.0] {
            (s.st.cfg.bar.magnify, s.st.cfg.bar.icon_size) = (true, icon);
            s.o.restyle(&s.st, s.motion, true, None, Duration::ZERO).unwrap();
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            s.rest(400);
            let slot = Slot::Bar(Island::Apps);
            let f = s.o.surface(slot).unwrap();
            let i = f.page.out.spots.iter().position(|s| s.pic.as_deref() == Some(START)).unwrap();
            let r = f.page.place(Place::Chrome(i)).unwrap().offset(f.rect.x, f.rect.y);
            let mut film = vec![];
            for way in Way::ALL.iter().copied().filter(|w| *w != Way::Random) {
                s.st.cfg.search.button = way;
                s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
                s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, Some(Place::Chrome(i))));
                // Where both are large.
                s.o.magnify(Some(r.right() - 4.0), s.motion);
                s.rest(250);
                s.go(Some(&What::Start));
                s.rest(140);
                film.push(shoot(s.o.show));
                s.rest(400);
                film.push(shoot(s.o.show));
                s.go(None);
                s.o.magnify(None, s.motion);
                s.rest(250);
            }
            let y = if edge == Edge::Top { 0.0 } else { H as f32 - 70.0 };
            strip(&dir.join(format!("start-grown-{style:?}-{edge:?}-{icon}.png").to_lowercase()), &film, rect((r.x - 14.0).round(), y, 110.0, 70.0));
        }
    }
}

/// The tiles in the settings: each shows what it does when the pointer or the keyboard comes to it, or when it is chosen,
/// and is still otherwise. Only that one moves.
#[test]
#[ignore = "needs a desktop; writes films"]
fn start_tiles() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    use smooth_core::config::StartMotion as Way;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    smooth_core::i18n::set_language("fr");
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let what = What::Settings(Page::Search);
    for dark in [true, false] {
        let mut s = Set::at(&gfx, BarStyle::Dock, Edge::Bottom, false, 1.0, dark);
        s.go(Some(&What::Settings(Page::General)));
        s.rest(500);
        let slot = [Slot::Pop, Slot::Sheet].into_iter().find(|x| s.o.surface(*x).is_some_and(|f| matches!(f.what, What::Settings(_)))).unwrap();
        // From another page: they come with the rest of it.
        let mut film = vec![];
        s.go(Some(&what));
        for ms in [40, 60, 80, 420] {
            s.rest(ms);
            film.push(shoot(s.o.show));
        }
        let f = s.o.surface(slot).unwrap();
        let tiles: Vec<_> = f
            .page
            .order()
            .into_iter()
            .filter_map(|p| {
                let x = f.page.spot(p)?;
                let mine = matches!(p, Place::Body(_)) && x.detail == smooth_core::i18n::tr("Animation of the Start button");
                mine.then(|| (p, f.page.place(p).unwrap().offset(f.rect.x, f.rect.y)))
            })
            .collect();
        assert_eq!(tiles.len(), Way::ALL.len());
        let all = rect(tiles[0].1.x - 14.0, tiles[0].1.y - 46.0, tiles[5].1.right() - tiles[0].1.x + 28.0, tiles[0].1.h + 62.0);
        let all = rect(all.x.round(), all.y.round(), all.w.round(), all.h.round());
        let name = if dark { "dark" } else { "light" };
        strip(&dir.join(format!("tiles-{name}-page.png")), &film, all);
        let differs = |a: &[u8], b: &[u8], i: usize| {
            let r = tiles[i].1.inset(4.0, 3.0);
            let px = (r.y as usize..(r.y + 52.0) as usize).flat_map(|y| (r.x as usize..r.right() as usize).map(move |x| (y * W as usize + x) * 4));
            px.filter(|i| a[*i..*i + 3].iter().zip(&b[*i..*i + 3]).any(|(a, b)| a.abs_diff(*b) > 40)).count()
        };
        let quiet = shoot(s.o.show);
        for (i, a) in Way::ALL.iter().enumerate() {
            for j in 0..i {
                // Laid over each other the two must not be the same picture.
                let (r, q) = (tiles[i].1, tiles[j].1);
                let n = (4..52).flat_map(|y| (4..r.w as i32 - 4).map(move |x| (x, y))).filter(|(x, y)| {
                    let at = |r: Rect| ((r.y as i32 + y) * W + r.x.round() as i32 + x) as usize * 4;
                    quiet[at(r)..at(r) + 3].iter().zip(&quiet[at(q)..at(q) + 3]).any(|(a, b)| a.abs_diff(*b) > 60)
                });
                assert!(n.count() > 25, "{name}: {a:?} looks like {:?}", Way::ALL[j]);
            }
        }
        let still = |s: &mut Set| {
            s.rest(300);
            let a = shoot(s.o.show);
            s.rest(120);
            let b = shoot(s.o.show);
            assert!((0..6).all(|i| differs(&a, &b, i) == 0), "{name}: something moves by itself");
            b
        };
        still(&mut s);
        let mut film = vec![];
        for (i, tile) in tiles.iter().enumerate() {
            let moved = |s: &mut Set, film: &mut Vec<Vec<u8>>, times: usize| {
                let mut most = 0;
                for _ in 0..times {
                    s.rest(25);
                    let shot = shoot(s.o.show);
                    most = most.max(differs(&quiet, &shot, i));
                    assert!((0..6).filter(|j| *j != i).all(|j| differs(&quiet, &shot, j) == 0), "{name}: another one than {:?} moves", Way::ALL[i]);
                    film.push(shot);
                }
                most
            };
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, Some(tile.0)));
            assert!(moved(&mut s, &mut film, 24) > 40, "{name}: {:?} does not answer the pointer", Way::ALL[i]);
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, None));
            s.rest(500);
            if i % 2 == 0 {
                s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), Some(tile.0)));
                assert!(moved(&mut s, &mut vec![], 24) > 40, "{name}: {:?} does not answer the keyboard", Way::ALL[i]);
                s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), None));
                s.rest(500);
            }
            assert_eq!(differs(&quiet, &still(&mut s), i), 0, "{name}: {:?} is not as it was", Way::ALL[i]);
        }
        strip(&dir.join(format!("tiles-{name}.png")), &film.iter().step_by(6).cloned().collect::<Vec<_>>(), all);
        // Chosen: the light goes there, and it shows what it does although nobody points at it.
        let act = match &s.o.surface(slot).unwrap().page.spot(tiles[4].0).unwrap().act {
            Act::Set(f) => f.clone(),
            _ => panic!("a tile without a choice"),
        };
        act(&mut s.st.cfg);
        assert_eq!(s.st.cfg.search.button, Way::Curl);
        let from = s.icon(&what);
        s.o.refresh(&s.st, s.motion, &Shown { panel: Some(Panel { what: what.clone(), monitor: 1, from }), ..Default::default() }, u32::MAX).unwrap();
        s.rest(200);
        let on = shoot(s.o.show);
        assert!(differs(&quiet, &on, 4) > 40, "{name}: chosen, it does not show itself");
        s.rest(400);
        let on = still(&mut s);
        strip(&dir.join(format!("tiles-{name}-chosen.png")), &[quiet.clone(), on], all);
        // Without motion it is a picture.
        s.motion.reduced = true;
        s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, Some(tiles[1].0)));
        s.rest(60);
        assert_eq!(differs(&quiet, &shoot(s.o.show), 1), 0, "{name}: it moves without motion");
    }
}

/// How an app in the bar answers the pointer: at rest, under it, from one to its neighbour and back halfway, pressed, and
/// with the keyboard. There is nothing behind the icon, and between two of them nothing changes.
#[test]
#[ignore = "needs a desktop; writes films"]
fn pointed_apps() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    const K: f32 = 1.5;
    for (style, magnify, dark) in
        [(BarStyle::Dock, true, true), (BarStyle::Dock, false, true), (BarStyle::Dock, true, false), (BarStyle::Dock, false, false), (BarStyle::Islands, true, true), (BarStyle::Islands, false, true)]
    {
        let mut s = Set::at(&gfx, style, Edge::Bottom, false, K, dark);
        s.st.cfg.bar.magnify = magnify;
        s.o.restyle(&s.st, Motion::default(), true, None, Duration::ZERO).unwrap();
        s.go(None);
        s.rest(600);
        let name = format!("{style:?}-{}-{}", if magnify { "grows" } else { "still" }, if dark { "dark" } else { "light" }).to_lowercase();
        let slot = Slot::Bar(Island::Apps);
        let at = |s: &Set, i: usize| {
            let f = s.o.surface(slot).unwrap();
            f.page.place(Place::Chrome(i)).unwrap().offset(f.rect.x, f.rect.y)
        };
        let point = |s: &mut Set, i: Option<usize>| {
            let x = i.map(|i| at(s, i).cx());
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, i.map(Place::Chrome)));
            s.o.magnify(x, s.motion);
        };
        let r = s.o.island(Island::Apps).unwrap();
        let r = rect((r.x * K).round(), ((r.y - 14.0) * K).round(), (at(&s, 4).right() - r.x).ceil() * K, H as f32 - ((r.y - 14.0) * K).round());
        let r = rect(r.x, r.y, r.w.round(), r.h);
        let mut film = vec![shoot(s.o.show)];
        point(&mut s, Some(2));
        for ms in [30, 50, 300] {
            s.rest(ms);
            film.push(shoot(s.o.show));
        }
        strip(&dir.join(format!("bar-{name}.png")), &film, r);
        let place = at(&s, 2);
        let px = |f: &[u8], x: f32, y: f32| -> [u8; 3] { std::array::from_fn(|c| f[((y * K) as usize * W as usize + (x * K) as usize) * 4 + c]) };
        let last = film.last().unwrap();
        for y in [place.y + 3.0, place.cy(), place.bottom() - 3.0] {
            for x in [place.x + 1.0, place.right() - 1.0] {
                assert_eq!(px(&film[0], x, y), px(last, x, y), "{name}: something lies behind the icon");
            }
        }
        assert!(film[0] != *last, "{name}: the icon does not answer");
        // To the neighbour, and back before it is there.
        let mut film = vec![];
        for i in [3, 2] {
            point(&mut s, Some(i));
            for ms in [16, 30, 30] {
                s.rest(ms);
                film.push(shoot(s.o.show));
            }
        }
        strip(&dir.join(format!("bar-{name}-next.png")), &film, r);
        let mut film = vec![];
        for i in [Some(0), None] {
            point(&mut s, i);
            s.rest(400);
            film.push(shoot(s.o.show));
        }
        point(&mut s, Some(2));
        s.rest(300);
        let icon = at(&s, 2);
        let (key, f) = (s.o.surface(slot).unwrap().page.spot(Place::Chrome(2)).unwrap().pic.clone().unwrap(), s.o.surface(slot).unwrap().rect);
        s.o.with(&s.st, s.motion, slot, |cx, x| {
            x.page.press(cx, Place::Chrome(2), Some((icon.cx() - f.x, icon.cy() - f.y)))?;
            x.page.poke(cx, &key, crate::surface::Poke::Down)
        });
        s.rest(60);
        film.push(shoot(s.o.show));
        s.o.with(&s.st, s.motion, slot, |cx, x| {
            x.page.press(cx, Place::Chrome(2), None)?;
            x.page.poke(cx, &key, crate::surface::Poke::Up)
        });
        point(&mut s, None);
        s.rest(700);
        s.o.with(&s.st, s.motion, slot, |cx, x| x.page.focus(cx, &x.what.clone(), Some(Place::Chrome(2))));
        s.rest(200);
        film.push(shoot(s.o.show));
        strip(&dir.join(format!("bar-{name}-more.png")), &film, r);
    }
}
/// The same for the tiles of Start, and for two of them that are not next to each other.
#[test]
#[ignore = "needs a desktop; writes films"]
fn pointed_tiles() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    const K: f32 = 1.5;
    for dark in [true, false] {
        let mut s = Set::at(&gfx, BarStyle::Dock, Edge::Bottom, false, K, dark);
        s.go(Some(&What::Start));
        s.rest(700);
        let slot = [Slot::Pop, Slot::Sheet].into_iter().find(|x| s.o.surface(*x).is_some_and(|f| f.what == What::Start)).unwrap();
        let f = s.o.surface(slot).unwrap().rect;
        let at = |s: &Set, i: usize| s.o.surface(slot).unwrap().page.place(Place::Body(i)).unwrap().offset(f.x, f.y);
        let (a, b) = (at(&s, 0), at(&s, 2));
        let r = rect(((a.x - 24.0) * K).round(), ((a.y - 34.0) * K).round(), ((b.right() - a.x + 34.0) * K).round(), ((a.h + 50.0) * K).round());
        let point = |s: &mut Set, i: Option<usize>| s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, i.map(Place::Body)));
        let mut film = vec![shoot(s.o.show)];
        point(&mut s, Some(1));
        s.rest(300);
        film.push(shoot(s.o.show));
        point(&mut s, Some(2));
        for ms in [30, 50] {
            s.rest(ms);
            film.push(shoot(s.o.show));
        }
        point(&mut s, None);
        s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), Some(Place::Body(1))));
        s.rest(300);
        film.push(shoot(s.o.show));
        // Past the one between them: it goes out here and comes on there, and crosses nothing.
        s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), None));
        point(&mut s, Some(0));
        s.rest(300);
        point(&mut s, Some(2));
        let px = |f: &[u8], i: usize| -> [u8; 3] {
            let r = at(&s, i);
            let at = ((r.y + 5.0) * K) as usize * W as usize + (r.cx() * K) as usize;
            std::array::from_fn(|c| f[at * 4 + c])
        };
        let far: Vec<_> = [25, 25, 25, 250]
            .into_iter()
            .map(|ms| {
                wait(Instant::now() + Duration::from_millis(ms));
                shoot(s.o.show)
            })
            .collect();
        assert!(far.iter().all(|f| px(f, 1) == px(&film[0], 1)), "it crossed the one between");
        let end = far.last().unwrap();
        assert!(px(end, 0) == px(&film[0], 0) && px(end, 2) != px(&film[0], 2), "it is not where the pointer is");
        strip(&dir.join(format!("start-tiles-{}.png", if dark { "dark" } else { "light" })), &film, r);
    }
}
/// What the same light looks like in other places: a widget in the dock, signs without a shape of their own, a line of words.
/// One strip for each theme, every place at rest, pointed at and with the keyboard.
#[test]
#[ignore = "needs a desktop; writes films"]
fn pointed_elsewhere() {
    use crate::overlay::Slot;
    use smooth_core::i18n::tr;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    const K: f32 = 1.5;
    for dark in [true, false] {
        let mut s = Set::at(&gfx, BarStyle::Dock, Edge::Bottom, true, K, dark);
        for (name, what, label) in [
            ("widget", None, tr("Memory")),
            ("start-power", Some(What::Start), tr("Power")),
            ("start-name", Some(What::Start), tr("Account settings")),
            ("quick-power", Some(What::Quick(Quick::Main)), tr("Power")),
            ("month", Some(What::Home), tr("Next month")),
        ] {
            s.go(what.as_ref());
            s.rest(600);
            let slot = match &what {
                None => Slot::Bar(Island::Memory),
                Some(w) => [Slot::Pop, Slot::Sheet].into_iter().find(|x| s.o.surface(*x).is_some_and(|f| f.what == *w)).unwrap(),
            };
            let page = &s.o.surface(slot).unwrap().page;
            let place = page.order().into_iter().find(|p| page.spot(*p).is_some_and(|x| x.label == label)).unwrap_or_else(|| panic!("no {label}"));
            let at = s.o.spot(slot, place).unwrap().1;
            let r = at.inset(-14.0, -10.0);
            let r = rect((r.x * K).round().max(0.0), (r.y * K).round(), (r.w * K).round(), (r.h * K).round());
            let r = rect(r.x, r.y, r.w, r.h.min(H as f32 - r.y));
            let mut film = vec![shoot(s.o.show)];
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, Some(place)));
            s.rest(300);
            film.push(shoot(s.o.show));
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, None));
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), Some(place)));
            s.rest(300);
            film.push(shoot(s.o.show));
            s.o.with(&s.st, s.motion, slot, |cx, f| f.page.focus(cx, &f.what.clone(), None));
            strip(&dir.join(format!("{name}-{}.png", if dark { "dark" } else { "light" })), &film, r);
        }
    }
}
/// The widgets of the bar at rest, pointed at, and with their panel open: nothing lies behind them at rest, and the same tile
/// in both other cases. `SMOOTH_FILM_K` is the scale, `SMOOTH_FILM_ONLY` a part of a name.
#[test]
#[ignore = "needs a desktop; writes films"]
fn pointed_widgets() {
    use crate::overlay::Slot;
    use crate::surface::Place;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let k: f32 = std::env::var("SMOOTH_FILM_K").ok().and_then(|k| k.parse().ok()).unwrap_or(1.0);
    let only = std::env::var("SMOOTH_FILM_ONLY").unwrap_or_default();
    for (how, style, edge, docked) in
        [("edge", BarStyle::Dock, Edge::Bottom, true), ("dock", BarStyle::Dock, Edge::Bottom, false), ("top", BarStyle::Dock, Edge::Top, false), ("islands", BarStyle::Islands, Edge::Bottom, false)]
    {
        for dark in [true, false] {
            let name = format!("{how}-{}", if dark { "dark" } else { "light" });
            if !name.contains(&only) {
                continue;
            }
            // Otherwise a panel is the island itself, only larger.
            let mut s = Set::at(&gfx, style, edge, style == BarStyle::Islands, k, dark);
            s.st.cfg.bar.order = vec![Island::Music, Island::Status, Island::Apps, Island::Ai, Island::System];
            s.st.cfg.bar.join(Island::Status, Island::Start, true);
            s.st.cfg.bar.resize(Island::Ai, smooth_core::config::Width::Compact);
            (s.st.weather, s.st.battery, s.st.code, s.st.timer) = (None, None, None, None);
            s.st.seen = s.st.notes.iter().map(|n| n.id).collect();
            s.st.events.clear();
            s.st.in_use.microphone = vec!["Teams".into()];
            s.st.net.wireless = false;
            s.o.join_edge(docked);
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            s.rest(900);
            let (first, last) = (s.o.island(Island::Music).unwrap(), s.o.island(Island::System).unwrap());
            let (from, to) = (((first.x - 20.0) * k).max(0.0).round(), ((last.right() + 20.0) * k).min(W as f32).round());
            let h = (62.0 * k).round();
            let r = rect(from, if edge == Edge::Top { 0.0 } else { H as f32 - h }, to - from, h);
            let mut film = vec![shoot(s.o.show)];
            // Just inside the tile of the first place in a widget, above what is in it.
            let glow = |s: &Set, f: &[u8], i: Island| -> [u8; 3] {
                let b = s.o.surface(Slot::Bar(i)).unwrap();
                let r = b.page.place(Place::Chrome(0)).unwrap().offset(b.rect.x, b.rect.y);
                let (x, y) = ((r.cx() * k) as usize, ((b.rect.cy() - 15.5) * k) as usize);
                std::array::from_fn(|c| f[(y * W as usize + x) * 4 + c])
            };
            let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 2);
            if style == BarStyle::Dock {
                let c = s.st.pal.solid;
                for i in [Island::Status, Island::System, Island::Ai] {
                    let is = glow(&s, &film[0], i);
                    assert!(near(is, [c.b, c.g, c.r].map(|v| (v * 255.0).round() as u8)), "{name}: something lies behind {i:?}: {is:?}");
                }
            }
            for i in [Island::Status, Island::System, Island::Ai, Island::Music] {
                let slot = Slot::Bar(i);
                s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, Some(Place::Chrome(0))));
                s.rest(500);
                film.push(shoot(s.o.show));
                s.o.with(&s.st, s.motion, slot, |cx, f| f.page.hover(cx, None));
                s.rest(500);
            }
            for (i, what) in [(Island::Status, What::Home), (Island::System, What::Quick(Quick::Main)), (Island::Ai, What::Widget(Island::Ai))] {
                let panel = Some(Panel { what, monitor: 1, from: s.o.island(i).unwrap() });
                s.o.with(&s.st, s.motion, Slot::Bar(i), |cx, f| f.page.hover(cx, Some(Place::Chrome(0))));
                s.rest(300);
                s.o.refresh(&s.st, s.motion, &Shown { panel, ..Default::default() }, 0).unwrap();
                if i == Island::Status {
                    // From under the pointer to open: the light never goes out on the way.
                    let mut way = vec![];
                    for _ in 0..8 {
                        s.rest(16);
                        way.push(shoot(s.o.show));
                    }
                    assert!(way.iter().all(|f| glow(&s, f, i) != glow(&s, &film[0], i)), "{name}: the light goes out");
                }
                s.rest(500);
                film.push(shoot(s.o.show));
                // The shadow of the panel lies on the bar, too, so all that counts is that no second light has come.
                let (lit, open) = (glow(&s, &film[film.len() - 5], i), glow(&s, film.last().unwrap(), i));
                assert!(lit.iter().zip(&open).all(|(a, b)| a.abs_diff(*b) <= 6), "{name}: open {i:?} is {open:?} and pointed at {lit:?}");
                s.o.with(&s.st, s.motion, Slot::Bar(i), |cx, f| f.page.hover(cx, None));
            }
            s.o.refresh(&s.st, s.motion, &Shown::default(), 0).unwrap();
            s.rest(500);
            // Without the bar the clock has a ground of its own.
            s.st.toast = s.st.notes.first().map(|n| Toast { note: n.clone(), until: Instant::now() + Duration::from_secs(60), to: To::Sender });
            s.o.step_aside(&s.st, s.motion, crate::overlay::Side::Clock, None);
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            s.rest(900);
            film.push(shoot(s.o.show));
            s.o.step_aside(&s.st, s.motion, crate::overlay::Side::Here, None);
            s.o.refresh(&s.st, s.motion, &Shown::default(), u32::MAX).unwrap();
            for ms in [60, 60, 700] {
                s.rest(ms);
                film.push(shoot(s.o.show));
            }
            for (i, f) in film.iter().enumerate() {
                strip(&dir.join(format!("widgets-{name}-{k}-{i}.png")), std::slice::from_ref(f), r);
            }
        }
    }
}

/// The switches of Discord: the answer comes, the microphone is turned off, and Discord falls silent. Nothing may move.
#[test]
#[ignore = "needs a desktop; writes films"]
fn discord() {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let dir = Path::new(&dir);
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    win::register().unwrap();
    let gfx = Gfx::new().unwrap();
    let mut s = Set::new(&gfx, BarStyle::Dock, Edge::Bottom, false);
    render::discord(&mut s.st, "muted");
    s.st.discord = None;
    let what = What::Windows("Discord".into());
    for _ in 0..2 {
        s.go(Some(&what));
        s.rest(500);
        for k in s.st.wanted.borrow_mut().drain().collect::<Vec<_>>() {
            let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            s.st.icons.borrow_mut().insert(k, i);
        }
    }
    let p = s.o.surface(crate::overlay::Slot::Pop).or(s.o.surface(crate::overlay::Slot::Sheet)).unwrap().rect;
    let r = rect((p.x - 16.0).round(), (p.y - 16.0).round(), (p.w + 32.0).round(), (p.h + 32.0).round());
    let mut n = 0;
    let mut all = vec![];
    for kind in ["waiting", "on", "muted", "deafened", "muted", "on", "silent"] {
        let was = (s.st.wins.len(), s.st.players.len());
        render::discord(&mut s.st, kind);
        s.st.wins.truncate(was.0);
        s.st.players.truncate(was.1);
        let shown = Shown { panel: Some(Panel { what: what.clone(), monitor: 1, from: s.icon(&what) }), ..Default::default() };
        s.o.refresh(&s.st, s.motion, &shown, views::topic::PLAYERS).unwrap();
        let start = Instant::now();
        for i in 0..18 {
            s.until(start + Duration::from_millis(i * 40));
            let shot = shoot(s.o.show);
            strip(&dir.join(format!("f{n:03}.png")), std::slice::from_ref(&shot), r);
            n += 1;
            if kind == "muted" && all.len() < 7 {
                all.push(shot);
            }
        }
        let now = s.o.surface(crate::overlay::Slot::Pop).or(s.o.surface(crate::overlay::Slot::Sheet)).unwrap().rect;
        assert_eq!(now, p, "the panel moved with {kind}");
    }
    strip(&dir.join("strip.png"), &all, r);
}

/// The player stands over all of its widget, whatever part of it is clicked. The whole program, on a screen that does not
/// exist, so nothing of it is seen and nothing real is asked for:
/// `SMOOTH_HOME=<new folder> SMOOTH_FILM=<folder> cargo test -p smooth-shell stands_over_its_widget -- --ignored`.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_player_stands_over_its_widget() {
    use crate::app::{file, App, Run};
    use crate::overlay::Slot;
    use crate::views::topic;
    use smooth_core::config::{Config, Glass, Player, Theme, Width};
    use smooth_core::music::Tab;
    use smooth_core::spotify::{Ask, Fault};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    const SW: i32 = 2560;
    const SH: i32 = 1440;
    let (Some(_), Ok(dir)) = (std::env::var_os("SMOOTH_HOME"), std::env::var("SMOOTH_FILM")) else { return };
    let dir = std::path::PathBuf::from(dir);
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let mut cfg = Config::default();
    (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("fr".into(), true, false, false);
    cfg.look.wear("graphite");
    (cfg.look.theme, cfg.look.glass, cfg.look.player) = (Theme::Dark, Glass::Solid, Player::Cover);
    cfg.bar.style = BarStyle::Dock;
    cfg.bar.order = vec![Island::Music, Island::Status];
    cfg.bar.sizes.insert(Island::Music, Width::Wide);
    cfg.save(&file("config.toml")).unwrap();
    crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: SW, h: SH, scale: 1.0, primary: true }]);
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    let (tx, _rx) = std::sync::mpsc::channel();
    a.to.media = tx;
    a.run_for(1500);

    let mut made = render::demo(true, None, None);
    render::pick(&mut made, "spotify-playlists-few").unwrap();
    let mut track = made.track.clone().unwrap();
    (track.title, track.artist, track.app) = ("AFFIRMATION?".into(), "LEGRANDGARIO".into(), "Spotify.exe".into());
    let song = |a: &mut App| {
        (a.st.track, a.st.cover, a.st.mini, a.st.large) = (Some(track.clone()), made.cover.clone(), true, false);
        a.st.music = made.music.clone();
        a.st.icons.borrow_mut().extend(made.icons.borrow().iter().map(|(k, v)| (k.clone(), v.clone())));
        a.dirty |= topic::MEDIA | topic::VIEW;
        a.run_for(900);
    };
    // Where a panel of this width stands over this widget.
    let over = |widget: Rect, w: f32| (widget.cx() - w / 2.0).clamp(crate::layout::MARGIN, SW as f32 - w - crate::layout::MARGIN);
    let click = |a: &mut App, x: f32, y: f32| {
        let input = a.screens[0].input;
        let mut q = windows::Win32::Foundation::POINT { x: a.screens[0].m.x + x as i32, y: a.screens[0].m.y + y as i32 };
        unsafe { assert!(ScreenToClient(hwnd(input), &mut q).as_bool()) };
        let at = LPARAM((q.y as isize) << 16 | (q.x as isize & 0xffff));
        for (m, held) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
            unsafe { SendMessageW(hwnd(input), m, Some(WPARAM(held)), Some(at)) };
            a.run_for(20);
        }
    };
    let away = |a: &mut App| {
        a.close(true);
        a.point(0, None);
        a.run_for(900);
    };
    let take = |a: &App, r: (i32, i32, i32, i32)| {
        let all = shot(a.screens[0].show, SW, SH);
        let px = (r.1..r.1 + r.3).flat_map(|y| all[((y * SW + r.0) * 4) as usize..((y * SW + r.0 + r.2) * 4) as usize].to_vec()).collect::<Vec<u8>>();
        Pixels { w: r.2 as u32, h: r.3 as u32, bgra: px }
    };

    for (width, name) in [(Width::Wide, "wide"), (Width::Compact, "compact")] {
        a.st.cfg.bar.sizes.insert(Island::Music, width);
        a.dirty |= topic::PLACES;
        song(&mut a);
        let widget = a.screens[0].island(Island::Music).unwrap();
        // The cover, the words and the far end of it.
        let parts = [widget.x + widget.h / 2.0, widget.cx(), widget.right() - 12.0];
        let mut places = vec![];
        for (n, x) in parts.into_iter().enumerate() {
            song(&mut a);
            click(&mut a, x, widget.cy());
            if name == "wide" && n < 2 {
                let mut film = vec![];
                for wait in [0, 30, 40, 60, 90, 400] {
                    a.run_for(wait);
                    film.push(take(&a, (widget.cx() as i32 - 300, SH - 640, 600, 640)).bgra);
                }
                let px = (0..640).flat_map(|y| film.iter().flat_map(move |f| f[y * 2400..(y + 1) * 2400].to_vec())).collect();
                save_png(&dir.join(format!("opening-{}.png", ["cover", "title"][n])), &Pixels { w: 3600, h: 640, bgra: px }).unwrap();
            }
            a.run_for(700);
            assert_eq!(a.panel(), Some(&What::Player), "{name}: part {n}");
            assert_eq!(a.shown.panel.as_ref().unwrap().from, widget, "{name}: part {n}");
            let r = a.screens[0].surface(Slot::Pop).unwrap().rect;
            assert!((r.x - over(widget, r.w)).abs() < 0.6, "{name}: part {n}: {r:?} over {widget:?}");
            places.push(r);
            away(&mut a);
        }
        assert!(places.windows(2).all(|p| p[0] == p[1]), "{places:?}");
        // By the keyboard, and from a button of another panel.
        for from in [None, Some(rect(1800.0, 900.0, 40.0, 40.0))] {
            song(&mut a);
            a.open(What::Player, None, from);
            a.run_for(700);
            assert_eq!(a.shown.panel.as_ref().unwrap().from, widget);
            // Another song, a longer name: the panel stays where it is.
            let was = a.screens[0].surface(Slot::Pop).unwrap().rect;
            a.st.track.as_mut().unwrap().title = "Une chanson au titre vraiment beaucoup plus long que l'autre".into();
            a.dirty |= topic::MEDIA;
            a.run_for(700);
            assert_eq!(a.screens[0].surface(Slot::Pop).unwrap().rect.x, was.x);
            away(&mut a);
        }
    }

    // The whole bar with the player over its widget, and the head and foot of its playlists.
    a.st.cfg.bar.sizes.insert(Island::Music, Width::Wide);
    a.dirty |= topic::PLACES;
    song(&mut a);
    a.open(What::Player, None, None);
    a.run_for(900);
    save_png(&dir.join("bar-player-open.png"), &take(&a, (0, SH - 660, SW, 660))).unwrap();
    a.act(Act::SongTab(Tab::Playlists), a.keyboard());
    a.run_for(600);
    a.st.music = made.music.clone();
    // Spotify does not say whether it is liked: there is no grey dot waiting for that.
    let uri = a.st.music.now().unwrap().uri.clone();
    (a.st.music.liked, a.st.music.settled) = (None, false);
    a.st.music.came(&Ask::Liked(uri), Err(Fault::Refused), None);
    a.st.music.tab = Tab::Playlists;
    a.dirty |= topic::VIEW | topic::SONGS;
    a.run_for(1200);
    let r = a.screens[0].surface(Slot::Pop).unwrap().rect;
    let widget = a.screens[0].island(Island::Music).unwrap();
    assert!((r.x - over(widget, r.w)).abs() < 0.6);
    let (x, y, w, h) = (r.x as i32, r.y as i32, r.w as i32, r.h as i32);
    save_png(&dir.join("playlists-head.png"), &take(&a, (x, y, w, 190))).unwrap();
    save_png(&dir.join("playlists-foot.png"), &take(&a, (x, y + h - 170, w, 170))).unwrap();
    save_png(&dir.join("bar-playlists-open.png"), &take(&a, (0, SH - 760, SW, 760))).unwrap();
}
