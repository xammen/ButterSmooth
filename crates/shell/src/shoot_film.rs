// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A screenshot from the click on its tool to the picture that floats, filmed at its true speed. It is the whole program on a desktop
//! nobody sees, with a made-up screen under it.
//!
//! `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 SMOOTH_FILM=<folder> cargo test -p smooth-shell shoot_film -- --ignored --nocapture`
use crate::app::App;
use crate::reel::{Camera, Frame};
use crate::shoot::{Aim, Part, Pen, Shooting};
use crate::state::Act;
use crate::toolbox::Tool;
use crate::toolbox_live::{begin, button, key};
use crate::win::{self, Button, Ev};
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_platform::image::Pixels;
use smooth_platform::screen::{self, Wanted};
use smooth_platform::util::Monitor;
use std::io::{Seek, SeekFrom, Write};
use std::sync::Mutex;
use windows::core::Interface;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

struct Set {
    a: App,
    camera: Camera,
    /// These screens, and how large one of their pixels is here.
    all: Vec<Monitor>,
    k: f32,
    /// What has come over the screens, the bars, and what floats.
    layers: [ContainerVisual; 3],
    /// The pointer, if it is to be seen.
    arrow: Option<smooth_compose::gfx::Layer>,
    seen: Vec<isize>,
    size: (usize, usize),
    /// The last picture, and all of them as they go into the film.
    out: Vec<u8>,
    file: Option<std::io::BufWriter<std::fs::File>>,
    count: u32,
    ms: f32,
    at: (i32, i32),
    /// How far what is drawn on lies from where it was taken.
    by: (i32, i32),
}
impl Set {
    fn new(a: App, k: f32) -> Set {
        Set::over(a, k, 1)
    }
    /// So many of the screens, as they stand beside each other.
    fn over(a: App, k: f32, screens: usize) -> Set {
        let all: Vec<Monitor> = a.screens.iter().take(screens).map(|s| s.m.clone()).collect();
        let c = a.gfx.compositor.clone();
        let size = {
            let (x, y) = corner(&all);
            let far = |f: fn(&Monitor) -> i32, from: i32| (all.iter().map(f).max().unwrap() - from) as f32 * k;
            (far(|m| m.x + m.w, x) as usize / 2 * 2, far(|m| m.y + m.h, y) as usize / 2 * 2)
        };
        let stage = c.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
        stage.SetClip(&c.CreateInsetClip().unwrap()).unwrap();
        let kids = stage.Children().unwrap();
        if screens > 1 {
            // Between the screens there is nothing.
            let wall = c.CreateSpriteVisual().unwrap();
            wall.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
            wall.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 12, G: 12, B: 14 }).unwrap()).unwrap();
            kids.InsertAtTop(&wall).unwrap();
        }
        for m in &all {
            let ground = a.gfx.layer().unwrap();
            let p = picture_of(m);
            ground.copy((p.w, p.h), &p.bgra, None).unwrap();
            ground.stretch().unwrap();
            ground.visual.SetSize(Vector2 { X: m.w as f32 * k, Y: m.h as f32 * k }).unwrap();
            ground.visual.SetOffset(place(&all, m, k)).unwrap();
            kids.InsertAtTop(&ground.visual).unwrap();
            std::mem::forget(ground);
        }
        let layers = std::array::from_fn(|_| {
            let v = c.CreateContainerVisual().unwrap();
            kids.InsertAtTop(&v).unwrap();
            v
        });
        let roots: Vec<_> = a.screens.iter().take(screens).map(|s| (s.m.id, s.root().unwrap())).collect();
        let camera = Camera::new(stage).unwrap();
        let mut s = Set { camera, all, k, layers, arrow: None, seen: vec![], size, out: vec![], file: None, count: 0, ms: 0.0, at: (0, 0), by: (0, 0), a };
        for (id, root) in roots {
            s.mirror(1, id, &root);
        }
        s.a.run_for(300);
        s.roll(300);
        s.count = 0;
        s
    }
    /// The same thing once more, on this stage: what is on the screen with that number.
    fn mirror(&mut self, layer: usize, id: isize, v: &impl Interface) {
        let raw = v.as_raw() as isize;
        let Some(m) = self.all.iter().find(|m| m.id == id).filter(|_| !self.seen.contains(&raw)) else { return };
        self.seen.push(raw);
        let c = &self.a.gfx.compositor;
        let s = c.CreateVisualSurface().unwrap();
        s.SetSourceVisual(&v.cast::<Visual>().unwrap()).unwrap();
        s.SetSourceSize(Vector2 { X: m.w as f32, Y: m.h as f32 }).unwrap();
        let b = c.CreateSurfaceBrushWithSurface(&s.cast::<ICompositionSurface>().unwrap()).unwrap();
        b.SetStretch(CompositionStretch::Fill).unwrap();
        let all = c.CreateSpriteVisual().unwrap();
        all.SetSize(Vector2 { X: m.w as f32 * self.k, Y: m.h as f32 * self.k }).unwrap();
        all.SetBrush(&b).unwrap();
        all.SetOffset(place(&self.all, m, self.k)).unwrap();
        self.layers[layer].Children().unwrap().InsertAtTop(&all).unwrap();
    }
    fn roll(&mut self, time: u64) {
        let mut film: Vec<Frame> = vec![];
        for _ in 0..time.div_ceil(250) {
            // Whatever has come over the screen in the meantime lies under the bar.
            for (id, root) in self.a.work.roots() {
                self.mirror(0, id, &root);
            }
            for (id, _, _, root) in self.a.float_views() {
                self.mirror(2, id, &root);
            }
            let a = &mut self.a;
            self.camera.roll(time.min(250), &mut film, || a.run_for(1)).unwrap();
        }
        for f in film {
            // Sixty in a second are enough to look at.
            if f.ms - self.ms >= 15.0 || self.count == 0 {
                self.ms = f.ms;
                self.count += 1;
                if let Some(o) = &mut self.file {
                    o.write_all(&f.ms.to_le_bytes()).and_then(|_| o.write_all(&f.px)).unwrap();
                }
                self.out = f.px;
            }
        }
    }
    fn press(&mut self, act: Act) {
        let (h, x, y) = button(&self.a, 0, &act).expect("there is no button for that");
        win::push(Ev::Move(h, x, y));
        self.roll(200);
        win::push(Ev::Press(h, Button::Left, x, y));
        win::push(Ev::Release(h, Button::Left, x, y));
    }
    /// A click on the newest one. It was taken from this place, and what follows is drawn as if it still lay there.
    fn opens(&mut self, from: (f32, f32)) {
        let (f, m) = (self.a.floating().last().unwrap().clone(), self.a.screens[0].m.clone());
        let (x, y) = (f.there.cx() as i32, f.there.cy() as i32);
        win::push(Ev::Move(f.input, x, y));
        self.roll(300);
        win::push(Ev::Press(f.input, Button::Left, x, y));
        win::push(Ev::Release(f.input, Button::Left, x, y));
        self.roll(900);
        let v = self.a.work.view().unwrap().0;
        self.by = (v.x as i32 - (from.0 * m.w as f32) as i32, v.y as i32 - (from.1 * m.h as f32) as i32);
    }
    /// The pointer goes there on the desktop, seen by everyone, over this window or with what it holds.
    fn hand(&mut self, h: isize, to: (i32, i32), time: u64) {
        let (from, begun) = (self.at, std::time::Instant::now());
        loop {
            let t = (begun.elapsed().as_secs_f32() * 1000.0 / time as f32).min(1.0);
            let e = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
            self.at = (from.0 + ((to.0 - from.0) as f32 * e) as i32, from.1 + ((to.1 - from.1) as f32 * e) as i32);
            self.points();
            win::push(Ev::Move(h, self.at.0, self.at.1));
            if t >= 1.0 {
                return self.roll(8);
            }
            self.roll(8);
        }
    }
    fn points(&mut self) {
        let c = self.a.gfx.compositor.clone();
        if self.arrow.is_none() {
            let l = self.a.gfx.layer().unwrap();
            let (px, n) = arrow(1.1);
            l.copy((n, n), &px, None).unwrap();
            l.visual.SetSize(Vector2 { X: n as f32, Y: n as f32 }).unwrap();
            let top = c.CreateContainerVisual().unwrap();
            self.layers[2].Parent().unwrap().Children().unwrap().InsertAtTop(&top).unwrap();
            top.Children().unwrap().InsertAtTop(&l.visual).unwrap();
            self.arrow = Some(l);
        }
        let from = corner(&self.all);
        let at = Vector3 { X: (self.at.0 - from.0) as f32 * self.k, Y: (self.at.1 - from.1) as f32 * self.k, Z: 0.0 };
        self.arrow.as_ref().unwrap().visual.SetOffset(at).unwrap();
    }
    fn click(&mut self, h: isize, b: Button) {
        let (x, y) = self.at;
        win::push(Ev::Press(h, b, x, y));
        self.roll(60);
        win::push(Ev::Release(h, b, x, y));
    }
    fn sheet(&self) -> isize {
        self.a.work.windows().into_iter().find(|w| w.0 == self.a.screens[0].m.id).unwrap().1
    }
    fn go(&mut self, to: (f32, f32), steps: i32) {
        let m = self.a.screens[0].m.clone();
        let (h, from) = (self.sheet(), self.at);
        let to = ((to.0 * m.w as f32) as i32 + self.by.0, (to.1 * m.h as f32) as i32 + self.by.1);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let e = t * t * (3.0 - 2.0 * t);
            let p = (from.0 + ((to.0 - from.0) as f32 * e) as i32, from.1 + ((to.1 - from.1) as f32 * e) as i32);
            win::push(Ev::Move(h, m.x + p.0, m.y + p.1));
            self.roll(16);
        }
        self.at = to;
    }
    fn mouse(&mut self, down: bool) {
        let m = self.a.screens[0].m.clone();
        let (h, x, y) = (self.sheet(), m.x + self.at.0, m.y + self.at.1);
        win::push(if down { Ev::Press(h, Button::Left, x, y) } else { Ev::Release(h, Button::Left, x, y) });
    }
    fn film(&mut self, name: &str) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let mut f = std::io::BufWriter::new(std::fs::File::create(std::path::Path::new(&dir).join(name).with_extension("raw")).unwrap());
        f.write_all(&[self.size.0 as u32, self.size.1 as u32, 0].map(u32::to_le_bytes).concat()).unwrap();
        (self.file, self.count) = (Some(f), 0);
    }
    /// The film ends here, and it says at its beginning how many pictures it has.
    fn cut(&mut self) {
        if let Some(mut f) = self.file.take() {
            f.seek(SeekFrom::Start(8)).and_then(|_| f.write_all(&self.count.to_le_bytes())).unwrap();
        }
    }
    fn still(&self, name: &str) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let p = Pixels { w: self.size.0 as u32, h: self.size.1 as u32, bgra: self.out.clone() };
        smooth_platform::image::save_png(&std::path::Path::new(&dir).join(name).with_extension("png"), &p).unwrap();
    }
}
fn corner(all: &[Monitor]) -> (i32, i32) {
    (all.iter().map(|m| m.x).min().unwrap(), all.iter().map(|m| m.y).min().unwrap())
}
fn place(all: &[Monitor], m: &Monitor, k: f32) -> Vector3 {
    let (x, y) = corner(all);
    Vector3 { X: (m.x - x) as f32 * k, Y: (m.y - y) as f32 * k, Z: 0.0 }
}
/// The pointer as everyone knows it: white, with a dark line around it.
fn arrow(k: f32) -> (Vec<u8>, u32) {
    const EDGE: [(f32, f32); 7] = [(1.5, 1.5), (1.5, 17.0), (5.1, 13.7), (7.4, 19.0), (10.0, 17.9), (7.7, 12.7), (12.5, 12.3)];
    let sides = || (0..EDGE.len()).map(|i| (EDGE[i], EDGE[(i + 1) % EDGE.len()]));
    let n = (22.0 * k) as u32;
    let one = |x: f32, y: f32| {
        let inside = sides().filter(|(a, b)| (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0).count() % 2 == 1;
        let far = |(a, b): ((f32, f32), (f32, f32))| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy)
        };
        let d = sides().map(far).fold(f32::MAX, f32::min) * if inside { -1.0 } else { 1.0 };
        let covers = |wide: f32| ((wide - d) * k + 0.5).clamp(0.0, 1.0);
        let (all, white) = (covers(0.9), covers(-0.3));
        [white, white, white, all].map(|v| (v * 255.0) as u8)
    };
    ((0..n * n).flat_map(|i| one(((i % n) as f32 + 0.5) / k, ((i / n) as f32 + 0.5) / k)).collect(), n)
}
fn picture_of(m: &Monitor) -> Pixels {
    let got = Mutex::new(None);
    screen::take(vec![Wanted { screen: m.clone(), bar: vec![] }], vec![], |_, s| *got.lock().unwrap() = s.map(|s| s.all));
    got.into_inner().unwrap().unwrap()
}

