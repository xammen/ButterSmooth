// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab at its true speed, on a desktop nobody sees and with made-up windows, as the window manager shows it, live pictures and all.
//! `SMOOTH_FILM=<folder>` gets the raw pictures (BGRA) and, beside them, when which keys were pressed. `SMOOTH_FILM_WINDOWS=<folder>` has
//! what the windows show: `w0.png` and so on, and their programs, sizes and titles in `list.txt`. `SMOOTH_FILM_OF=dark-8,light-30-hidden`; `-here` has the
//! windows of one screen only, and `-empty` none. With `-cross` two windows are closed with the cross, and with `-asks` one of them has a
//! question and comes back; where the pointer is, is written beside the keys. `dark-6-cross-scene` has the windows of the scene in the notes
//! of 0.2, on a screen of the same size, to lay the two side by side.
use super::*;
use crate::overlay::{Overlay, Shown, Windows};
use crate::reel::Frame;
use crate::views::topic;
use smooth_motion::Motion;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

windows_core::link!("user32.dll" "system" fn PrintWindow(h: HWND, dc: HDC, flags: u32) -> windows_core::BOOL);

/// What each window shows, with its size.
type Show = (isize, i32, i32, Vec<u8>);
thread_local!(static SHOWS: std::cell::RefCell<Vec<Show>> = const { std::cell::RefCell::new(vec![]) });

unsafe extern "system" fn acts(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_PAINT {
            return DefWindowProcW(h, m, w, l);
        }
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        SHOWS.with_borrow(|all| {
            if let Some((_, w, high, px)) = all.iter().find(|s| s.0 == id(h)) {
                let i = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: *w, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() },
                    ..Default::default()
                };
                StretchDIBits(dc, 0, 0, *w, *high, 0, 0, *w, *high, Some(px.as_ptr().cast()), &i, DIB_RGB_COLORS, SRCCOPY);
            }
        });
        let _ = EndPaint(h, &p);
        LRESULT(0)
    }
}

