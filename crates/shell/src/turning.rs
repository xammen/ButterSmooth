// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the change to another theme really looks like, filmed off stage as in `reel.rs`. Every pixel goes from its old
//! colour to its new one and never past either, and all of them are equally far at any moment.
//!
//! `cargo test -p smooth-shell turning:: -- --ignored --nocapture --test-threads=1` writes sheets to the folder in
//! `SMOOTH_FILM`.
use crate::overlay::{Overlay, Panel, Shown};
use crate::reel::{on_stage, Camera, Frame};
use crate::state::*;
use crate::views::topic;
use smooth_compose::Gfx;
use smooth_core::config::{Controls, Glass};
use smooth_core::rect;
use smooth_motion::Motion;
use smooth_platform::image::Pixels;
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows_numerics::{Vector2, Vector3};

struct Scene {
    o: Overlay,
    st: State,
    shown: Shown,
    camera: Camera,
    size: (usize, usize),
    motion: Motion,
}
impl Scene {
    fn new(name: &str, theme: &str) -> Scene {
        if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
            smooth_core::i18n::set_language("fr");
        }
        let mut st = crate::render::demo(true, None, None);
        let what = crate::render::pick(&mut st, name).unwrap().remove(0);
        st.field = None;
        if let Some(t) = &mut st.track {
            t.playing = false;
        }
        dress(&mut st, theme);
        let sheet = matches!(what, What::Settings(_));
        let (w, h) = if sheet { (880, 680) } else { (1100, 760) };
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w, h, scale: 1.0, primary: true };
        let gfx = Gfx::new().unwrap();
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        let motion = Motion::default();
        // Without it the settings would be painted on glass, and there is nothing behind this stage.
        o.restyle(&st, motion, true, None, Duration::ZERO).unwrap();
        let mut shown = Shown::default();
        if sheet {
            o.fill(&st, motion, &what, topic::ALL).unwrap();
        } else {
            shown.panel = Some(Panel { what, monitor: 1, from: rect(800.0, h as f32 - 60.0, 160.0, 48.0) });
            o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        }
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: w as f32, Y: h as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3::default()).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        Scene { o, st, shown, camera: Camera::new(stage).unwrap(), size: (w as usize, h as usize), motion }
    }
    fn roll(&mut self, time: u64, film: &mut Vec<Frame>) {
        let o = &mut self.o;
        let tick = || {
            let _ = o.tick(Instant::now());
        };
        self.camera.roll(time, film, tick).unwrap();
    }
    /// As `App::recolour` does it.
    fn turn(&mut self, theme: &str) -> (Vec<Frame>, Duration) {
        let mut film = vec![];
        self.roll(900, &mut film);
        film.drain(..film.len().saturating_sub(1));
        dress(&mut self.st, theme);
        let t = Instant::now();
        self.o.restyle(&self.st, self.motion, true, None, self.motion.turn()).unwrap();
        if self.shown.panel.is_some() {
            self.o.refresh(&self.st, self.motion, &self.shown, topic::PLACES).unwrap();
        }
        let took = t.elapsed();
        self.roll(900, &mut film);
        let t = film.get(1).map_or(0.0, |f| f.ms);
        film.iter_mut().for_each(|f| f.ms -= t);
        (film, took)
    }
}
fn dress(st: &mut State, theme: &str) {
    let (id, way) = theme.split_once(' ').map_or((theme, false), |(id, _)| (id, true));
    st.cfg.look.wear(id);
    st.cfg.look.glass = Glass::Solid;
    // Only the colours are looked at then.
    if way {
        st.cfg.look.controls = Controls::Gauges;
    }
    st.pal = st.colours(&st.cfg.look);
}

/// Six moments of it side by side, on black: what is not covered is the screen behind.
fn sheet(name: &str, film: &[Frame], (w, h): (usize, usize)) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let list: Vec<&Frame> = [-1.0, 60.0, 120.0, 180.0, 240.0, 900.0].iter().map(|t| film.iter().rfind(|f| f.ms <= *t + 4.0).unwrap_or(&film[0])).collect();
    println!("{name}: sheet of {:?}", list.iter().map(|f| f.ms as i32).collect::<Vec<_>>());
    const COLS: usize = 3;
    let (all_w, all_h) = (w * COLS + 8 * (COLS - 1), h * 2 + 8);
    let mut bgra = [70u8, 70, 70, 255].repeat(all_w * all_h);
    for (n, f) in list.iter().enumerate() {
        let (ox, oy) = (n % COLS * (w + 8), n / COLS * (h + 8));
        for y in 0..h {
            for x in 0..w {
                let (i, to) = ((y * w + x) * 4, ((oy + y) * all_w + ox + x) * 4);
                let k = 1.0 - f.px[i + 3] as f32 / 255.0;
                (0..3).for_each(|c| bgra[to + c] = (f.px[i + c] as f32 + [38.0, 30.0, 26.0][c] * k) as u8);
            }
        }
    }
    smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), &Pixels { w: all_w as u32, h: all_h as u32, bgra }).unwrap();
}