#[test]
#[ignore = "needs a desktop; writes a film"]
fn a_picture_is_taken_and_drawn_on() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let light = std::env::var_os("LIGHT").is_some();
    let k: f32 = std::env::var("SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.25);
    let screen = Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 1800, h: 1125, scale: k, primary: true };
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut a, _queue) = begin(vec![screen], |c| {
        c.look.theme = if light { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
        c.tools.save = false;
        c.general.language = "fr".into();
        c.bar.order = vec![Island::Apps, Island::Toolbox, Island::Status];
    });
    // Apps that nobody has, in the place of those that are open on this PC.
    let demo = crate::render::demo(!light, None, None);
    (a.st.apps, a.st.wins, a.st.tasks, a.st.cfg.bar.pins) = (demo.apps, vec![], demo.tasks, demo.cfg.bar.pins);
    // And the windows of this PC are not asked for again.
    a.list = std::sync::mpsc::channel().0;
    a.st.notes.clear();
    a.st.update = Default::default();
    a.dirty = crate::views::topic::ALL;
    a.run_for(600);
    let name = |s: &str| format!("shot-{s}{}{}", if light { "-light" } else { "" }, if k == 1.5 { "-150" } else { "" });
    let mut s = Set::new(a, if light || k == 1.5 { 1.0 } else { 0.5 });
    if !light && k != 1.5 {
        s.film(&name("film"));
    }
    s.roll(300);
    s.press(Act::Toolbox);
    s.roll(700);
    s.still(&name("1-open"));
    s.press(Act::Use(Tool::Shot));
    s.roll(500);
    s.at = (900, 1000);
    s.go((0.3, 0.6), 24);
    s.roll(350);
    s.still(&name("2-window"));
    s.go((0.047, 0.275), 14);
    s.mouse(true);
    s.go((0.30, 0.475), 34);
    s.still(&name("3-area"));
    s.roll(120);
    s.mouse(false);
    s.roll(260);
    s.still(&name("4-flies"));
    s.roll(700);
    s.still(&name("5-copied"));
    s.roll(2000);
    s.opens((0.047, 0.275));
    s.press(Act::Shoot(Shooting::Pen(Pen::Ring)));
    s.at = (200 + s.by.0, 420 + s.by.1);
    s.go((0.115, 0.372), 6);
    s.mouse(true);
    s.go((0.255, 0.408), 18);
    s.still(&name("6-ring"));
    s.mouse(false);
    s.roll(200);
    s.press(Act::Shoot(Shooting::Pen(Pen::Blur)));
    s.go((0.10, 0.42), 6);
    s.mouse(true);
    s.go((0.225, 0.425), 18);
    s.mouse(false);
    s.roll(350);
    s.press(Act::Shoot(Shooting::Pen(Pen::Marker)));
    s.go((0.09, 0.446), 6);
    s.mouse(true);
    s.go((0.20, 0.45), 14);
    s.mouse(false);
    s.roll(400);
    s.still(&name("7-drawn"));
    key(&mut s.a, VK_RETURN);
    s.roll(1100);
    s.still(&name("8-again-copied"));
    s.cut();
    s.by = (0, 0);
    // It would be gone before the rest of this has been shown.
    s.presses(Part::Pin);
    s.roll(1800);
    // The other tool.
    s.press(Act::Toolbox);
    s.roll(500);
    s.press(Act::Use(Tool::Read));
    s.roll(900);
    s.at = (300, 900);
    s.go((0.05, 0.37), 14);
    s.mouse(true);
    s.go((0.30, 0.47), 24);
    s.mouse(false);
    s.roll(200);
    s.still(&name("9-text"));
    s.roll(900);
    s.still(&name("10-said"));
    s.roll(2200);
    // A colour, with the magnifier.
    s.press(Act::Toolbox);
    s.roll(500);
    s.press(Act::Use(Tool::Shot));
    s.roll(400);
    s.press(Act::Shoot(Shooting::Aim(Aim::Color)));
    s.at = (900, 700);
    s.go((0.2, 0.2), 20);
    s.roll(300);
    s.still(&name("11-colour"));
    key(&mut s.a, VK_ESCAPE);
    s.roll(600);
    s.still(&name("12-over"));
    // Called away in the middle of it, and back again.
    s.opens((0.047, 0.275));
    s.press(Act::Shoot(Shooting::Pen(Pen::Ring)));
    s.at = (500 + s.by.0, 520 + s.by.1);
    s.go((0.2, 0.42), 6);
    s.mouse(true);
    s.go((0.27, 0.46), 10);
    win::push(Ev::Away);
    s.roll(700);
    s.still(&name("13-waits"));
    s.opens((0.047, 0.275));
    s.press(Act::Shoot(Shooting::Copy));
    s.roll(900);
    s.still(&name("14-tip"));
    key(&mut s.a, VK_ESCAPE);
    s.roll(900);
    // What it says when something did not work.
    let all = [
        (tr("The original is still in the folder"), tr("Open the picture and keep it once more.")),
        (tr("The original may still be there"), tr("Its file has changed since, so it was left alone.")),
        (tr("No picture of this window"), tr("Another one covers it. Bring it to the front.")),
        (tr("Not copied"), tr("Another program is keeping the clipboard to itself.")),
    ];
    for (n, (a, b)) in all.into_iter().enumerate() {
        s.a.tell(crate::shoot::Said::Trouble(a, b));
        s.roll(900);
        s.still(&name(&format!("{}-trouble", 15 + n)));
        s.roll(2200);
    }
    assert!(s.a.work.is_empty() && s.a.st.notes.is_empty());
}