/// What the window manager makes of a window, printed: nothing else gets to see what is on a desktop that is not on show. It takes some
/// 40 ms, so there are about 20 pictures a second.
struct Printer {
    win: isize,
    size: (i32, i32),
    dc: HDC,
    bits: *const u8,
    begun: Instant,
}
impl Printer {
    fn new(win: isize, size: (i32, i32)) -> Printer {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let i = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            SelectObject(dc, CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0).unwrap().into());
            Printer { win, size, dc, bits: bits.cast(), begun: Instant::now() }
        }
    }
    /// Keeps what is different from the last one.
    fn look(&mut self, film: &mut Vec<Frame>) {
        const ALL_OF_IT: u32 = 2;
        let ms = self.begun.elapsed().as_secs_f32() * 1000.0;
        let px = unsafe {
            assert!(PrintWindow(hwnd(self.win), self.dc, ALL_OF_IT).as_bool());
            std::slice::from_raw_parts(self.bits, (self.size.0 * self.size.1 * 4) as usize)
        };
        if film.last().is_none_or(|f| f.px != px) {
            film.push(Frame { ms, px: px.to_vec() });
        }
    }
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn film() {
    let (Ok(dir), Ok(from)) = (std::env::var("SMOOTH_FILM"), std::env::var("SMOOTH_FILM_WINDOWS")) else { return };
    let (dir, from) = (std::path::PathBuf::from(dir), std::path::PathBuf::from(from));
    unsafe {
        let desk = CreateDesktopW(w!("ButterSmoothFilm"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
    }
    crate::reel::on_stage();
    smooth_core::i18n::set_language("fr");
    crate::icons::MADE_UP.store(true, SeqCst);
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(acts), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: w!("ButterSmoothActor"), ..Default::default() };
        assert!(RegisterClassW(&class) != 0);
    }
    let of = std::env::var("SMOOTH_FILM_OF").unwrap_or("dark-8,light-8,dark-30,light-30".into());
    if of.contains("-scene") {
        use crate::showcase::Pane;
        let gfx = smooth_compose::Gfx::new().unwrap();
        let list: String = Pane::ALL
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let ((w, h), sign) = (p.size(), p.sign(&gfx));
                let px = gfx.offscreen(w as u32, h as u32, 1.0, |q| p.draw(q, true, sign.as_deref())).unwrap();
                smooth_platform::image::save_png(&from.join(format!("w{i}.png")), &smooth_platform::image::Pixels { w: w as u32, h: h as u32, bgra: px }).unwrap();
                format!("scene:{p:?}\t\t\t{}\n", p.title(true))
            })
            .collect();
        std::fs::write(from.join("list.txt"), list).unwrap();
    }
    let list = std::fs::read_to_string(from.join("list.txt")).unwrap();
    for name in of.split(',') {
        let n = name.split('-').find_map(|x| x.parse().ok()).unwrap_or(8);
        let windows: Vec<_> = list
            .lines()
            .take(n)
            .enumerate()
            .map(|(i, l)| {
                let mut f = l.split('\t');
                let (app, title) = (f.next().unwrap().to_string(), f.nth(2).unwrap().to_string());
                let p = smooth_platform::image::load(from.join(format!("w{i}.png")).to_str().unwrap(), 4000).unwrap();
                let (w, h) = (p.w as i32, p.h as i32);
                let win = unsafe { CreateWindowExW(Default::default(), w!("ButterSmoothActor"), &HSTRING::from(&title), WS_POPUP, 30 + 25 * i as i32, 30, w, h, None, None, None, None) }.unwrap();
                SHOWS.with_borrow_mut(|s| s.push((id(win), w, h, p.bgra)));
                let _ = unsafe { ShowWindow(win, SW_SHOWNOACTIVATE) };
                (id(win), app, title, (w as f32, h as f32))
            })
            .collect();
        shoot(name, &windows, &dir);
        for w in windows {
            unsafe { DestroyWindow(hwnd(w.0)).unwrap() };
        }
        SHOWS.take();
    }
}
fn overview_of(o: &Overlay, h: isize) -> smooth_core::Rect {
    let f = o.surface(Slot::Centre).unwrap();
    f.page.out.spots.iter().find(|s| matches!(s.act, Act::Window(x) if x == h)).unwrap().r.offset(f.rect.x, f.rect.y)
}
#[allow(clippy::type_complexity)]
fn shoot(name: &str, windows: &[(isize, String, String, (f32, f32))], dir: &std::path::Path) {
    let has = |w: &str| name.split('-').any(|x| x == w);
    let mut st = crate::render::demo(!has("light"), None, None);
    st.cfg.look.glass = Glass::Solid;
    if has("islands") {
        st.cfg.bar.style = BarStyle::Islands;
    }
    // Another theme by its name.
    if let Some(t) = name.split('-').find_map(|x| x.strip_prefix("theme.")) {
        crate::render::dress(&mut st, Some(t), !has("light"));
    }
    st.switch.clear();
    st.wins.clear();
    for (i, (h, app, title, size)) in windows.iter().enumerate() {
        st.owner.insert(*h, app.clone());
        st.names.insert(app.clone(), app.clone());
        let minimized = i % 9 == 4;
        st.wins.push(wins::Win { hwnd: *h, title: title.clone(), aumid: app.clone(), exe: String::new(), pid: 1, minimized, monitor: 1, size: *size });
        st.switch.push(*h);
    }
    // Only those of one screen out of three, or there is none on it.
    if has("here") || has("empty") {
        crate::render::desk(&mut st);
        st.cfg.general.alt_tab_of = smooth_core::config::AltTabOf::Here;
        st.wins.iter_mut().enumerate().filter(|(i, _)| i % 2 == 1 || has("empty")).for_each(|(_, w)| w.monitor = 2);
        st.switch.retain(|h| st.wins.iter().any(|w| w.hwnd == *h && w.monitor == 1));
    }
    st.switch = smooth_core::switch::away(std::mem::take(&mut st.switch), true);
    let scene = has("scene");
    if scene {
        st.wins.iter_mut().for_each(|w| w.minimized = false);
        st.shapes = st.wins.iter().map(|w| (w.hwnd, w.size)).collect();
    }
    let (w, h, scale) = if scene {
        (1515, 780, 1.5)
    } else if has("tall") {
        (1200, 1920, 1.25)
    } else {
        (
            if has("cross") && !has("large") { 1280 } else { 1920 },
            if has("cross") && !has("large") { 720 } else { 1080 },
            if has("cross") && !has("large") {
                // Half as many pixels are printed twice as fast.
                1.0
            } else if has("large") {
                1.5
            } else if has("small") {
                1.0
            } else {
                1.25
            },
        )
    };
    let m = Monitor { id: 1, name: String::new(), x: 0, y: 0, w, h, scale, primary: true };
    let gfx = smooth_compose::Gfx::new().unwrap();
    for p in crate::showcase::Pane::ALL.into_iter().filter(|_| scene) {
        st.icons.borrow_mut().insert(format!("scene:{p:?}"), p.sign(&gfx));
    }
    let mut o = Overlay::new(&gfx, &st, Windows::new(&m).unwrap(), false, false).unwrap();
    let (motion, shown) = (Motion::default(), Shown::default());
    // Again, for the pictures that were missing.
    for _ in 0..3 {
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        o.ready(&st, motion).unwrap();
        let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
        for k in wanted {
            let i = crate::icons::load(&k, None).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(k, i);
        }
        o.forget_row();
    }
    if has("hidden") {
        o.step_aside(&st, motion, Side::Panel, None);
    }
    let mut camera = Printer::new(o.show, (w, h));
    let mut film = vec![];
    let mut roll = |o: &mut Overlay, film: &mut Vec<Frame>, time: u64| {
        let end = Instant::now() + Duration::from_millis(time);
        while Instant::now() < end {
            // First what is due, then a look at it.
            for _ in 0..4 {
                let mut m = MSG::default();
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    win::dispatch(&m, &mut || ());
                }
                o.tick(Instant::now());
                std::thread::sleep(Duration::from_millis(2));
            }
            camera.look(film);
        }
    };
    roll(&mut o, &mut film, 1500);
    assert!(!film.is_empty(), "the window manager shows nothing on this desktop");
    film.drain(..film.len().saturating_sub(1));
    // The clock of the pictures, from the first one that is kept.
    let begun = Instant::now();
    let now = || begun.elapsed().as_secs_f32() * 1000.0;
    let mut keys = vec![];
    let show = |o: &mut Overlay, st: &State| o.switch(st, motion, true, topic::VIEW).unwrap();
    roll(&mut o, &mut film, 700);
    st.selected = 0;
    st.closing.foot = has("foot").then(|| "Suppr ferme la fenêtre".into());
    st.tip = has("tip").then_some(smooth_core::tips::Tip::Close);
    o.ready(&st, motion).unwrap();
    roll(&mut o, &mut film, 60);
    let presses = [("Alt+Tab", 0, 1000), ("Tab", 1, 450), ("Tab", 1, 450), ("Tab", 1, 700), ("Tab", 1, 160), ("Tab", 1, 160), ("Tab", 1, 600), ("Shift+Tab", -1, 700)];
    for (key, by, stays) in presses.into_iter().take(if has("cross") { 1 } else { presses.len() }) {
        st.selected = smooth_core::switch::step(st.switch.len(), st.selected, by);
        keys.push((now(), key));
        show(&mut o, &st);
        if has("cross") {
            o.cross(&st, motion, st.switch.get(st.selected).copied(), false, false);
        }
        roll(&mut o, &mut film, stays);
    }
    let mut points: Vec<(f32, f32, f32)> = vec![];
    if has("cross") {
        // From below the panel to a cross, a rest on it, a click; and on to the next one.
        let mut at = (640.0f32, 690.0f32);
        points.push((0.0, at.0, at.1));
        for (n, rest) in if scene { vec![(1usize, 900u64)] } else { vec![(2, 900), (1, 60)] } {
            let h = st.switch[n];
            let to = {
                let f = o.surface(Slot::Centre).unwrap();
                let r = f.page.out.spots.iter().find(|s| matches!(s.act, Act::CloseWindow(x) if x == h)).unwrap().r.offset(f.rect.x, f.rect.y);
                (r.cx(), r.cy())
            };
            let picture = overview_of(&o, h);
            let steps = 14;
            let from = at;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let t = t * t * (3.0 - 2.0 * t);
                at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                points.push((now(), at.0, at.1));
                if picture.contains(at.0, at.1) {
                    st.selected = n;
                    show(&mut o, &st);
                    o.cross(&st, motion, Some(h), true, i == steps);
                }
                roll(&mut o, &mut film, 25);
            }
            if rest > 500 {
                roll(&mut o, &mut film, 500);
                o.cross_says(Some("Fermer · Suppr"), motion);
            }
            roll(&mut o, &mut film, rest);
            keys.push((now(), "click"));
            o.cross_says(None, motion);
            let (gone, was) = (st.switch.remove(n), st.switch.clone());
            st.selected = n.min(st.switch.len() - 1);
            st.closing.lifted = true;
            show(&mut o, &st);
            o.cross(&st, motion, was.get(st.selected).copied(), false, false);
            if n == 2 && has("asks") {
                roll(&mut o, &mut film, 300);
                st.switch.insert(n, gone);
                st.selected = n;
                st.closing.stay.push((gone, Stays::Asks));
                show(&mut o, &st);
                o.cross(&st, motion, Some(gone), false, false);
                roll(&mut o, &mut film, 1500);
                break;
            }
            roll(&mut o, &mut film, if n == 2 { 550 } else { 1000 });
        }
        points.push((now(), at.0, at.1));
    }
    if !has("cross") {
        keys.push((now(), "Del"));
    }
    if st.selected < st.switch.len() && !has("cross") {
        let gone = st.switch.remove(st.selected);
        st.wins.retain(|w| w.hwnd != gone);
    }
    show(&mut o, &st);
    roll(&mut o, &mut film, 900);
    keys.push((now(), ""));
    o.switch(&st, motion, false, topic::VIEW).unwrap();
    roll(&mut o, &mut film, 700);
    // The first change that can be seen is that of the first key.
    let t = film.get(1).map_or(0.0, |f| f.ms) - keys[0].0;
    film.iter_mut().for_each(|f| f.ms = (f.ms - t).max(0.0));
    let points: String = points.iter().map(|p| format!("{:.0}\t@\t{:.0}\t{:.0}\n", p.0, p.1 * scale, p.2 * scale)).collect();
    film[0].ms = 0.0;

    let ground = if has("light") { [226.0, 214.0, 204.0] } else { [58.0, 44.0, 38.0] };
    let mut out = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}.raw"))).unwrap());
    let (end, mut n, mut at, mut last) = (film.last().unwrap().ms + 500.0, usize::MAX, 0.0, vec![]);
    while at < end {
        let i = film.iter().rposition(|f| f.ms <= at).unwrap_or(0);
        if i != n {
            n = i;
            let over = |p: &[u8]| {
                let k = 1.0 - p[3] as f32 / 255.0;
                let of = |i: usize| (p[i] as f32 + ground[i] * k).min(255.0) as u8;
                [of(0), of(1), of(2), 255]
            };
            last = film[n].px.as_chunks::<4>().0.iter().flat_map(|p| over(p)).collect();
        }
        std::io::Write::write_all(&mut out, &last).unwrap();
        at += if has("cross") && !has("large") { 1000.0 / 60.0 } else { 1000.0 / 30.0 };
    }
    let keys: String = keys.iter().map(|k| format!("{:.0}\t{}\n", k.0, k.1)).collect();
    std::fs::write(dir.join(format!("{name}.txt")), format!("{w}x{h}\n{keys}{points}")).unwrap();
    println!("{name}: {} pictures of the screen, {:?} live", film.len(), o.hanging());
}
