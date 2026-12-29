// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the faces really look like as they move, filmed off stage as in `reel.rs`: opening, a new minute, a new hour.
//!
//! `SMOOTH_FILM=<folder> SMOOTH_ONLY=Dial cargo test -p smooth-shell clock::film -- --ignored --nocapture --test-threads=1`
use super::SHIFT;
use crate::overlay::{Overlay, Panel, Shown, Slot};
use crate::reel::{on_stage, Camera, Frame};
use crate::state::State;
use crate::views::topic;
use smooth_compose::Gfx;
use smooth_core::config::Face;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::image::{save_png, Pixels};
use smooth_platform::util::{local_exact, Monitor};
use std::time::Instant;
use windows_numerics::{Vector2, Vector3};

const SCALE: f32 = 1.5;
/// The clock's part of the panel, in pixels.
const SIZE: (usize, usize) = (548, 477);

/// The panel open off stage, and somebody who looks at the clock in it.
struct Stage {
    o: Overlay,
    shown: Shown,
    st: State,
    motion: Motion,
    camera: Camera,
    size: (usize, usize),
    /// It lives as long as what was made with it.
    _gfx: std::rc::Rc<Gfx>,
}
impl Stage {
    /// It is `time` o'clock as the panel opens.
    fn new(face: Face, time: f64, motion: Motion) -> Stage {
        Stage::of("home", rect(0.0, 0.0, SIZE.0 as f32 / SCALE, SIZE.1 as f32 / SCALE), face, time, motion)
    }
    /// What is within `part` of a panel by its name in `render.rs`.
    fn of(name: &str, part: Rect, face: Face, time: f64, motion: Motion) -> Stage {
        let (local, ms) = local_exact();
        SHIFT.set(time - (local.rem_euclid(86400) as f64 + ms as f64 / 1000.0));
        let mut st = crate::render::demo(true, None, None);
        let what = crate::render::pick(&mut st, name).unwrap().remove(0);
        (st.cfg.home.face, st.cfg.weather.town) = (face, None);
        st.now = st.today().at(0) + time as i64;
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1500, h: 900, scale: SCALE, primary: true };
        let gfx = Gfx::new().unwrap();
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        let mut shown = Shown::default();
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: part.w * SCALE, Y: part.h * SCALE }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        shown.panel = Some(Panel { what, monitor: 1, from: rect(400.0, 540.0, 200.0, 48.0) });
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        let r = [Slot::Pop, Slot::Sheet].into_iter().find_map(|s| o.surface(s)).unwrap().rect.offset(part.x, part.y);
        root.SetOffset(Vector3 { X: -(r.x * SCALE).round(), Y: -(r.y * SCALE).round(), Z: 0.0 }).unwrap();
        Stage { size: ((part.w * SCALE) as usize, (part.h * SCALE) as usize), camera: Camera::new(stage).unwrap(), o, shown, st, motion, _gfx: gfx }
    }
    /// The pointer is at `p` of the panel.
    fn point(&mut self, p: Option<(f32, f32)>) {
        let r = self.o.surface(Slot::Pop).unwrap().rect;
        self.o.with(&self.st, self.motion, Slot::Pop, |cx, s| s.point_clock(cx, p.map(|p| (r.x + p.0, r.y + p.1)))).unwrap().unwrap();
    }
    fn change(&mut self, to: Face) {
        self.st.cfg.home.face = to;
        self.o.refresh(&self.st, self.motion, &self.shown, topic::ALL).unwrap();
    }
    /// A picture for each of `at`, in milliseconds from now.
    fn shoot(&mut self, at: &[u64]) -> Vec<Frame> {
        let (mut out, mut last) = (vec![], 0);
        for t in at {
            let mut film = vec![];
            let tick = || {
                let _ = self.o.tick(Instant::now());
            };
            self.camera.roll(t - last, &mut film, tick).unwrap();
            last = *t;
            out.extend(film.pop());
        }
        out
    }
}
fn sheet(name: &str, film: &[Frame], cols: usize) {
    sheet_of(name, film, cols, SIZE);
}
fn sheet_of(name: &str, film: &[Frame], cols: usize, (w, h): (usize, usize)) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let (all_w, all_h) = ((w + 8) * cols - 8, (h + 8) * film.len().div_ceil(cols) - 8);
    let mut bgra = [60u8, 60, 60, 255].repeat(all_w * all_h);
    for (n, f) in film.iter().enumerate() {
        let (ox, oy) = (n % cols * (w + 8), n / cols * (h + 8));
        for y in 0..h {
            for x in 0..w {
                let (i, to) = ((y * w + x) * 4, ((oy + y) * all_w + ox + x) * 4);
                let k = 1.0 - f.px[i + 3] as f32 / 255.0;
                (0..3).for_each(|c| bgra[to + c] = (f.px[i + c] as f32 + [38.0, 30.0, 26.0][c] * k) as u8);
            }
        }
    }
    save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), &Pixels { w: all_w as u32, h: all_h as u32, bgra }).unwrap();
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn one_after_the_other() {
    on_stage();
    let mut s = Stage::new(Face::Dial, 36000.0 + 8.0 * 60.0 + 22.0, Motion::default());
    s.shoot(&[1200]);
    s.change(Face::Ring);
    sheet("change", &s.shoot(&[30, 80, 140, 220, 340, 700]), 3);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn faces() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
    let h = |h: i32, m: i32, s: f64| (h * 3600 + m * 60) as f64 + s;
    for f in Face::ALL.iter().filter(|f| only.is_empty() || only.split(',').any(|o| o == format!("{f:?}"))) {
        let on = Motion::default();
        sheet(&format!("{f:?}-opens"), &Stage::new(*f, h(16, 28, 37.0), on).shoot(&[60, 160, 280, 420, 600, 850, 1200, 1700, 2400]), 3);
        // The last moment of an hour that has two digits more to turn.
        sheet(&format!("{f:?}-turns"), &Stage::new(*f, h(19, 59, 57.0), on).shoot(&[2700, 3080, 3200, 3350, 3600, 4400]), 3);
        sheet(&format!("{f:?}-still"), &Stage::new(*f, h(9, 41, 12.4), Motion { reduced: true, ..on }).shoot(&[500, 700, 1700]), 3);
    }
}