/// What can be done with a picture, one after the other, filmed like the rest. With `SCALE` or `LIGHT` only the stills are made.
#[test]
#[ignore = "needs a desktop; writes a film"]
fn somebody_draws_on_a_picture() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let light = std::env::var_os("LIGHT").is_some();
    let k: f32 = std::env::var("SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.25);
    let wide: f32 = std::env::var("WIDE").ok().and_then(|s| s.parse().ok()).unwrap_or(1440.0);
    let films = !light && k == 1.25 && wide == 1440.0;
    let screen = Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: (wide * k) as i32, h: (900.0 * k) as i32, scale: k, primary: true };
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut a, _queue) = begin(vec![screen], |c| {
        c.look.theme = if light { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
        c.tools.save = false;
        c.bar.order = vec![Island::Apps, Island::Toolbox, Island::Status];
    });
    let demo = crate::render::demo(!light, None, None);
    (a.st.apps, a.st.wins, a.st.tasks, a.st.cfg.bar.pins) = (demo.apps, vec![], demo.tasks, demo.cfg.bar.pins);
    a.list = std::sync::mpsc::channel().0;
    a.st.notes.clear();
    a.st.update = Default::default();
    a.dirty = crate::views::topic::ALL;
    a.run_for(600);
    let name = |s: &str| format!("draw-{s}{}{}-{}", if light { "-light" } else { "" }, if wide < 1000.0 { "-small" } else { "" }, (k * 100.0) as i32);
    let mut s = Set::new(a, if films { 1.0 / k } else { 1.0 });
    let pen = |p| Act::Shoot(Shooting::Pen(p));
    s.press(Act::Toolbox);
    s.roll(400);
    s.press(Act::Use(Tool::Shot));
    s.roll(400);
    s.at = (900, 500);
    s.go((0.03, 0.12), 8);
    s.mouse(true);
    s.go((0.62, 0.72), 12);
    s.mouse(false);
    s.roll(2600);
    if films {
        s.film(&name("film"));
    }
    s.opens((0.03, 0.12));
    s.still(&name("0-open"));
    // By hand, as a hand does it.
    s.press(pen(Pen::Free));
    s.along(50, |u| (0.05 + 0.13 * u, 0.36 + 0.012 * (u * 19.0).sin()));
    s.along(46, |u| ((0.27 - 0.045 * (u * 6.6).cos()), 0.24 + 0.05 * (u * 6.6).sin()));
    s.still(&name("1-pen"));
    s.press(pen(Pen::Marker));
    s.press(Act::Shoot(Shooting::Ink(1)));
    s.along(34, |u| (0.05 + 0.15 * u, 0.445 + 0.004 * (u * 9.0).sin()));
    s.roll(250);
    s.still(&name("2-marker"));
    s.press(pen(Pen::Arrow));
    s.press(Act::Shoot(Shooting::Ink(0)));
    s.along(30, |u| (0.42 - 0.17 * u, 0.60 - 0.14 * u));
    s.roll(150);
    // By its middle it is bent.
    s.along(24, |u| (0.335 - 0.01 * u, 0.53 + 0.07 * u));
    s.still(&name("3-arrow"));
    s.press(pen(Pen::Box));
    s.press(Act::Shoot(Shooting::Ink(2)));
    s.along(26, |u| (0.36 + 0.19 * u, 0.20 + 0.16 * u));
    s.press(pen(Pen::Ring));
    s.press(Act::Shoot(Shooting::Ink(3)));
    s.along(26, |u| (0.42 + 0.14 * u, 0.42 + 0.12 * u));
    s.roll(150);
    s.still(&name("4-box-ring"));
    s.press(pen(Pen::Text));
    s.press(Act::Shoot(Shooting::Ink(1)));
    s.along(1, |_| (0.43, 0.63));
    for c in "Où ça ? Là, regarde !".chars() {
        win::push(Ev::Char(c));
        s.roll(45);
    }
    s.still(&name("5-writes"));
    key(&mut s.a, VK_ESCAPE);
    s.roll(200);
    s.still(&name("6-written"));
    s.along(24, |u| (0.47 - 0.02 * u, 0.63 + 0.02 * u));
    s.press(pen(Pen::Blur));
    s.along(24, |u| (0.05 + 0.10 * u, 0.55 + 0.06 * u));
    s.roll(150);
    // Its edges can be put right, and all of it moved.
    s.along(20, |u| (0.15 + 0.06 * u, 0.58));
    s.along(20, |u| (0.12 + 0.02 * u, 0.58 - 0.09 * u));
    s.roll(200);
    s.still(&name("7-blur"));
    s.press(pen(Pen::Crop));
    s.roll(300);
    s.along(26, |u| (0.62 - 0.04 * u, 0.40));
    s.along(20, |u| (0.30, 0.12 + 0.05 * u));
    s.still(&name("8-crop"));
    s.press(pen(Pen::Take));
    s.roll(400);
    s.press(Act::Shoot(Shooting::Undo));
    s.roll(400);
    s.press(Act::Shoot(Shooting::Redo));
    s.roll(500);
    s.still(&name("9-all"));
    s.press(Act::Shoot(Shooting::Keep));
    s.roll(1500);
    s.cut();
    s.still(&name("10-kept"));
    let Some(smooth_platform::clipboard::Kept::Picture(p, _)) = smooth_platform::clipboard::KEPT.lock().unwrap().last().cloned() else { panic!("nothing is copied") };
    if let Ok(dir) = std::env::var("SMOOTH_FILM") {
        smooth_platform::image::save_png(&std::path::Path::new(&dir).join(name("11-exported")).with_extension("png"), &p).unwrap();
    }
    s.roll(600);
    assert!(s.a.work.is_empty() && s.a.st.notes.is_empty());
}
impl Set {
    /// The hand goes there, is put down, goes along and is lifted. `way`: parts of the screen, for 0 to 1.
    fn along(&mut self, steps: i32, way: impl Fn(f32) -> (f32, f32)) {
        self.go(way(0.0), 10);
        self.mouse(true);
        let m = self.a.screens[0].m.clone();
        let h = self.sheet();
        for i in 1..=steps {
            // Four places for each picture, as a mouse has them.
            for j in 1..=4 {
                let (x, y) = way(((i - 1) as f32 + j as f32 / 4.0) / steps as f32);
                self.at = ((x * m.w as f32) as i32 + self.by.0, (y * m.h as f32) as i32 + self.by.1);
                win::push(Ev::Move(h, m.x + self.at.0, m.y + self.at.1));
                self.a.run_for(2);
            }
            self.roll(8);
        }
        self.mouse(false);
        self.roll(60);
    }
}