/// How many pixels leave the way between their first and last colour, at worst, and by how much they are apart from each
/// other in how far they have come.
///
/// `across`: from dark to light. The edges of letters are mixed for what they lie on, so on the way through grey they are not
/// exactly between their two colours, which nobody sees.
fn judge(name: &str, film: &[Frame], across: bool) -> Result<(), String> {
    let (share, apart) = if across { (400, 0.12) } else { (2000, 0.06) };
    let (first, last) = (&film[0].px, &film.last().unwrap().px);
    let mut astray = (0, 0.0);
    let mut uneven = (0.0f32, 0.0);
    let mut steps = vec![];
    let mut was = 0.0;
    for f in &film[1..] {
        let (mut out, mut sum, mut squares, mut n) = (0, 0.0f64, 0.0f64, 0);
        for ((a, b), p) in first.iter().zip(last).zip(&f.px) {
            let (lo, hi) = (*a.min(b) as i32, *a.max(b) as i32);
            out += ((*p as i32) < lo - 5 || *p as i32 > hi + 5) as usize;
            if hi - lo > 60 {
                let t = (*p as f64 - *a as f64) / (*b as f64 - *a as f64);
                (sum, squares, n) = (sum + t, squares + t * t, n + 1);
            }
        }
        if out > astray.0 {
            astray = (out, f.ms);
        }
        let n = (n as f64).max(1.0);
        let mean = sum / n;
        let spread = (squares / n - mean * mean).max(0.0).sqrt() as f32;
        if spread > uneven.0 {
            uneven = (spread, f.ms);
        }
        steps.push(format!("{:.0}:{:.0}", f.ms, mean * 100.0));
        was = f32::max(was, mean as f32);
    }
    println!("{name}: {} frames, {} pixels astray at {:.0} ms, spread {:.3} at {:.0} ms", film.len(), astray.0, astray.1, uneven.0, uneven.1);
    println!("   way {}", steps.join(" "));
    if film.len() < 8 {
        return Err("it happens at once".into());
    }
    if astray.0 > first.len() / share {
        return Err(format!("{} pixels leave their way at {} ms", astray.0, astray.1));
    }
    if uneven.0 > apart {
        return Err(format!("some are ahead of others by {} at {} ms", uneven.0, uneven.1));
    }
    Ok(())
}
fn film(name: &str, view: &str, from: &str, to: &str, across: bool) {
    let mut last = Ok(());
    // A busy PC leaves out frames.
    for _ in 0..3 {
        let mut s = Scene::new(view, from);
        let (film, took) = s.turn(to);
        println!("{name}: painted in {} ms", took.as_millis());
        sheet(name, &film, s.size);
        last = judge(name, &film, across);
        if last.is_ok() {
            return;
        }
    }
    panic!("{name}: {}", last.unwrap_err());
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn controls() {
    on_stage();
    film("turn-controls", "quick", "butter gauges", "graphite gauges", false);
}
/// The theme brings another layout with it: the panel changes its shape and its colours in one movement, and at no moment
/// is it lighter than both. What was in it is gone before the other can be read.
#[test]
#[ignore = "needs a desktop; writes films"]
fn layouts() {
    on_stage();
    for (from, to) in [("graphite", "lime"), ("lime", "ember"), ("onyx", "butter")] {
        let mut s = Scene::new("quick", from);
        let (film, took) = s.turn(to);
        println!("{from} to {to}: painted in {} ms", took.as_millis());
        sheet(&format!("turn-{from}-{to}"), &film, s.size);
        let light: Vec<f64> = film.iter().map(|f| f.px.iter().map(|v| *v as f64).sum::<f64>() / f.px.len() as f64).collect();
        println!("   light {}", film.iter().zip(&light).map(|(f, l)| format!("{:.0}:{l:.1}", f.ms)).collect::<Vec<_>>().join(" "));
        let (a, b) = (light[0], *light.last().unwrap());
        assert!(film.len() > 8, "it happens at once");
        assert!(light.iter().all(|l| *l > a.min(b) - 6.0 && *l < a.max(b) + 1.0), "a flash");
    }
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn settings() {
    on_stage();
    film("turn-settings", "settings-general", "graphite", "paper", true);
}
/// The page with the gallery: the next theme comes to the middle while everything takes on its colours. Nothing in the
/// gallery is painted for that but the one that comes in at the side, and the light on the page never jumps.
#[test]
#[ignore = "needs a desktop; writes films"]
fn gallery() {
    on_stage();
    let mut s = Scene::new("settings-look", "graphite");
    let sheet_of = |s: &mut Scene| s.o.with(&s.st, s.motion, crate::overlay::Slot::Sheet, |cx, x| x.page.gallery(|g, _| g.state(cx.scale)).unwrap()).unwrap();
    let before = sheet_of(&mut s);
    assert_eq!(before.1, 1.0);
    let (film, took) = s.turn("onyx");
    let after = sheet_of(&mut s);
    println!("gallery: {} slides, then {}, changed in {} ms", before.0, after.0, took.as_millis());
    sheet("turn-gallery", &film, s.size);
    assert_eq!((after.0, after.1), (before.0 + 1, 2.0));
    let light = |f: &Frame| f.px.iter().map(|v| *v as f64).sum::<f64>() / f.px.len() as f64;
    let all: Vec<f64> = film.iter().map(light).collect();
    println!("   light {}", film.iter().zip(&all).map(|(f, l)| format!("{:.0}:{l:.1}", f.ms)).collect::<Vec<_>>().join(" "));
    assert!(film.len() > 12, "it happens at once");
    assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() < 6.0), "a flash");
    // Another theme while the last one is still on its way: it goes on from where it is.
    let (film, _) = s.turn("lime");
    sheet("turn-gallery-2", &film, s.size);
}