/// After half a minute the hands are where those of a clock are that has only just begun.
#[test]
#[ignore = "needs a desktop; measures"]
fn a_face_keeps_time() {
    on_stage();
    let on = Motion::default();
    let time = 36000.0 + 8.0 * 60.0 + 12.0;
    // By now somebody has looked how fast the compositor's clock goes: the first one that runs sees to that.
    drop(Stage::new(Face::Dial, time, on).shoot(&[9500]));
    println!("the clock of the compositor goes {:.4} times as fast as ours", smooth_compose::pace::pace());
    assert!(smooth_compose::pace::known());
    let mut old = Stage::new(Face::Dial, time, on);
    let begun = Instant::now();
    old.shoot(&[25000]);
    let mut new = Stage::new(Face::Dial, time + begun.elapsed().as_secs_f64(), on);
    new.shoot(&[2500]);
    let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).filter(|(a, b)| a.abs_diff(**b) > 60).count();
    // Half a second later the same one, to know what a hand that is wrong looks like.
    let (a, b) = (old.shoot(&[30]).remove(0), new.shoot(&[30]).remove(0));
    let (apart, half) = (far(&a, &b), far(&new.shoot(&[500]).remove(0), &b));
    sheet("Dial-after-a-while", &[a, b], 2);
    println!("{apart} numbers differ, and half a second makes {half}");
    assert!(half > 100 && apart * 4 < half, "it does not keep time");
}

/// The looks in the settings: the chosen one runs, somebody points at three others one after the other, and goes away again.
#[test]
#[ignore = "needs a desktop; writes films"]
fn choosing_one() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    let mut s = Stage::of("settings-home", rect(240.0, 104.0, 620.0, 244.0), Face::Dial, 36000.0 + 8.0 * 60.0 + 22.0, Motion::default());
    let mut film = s.shoot(&[1200, 1450]);
    for f in [Some(Face::Flaps), Some(Face::Course), Some(Face::Words), None] {
        s.st.over = f.map(crate::state::Over::Face);
        s.o.refresh(&s.st, s.motion, &s.shown, topic::ALL).unwrap();
        film.extend(s.shoot(&[90, 1500]));
    }
    sheet_of("Settings", &film, 2, s.size);
}