impl Set {
    /// The pointer goes to that part of the newest one and presses it.
    fn presses(&mut self, p: Part) {
        let f = self.a.floating().last().unwrap().clone();
        let (x, y) = self.a.float_part(f.id, p);
        self.hand(f.input, (x, y), 450);
        self.roll(200);
        self.click(f.input, Button::Left);
    }
    /// The pointer is on nothing of it any more.
    fn off(&mut self) {
        self.a.floating().iter().for_each(|f| win::push(Ev::Leave(f.input)));
    }
    fn takes(&mut self, from: (i32, i32), to: (i32, i32), time: u64) {
        self.press(Act::Toolbox);
        self.roll(450);
        self.press(Act::Use(Tool::Shot));
        self.roll(500);
        let h = self.sheet();
        self.hand(h, from, time);
        win::push(Ev::Press(h, Button::Left, from.0, from.1));
        self.hand(h, to, time);
        win::push(Ev::Release(h, Button::Left, to.0, to.1));
    }
}
fn dressed(screens: Vec<Monitor>, light: bool) -> (App, impl Sized) {
    crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
    let (mut a, queue) = begin(screens, move |c| {
        c.look.theme = if light { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
        c.tools.folder = std::path::Path::new(&std::env::var_os("SMOOTH_HOME").unwrap()).join("Mes captures").to_string_lossy().into_owned();
        c.general.language = "fr".into();
        c.bar.order = vec![Island::Apps, Island::Toolbox, Island::Status];
    });
    let demo = crate::render::demo(!light, None, None);
    (a.st.apps, a.st.wins, a.st.tasks, a.st.cfg.bar.pins) = (demo.apps, vec![], demo.tasks, demo.cfg.bar.pins);
    a.list = std::sync::mpsc::channel().0;
    a.st.notes.clear();
    a.st.update = Default::default();
    a.dirty = crate::views::topic::ALL;
    a.run_for(600);
    (a, queue)
}

/// One that is taken, edited and saved. Then another: it is pinned, carried to the other screen, copied and deleted.
#[test]
#[ignore = "needs a desktop; writes a film"]
fn the_pop_up() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let screen = |id: isize| Monitor { id, name: String::new(), x: -30000 + 1800 * (id as i32 - 1), y: -20000, w: 1800, h: 1125, scale: 1.5, primary: id == 1 };
    let (a, _queue) = dressed(vec![screen(1), screen(2)], std::env::var_os("LIGHT").is_some());
    let mut s = Set::over(a, 0.6, 2);
    let m = s.all.clone();
    let on = |n: usize, x: f32, y: f32| (m[n].x + (m[n].w as f32 * x) as i32, m[n].y + (m[n].h as f32 * y) as i32);
    s.at = on(0, 0.6, 0.6);
    s.points();
    s.film("popup");
    s.roll(400);
    s.takes(on(0, 0.03, 0.17), on(0, 0.46, 0.6), 500);
    s.roll(1700);
    s.presses(Part::Edit);
    s.roll(1000);
    let pen = button(&s.a, 0, &Act::Shoot(Shooting::Pen(Pen::Ring))).unwrap();
    s.hand(pen.0, (pen.1, pen.2), 500);
    s.click(pen.0, Button::Left);
    let (h, v) = (s.sheet(), s.a.work.view().unwrap().0);
    let p = |x: f32, y: f32| (m[0].x + (v.x + v.w * x) as i32, m[0].y + (v.y + v.h * y) as i32);
    s.hand(h, p(0.12, 0.2), 500);
    win::push(Ev::Press(h, Button::Left, s.at.0, s.at.1));
    s.hand(h, p(0.6, 0.5), 500);
    win::push(Ev::Release(h, Button::Left, s.at.0, s.at.1));
    s.roll(400);
    key(&mut s.a, VK_RETURN);
    s.roll(1600);
    s.presses(Part::Save);
    s.off();
    s.hand(0, on(0, 0.6, 0.6), 500);
    s.roll(2300);
    assert!(s.a.floating().is_empty());
    s.takes(on(0, 0.45, 0.2), on(0, 0.75, 0.6), 400);
    s.roll(1300);
    s.presses(Part::Pin);
    s.roll(500);
    let f = s.a.floating()[0].clone();
    s.hand(f.input, (f.there.cx() as i32, f.there.cy() as i32), 350);
    win::push(Ev::Press(f.input, Button::Left, s.at.0, s.at.1));
    s.hand(f.input, on(1, 0.45, 0.45), 1000);
    s.roll(200);
    win::push(Ev::Release(0, Button::Left, s.at.0, s.at.1));
    s.roll(600);
    win::push(Ev::Move(f.input, s.at.0, s.at.1));
    s.roll(700);
    s.presses(Part::Remove);
    s.roll(1700);
    s.cut();
    assert!(s.a.floating().is_empty() && s.a.work.is_empty());
}
/// From close by and in its own size: new, pinned with the pointer on it, and a tiny one.
#[test]
#[ignore = "needs a desktop; makes pictures"]
fn the_pop_up_close() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let light = std::env::var_os("LIGHT").is_some();
    let k: f32 = std::env::var("SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.5);
    let screen = Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: (1100.0 * k) as i32, h: (720.0 * k) as i32, scale: k, primary: true };
    let (a, _queue) = dressed(vec![screen], light);
    let name = |s: &str| format!("popup-{s}{}", if light { "-light" } else { "" });
    let mut s = Set::new(a, 1.0);
    let m = s.all[0].clone();
    let on = |x: f32, y: f32| (m.x + (m.w as f32 * x) as i32, m.y + (m.h as f32 * y) as i32);
    s.takes(on(0.04, 0.2), on(0.66, 0.8), 100);
    s.roll(400);
    s.still(&name("flies"));
    s.roll(2000);
    s.still(&name("new"));
    s.presses(Part::Pin);
    s.roll(600);
    let f = s.a.floating()[0].clone();
    s.hand(f.input, (f.there.cx() as i32, f.there.cy() as i32), 100);
    win::push(Ev::Press(f.input, Button::Left, s.at.0, s.at.1));
    s.hand(0, on(0.6, 0.5), 300);
    s.roll(200);
    win::push(Ev::Release(0, Button::Left, s.at.0, s.at.1));
    s.roll(700);
    let give = s.a.float_part(f.id, Part::Give);
    win::push(Ev::Move(f.input, give.0, give.1));
    s.roll(700);
    s.still(&name("hover-pinned"));
    s.presses(Part::Save);
    s.roll(700);
    s.still(&name("saved"));
    s.presses(Part::Close);
    s.roll(400);
    for (n, to) in [("tiny", (0.09, 0.24)), ("wide", (0.93, 0.24))] {
        s.takes(on(0.04, 0.2), on(to.0, to.1), 100);
        s.roll(1900);
        s.still(&name(n));
        if n == "wide" {
            // Two more on it.
            s.takes(on(0.1, 0.3), on(0.5, 0.7), 100);
            s.roll(1500);
            s.still(&name("stack"));
        } else {
            s.presses(Part::Close);
            s.roll(400);
        }
    }
}

/// The tools below pictures of every shape. `ON=1440x2560x1.25` is another screen, `LIGHT` the light theme; `FILMS` writes one of them being
/// opened, drawn on and closed instead of the stills.
#[test]
#[ignore = "needs a desktop; writes pictures"]
fn the_tools_lie_below_a_picture() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (light, films) = (std::env::var_os("LIGHT").is_some(), std::env::var_os("FILMS").is_some());
    let on = std::env::var("ON").unwrap_or("2560x1440x1.25".into());
    let v: Vec<f32> = on.split('x').map(|n| n.parse().unwrap()).collect();
    let (w, h, k) = (v[0] as i32, v[1] as i32, v[2]);
    let (a, _queue) = dressed(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w, h, scale: k, primary: true }], light);
    let mut s = Set::new(a, if films { 0.5 } else { 0.75 });
    let at = |x: f32, y: f32| (-30000 + (w as f32 * x) as i32, -20000 + (h as f32 * y) as i32);
    let all = [("window", (0.039, 0.05), (0.62, 0.77)), ("whole", (0.0, 0.0), (0.9999, 0.9999)), ("tall", (0.3, 0.0), (0.42, 0.9999)), ("tiny", (0.05, 0.3), (0.08, 0.33))];
    for (name, from, to) in all.into_iter().take(if films { 1 } else { 4 }) {
        s.takes(at(from.0, from.1), at(to.0, to.1), 100);
        s.roll(1500);
        if films {
            s.film("outils-dessous");
            s.roll(500);
        }
        s.presses(Part::Edit);
        s.roll(1100);
        let view = s.a.work.view().unwrap().0;
        let p = |x: f32, y: f32| (-30000 + (view.x + view.w * x) as i32, -20000 + (view.y + view.h * y) as i32);
        let goes = |s: &mut Set, act: Act, time: u64| {
            let (h, x, y) = button(&s.a, 0, &act).unwrap();
            s.hand(h, (x, y), time);
        };
        let draws = |s: &mut Set, pen: Pen, from: (i32, i32), to: (i32, i32), time: u64| {
            goes(s, Act::Shoot(Shooting::Pen(pen)), time);
            let h = s.at;
            s.click(s.a.screens[0].input, Button::Left);
            assert_eq!(h, s.at);
            let h = s.sheet();
            s.hand(h, from, time);
            win::push(Ev::Press(h, Button::Left, s.at.0, s.at.1));
            s.hand(h, to, time);
            win::push(Ev::Release(h, Button::Left, s.at.0, s.at.1));
            s.roll(120);
        };
        let time = if films { 420 } else { 60 };
        draws(&mut s, Pen::Ring, p(0.1, 0.3), p(0.6, 0.55), time);
        if films {
            draws(&mut s, Pen::Arrow, p(0.8, 0.85), p(0.58, 0.58), time);
            draws(&mut s, Pen::Crop, p(0.999, 0.999), p(0.9, 0.7), time);
            s.roll(300);
            goes(&mut s, Act::Shoot(Shooting::Pen(Pen::Take)), time);
            s.click(s.a.screens[0].input, Button::Left);
            s.roll(700);
            goes(&mut s, Act::Shoot(Shooting::Keep), time);
            s.click(s.a.screens[0].input, Button::Left);
            s.roll(1500);
            return s.cut();
        }
        goes(&mut s, Act::Shoot(Shooting::Pen(Pen::Marker)), 60);
        s.roll(800);
        s.still(&format!("{name}-{}{}", on.replace('.', ","), if light { "-light" } else { "" }));
        key(&mut s.a, VK_ESCAPE);
        key(&mut s.a, VK_ESCAPE);
        s.roll(900);
        s.presses(Part::Remove);
        s.off();
        s.roll(900);
    }
}