/// Along the way of the sun by day and by night, and away again.
#[test]
#[ignore = "needs a desktop; writes films"]
fn pointing_at_the_sky() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    for (name, time) in [("day", 16.5), ("night", 23.7)] {
        let mut s = Stage::new(Face::Course, time * 3600.0, Motion::default());
        let mut film = s.shoot(&[2000]);
        // From the left end of the half circle to the right one.
        for u in [0.03f32, 0.2, 0.5, 0.97] {
            let (y, x) = (u * std::f32::consts::PI).sin_cos();
            s.point(Some((182.5 - x * 152.0, 252.0 - y * 152.0)));
            film.extend(s.shoot(&[60, 700]));
        }
        s.point(None);
        film.extend(s.shoot(&[90, 700]));
        sheet(&format!("Course-points-{name}"), &film, 4);
    }
}

/// How long the graphics card works for a face, by the counters of Windows for its compositor, which draws the user's desktop at the same time.
/// So the faces take turns, and between them comes a panel in which nothing moves. About six minutes for ten faces:
/// `cargo test -p smooth-shell --profile fast what_faces_cost_to_draw -- --ignored --nocapture`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_faces_cost_to_draw() {
    use std::io::{BufRead, BufReader, Write};
    // One alone is less than what the desktop does from one second to the next.
    const MANY: usize = 8;
    // Every engine of every card, in tenths of a microsecond.
    const ASK: &str = "$d = (Get-Process dwm)[0].Id; $c = [Diagnostics.PerformanceCounterCategory]::new('GPU Engine'); while ([Console]::In.ReadLine() -ne $null) { $s = $c.ReadCategory()['Running Time']; $n = 0.0; foreach ($k in $s.Keys) { if ($k -like \"pid_$($d)_*\") { $n += $s[$k].RawValue } }; [Console]::Out.WriteLine([string][long]$n) }";
    let mut ps =
        std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", ASK]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let (mut ask, mut hear) = (ps.stdin.take().unwrap(), BufReader::new(ps.stdout.take().unwrap()));
    let mut worked = || {
        let mut l = String::new();
        writeln!(ask).unwrap();
        hear.read_line(&mut l).unwrap();
        (l.trim().parse::<f64>().unwrap() / 1e4, Instant::now())
    };
    on_stage();
    let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
    let on = Motion::default();
    let mut all = vec![("nothing moves".to_string(), Face::Dial, Motion { reduced: true, ..on })];
    all.extend(Face::ALL.iter().map(|f| (format!("{f:?}"), *f, on)).filter(|f| only.is_empty() || only.split(',').any(|o| o == f.0)));
    let mut got = vec![vec![]; all.len()];
    for round in 0..4 {
        for i in 0..all.len() {
            // Not always after the same one.
            let i = (i * if round % 2 == 0 { 1 } else { all.len() - 1 } + round) % all.len();
            let s: Vec<Stage> = (0..MANY).map(|_| Stage::new(all[i].1, 36000.0 + 512.0, all[i].2)).collect();
            let s: Vec<&Camera> = s.iter().map(|s| &s.camera).collect();
            Camera::watch(&s, 2000).unwrap();
            let was = worked();
            let n = Camera::watch(&s, 5000).unwrap();
            let is = worked();
            let seconds = (is.1 - was.1).as_secs_f64();
            got[i].push(((is.0 - was.0) / seconds / MANY as f64, n as f64 / seconds / MANY as f64));
        }
    }
    drop(ask);
    let _ = ps.wait();
    for (f, mut g) in all.iter().zip(got) {
        let each = g.iter().map(|g| format!("{:.2}", g.0)).collect::<Vec<_>>().join(" ");
        g.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{:<14}| card {:>6.2} ms/s | {:>4.0} pictures a second | each {each}, with an eighth of what the desktop takes", f.0, (g[1].0 + g[2].0) / 2.0, g[1].1);
    }
}
