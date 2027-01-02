// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The moving words as Windows really draws them, at the moments the approved design was photographed at. `SMOOTH_FILM` is the folder for the
//! pictures. The window lies far beyond all screens.
use super::line::{wave, Ink, Line};
use crate::film::shot;
use smooth_compose::letters::Letters;
use smooth_compose::Gfx;
use smooth_core::color::{rgb, Color};
use smooth_platform::image::{save_png, Pixels};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// What is said in the design, when, and how many characters are sure.
pub const SAID: [(u64, &str, usize); 14] = [
    (300, "on", 0),
    (560, "on arrive", 0),
    (960, "on arrive plutot", 3),
    (1330, "on arrive plutôt vers", 10),
    (1650, "on arrive plutôt vers dix", 17),
    (1900, "on arrive plutôt vers dix-sept", 17),
    (2230, "on arrive plutôt vers dix-sept heures", 22),
    (3050, "On arrive plutôt vers 17 h.", 99),
    (3650, "On arrive plutôt vers 17 h. tu", 28),
    (3860, "On arrive plutôt vers 17 h. tu peux", 28),
    (4200, "On arrive plutôt vers 17 h. tu peux prendre", 28),
    (4430, "On arrive plutôt vers 17 h. tu peux prendre du", 36),
    (4690, "On arrive plutôt vers 17 h. tu peux prendre du pin", 44),
    (5600, "On arrive plutôt vers 17 h. Tu peux prendre du pain ?", 99),
];
pub const LOUD: [(u64, f32); 5] = [(0, 0.05), (180, 0.85), (2480, 0.12), (3500, 0.9), (4950, 0.06)];
pub const LIFTS: u64 = 7600;
pub const TIMES: [u64; 22] = [380, 420, 480, 560, 1000, 1100, 1410, 1450, 1500, 1580, 3090, 3120, 3150, 3180, 3210, 3260, 5640, 5690, 5740, 5800, 7640, 7700];

pub const INK: Ink = Ink { text: Color::WHITE, warm: rgb(0xffd978), light: 1.0 };

struct Stage {
    window: isize,
    input: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
}
fn stage(gfx: &Gfx, w: i32, h: i32) -> Result<Stage> {
    unsafe {
        // The same windows the bar has: only these are drawn where nobody can see them.
        let (show, input) = crate::win::pair(-20000, -20000, w, h)?;
        let win = smooth_platform::util::hwnd(show);
        let _ = ShowWindow(win, SW_SHOWNA);
        let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(win, false)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        Ok(Stage { window: show, input, _target: target, root })
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        crate::win::destroy(self.input);
        crate::win::destroy(self.window);
    }
}
fn turn(until: Instant) {
    unsafe {
        let mut m = MSG::default();
        while Instant::now() < until {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            std::thread::sleep(Duration::from_micros(400));
        }
    }
}

#[test]
#[ignore = "needs a desktop; makes pictures"]
fn the_words_as_they_come() -> Result<()> {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return Ok(()) };
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
    };
    crate::win::register()?;
    let gfx = Gfx::new()?;
    let k = 1.5;
    let (w, h) = ((590.0 * k) as i32, (46.0 * k) as i32);
    let s = stage(&gfx, w, h)?;
    let ground = gfx.layer()?;
    ground.paint(590.0, 46.0, k, |p| p.fill(p.area(), 14.0, rgb(0x0b0b0c)))?;
    s.root.Children()?.InsertAtTop(&ground.visual)?;
    let t = Instant::now();
    let letters = Rc::new(Letters::new(&gfx, super::line::SIZE, k, INK.text, INK.warm)?);
    println!("the letters got ready in {:?}", t.elapsed());
    turn(Instant::now() + Duration::from_millis(300));
    let began = Instant::now();
    let still = std::env::var_os("SMOOTH_STILL").is_some();
    let mut wave = wave(&gfx, (16.0, 9.0), k, INK, began)?;
    let mut line = Line::new(&gfx, letters, (86.0, 0.0), k, INK, still, began)?;
    s.root.Children()?.InsertAtTop(&wave.visual)?;
    s.root.Children()?.InsertAtTop(&line.visual)?;
    println!("the line in {:?}", began.elapsed());
    let at = |ms: u64| began + Duration::from_millis(ms);
    // Whatever happens, in order. What it takes us is the only thing that could make a picture late.
    enum Do {
        Say(&'static str, usize),
        Loud(f32),
        Lift,
        Shoot(u64),
    }
    let mut all: Vec<(u64, Do)> = SAID.iter().map(|s| (s.0, Do::Say(s.1, s.2))).collect();
    all.extend((0..270).map(|i| i * 33).map(|t| (t, Do::Loud(if t >= LIFTS { 0.0 } else { LOUD.iter().rev().find(|l| l.0 <= t).unwrap().1 }))));
    all.push((LIFTS, Do::Lift));
    all.extend(TIMES.iter().map(|t| (*t, Do::Shoot(*t))));
    all.sort_by_key(|a| a.0);
    let (mut costs, mut late) = (vec![], Duration::ZERO);
    let mut next = None;
    for (ms, what) in all {
        turn(at(ms));
        let t = Instant::now();
        if next.is_some_and(|n| n <= t) {
            next = line.tick(t)?;
        }
        match what {
            Do::Say(text, sure) => {
                line.say(text, sure, t)?;
                costs.push(t.elapsed());
                next = line.tick(t)?;
            }
            Do::Loud(l) => {
                wave.loud(l, t)?;
                line.loud(l, ms < LIFTS, t)?;
            }
            Do::Lift => line.lift(t)?,
            Do::Shoot(n) => {
                late = late.max(t - at(ms));
                let bgra = shot(s.window, w, h);
                save_png(&std::path::Path::new(&dir).join(format!("{n:05}.png")), &Pixels { w: w as u32, h: h as u32, bgra })?;
            }
        }
    }
    println!("a change of the text took {:?}; the latest picture was {late:?} late", costs);
    turn(Instant::now() + Duration::from_millis(700));
    line.tick(Instant::now())?;
    assert_eq!(line.pieces(), 0);
    assert!(wave.is_still());
    Ok(())
}

/// All of the bar at the same moments: how it turns into the dictation, the words, and how it is a bar again. Pictures as the
/// compositor makes them, as many as the screen shows, off stage.
#[test]
#[ignore = "needs a desktop; makes pictures"]
fn the_whole_bar() {
    use crate::dictation::{Face, Voice};
    use crate::guise::Guise;
    use crate::toolbox_film::Set;
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    crate::reel::on_stage();
    let light = std::env::var_os("SMOOTH_LIGHT").is_some();
    let mut s = Set::new(!light, |_| {});
    let (first, began) = (s.film.len(), Instant::now());
    // The bar turns first, and the words begin when it has. In the design both began together.
    const TURNS: u64 = 700;
    s.then(20, |st| {
        st.voice = Voice { live: true, ..Default::default() };
        st.guise = Some((1, Guise::Dictate(Face::Talk)));
    });
    let mut next = SAID.iter().peekable();
    let (mut lifted, mut back, mut costs) = (false, false, vec![]);
    loop {
        let now = Instant::now();
        let ms = (now - began).as_millis() as u64;
        if ms > TURNS + LIFTS + 1000 {
            break;
        }
        if let Some((_, text, sure)) = next.next_if(|w| ms >= TURNS + w.0) {
            (s.st.voice.text, s.st.voice.sure) = (text.to_string(), *sure);
            s.o.voice_words(&s.st, now).unwrap();
            costs.push(now.elapsed());
        }
        if !lifted {
            let at = ms.saturating_sub(TURNS);
            s.o.voice_loud(LOUD.iter().rev().find(|l| l.0 <= at).unwrap().1, now).unwrap();
        }
        if !lifted && ms >= TURNS + LIFTS {
            lifted = true;
            s.o.voice_lifts(now).unwrap();
        }
        if !back && ms >= TURNS + LIFTS + crate::dictation::LIFTS {
            back = true;
            s.then(0, |st| st.guise = None);
        }
        s.roll(25);
    }
    println!("{} pictures in {:?}; changes of the text took {costs:?}", s.film.len() - first, began.elapsed());
    let mut gaps: Vec<_> = s.film[first..].windows(2).map(|w| w[1].ms - w[0].ms).collect();
    gaps.sort_by(f32::total_cmp);
    println!("between two pictures: {:.1} ms in the middle, {:.1} ms at 99 of 100, {:.1} ms at most", gaps[gaps.len() / 2], gaps[gaps.len() * 99 / 100], gaps[gaps.len() - 1]);
    // There are pictures only when something moves, so the first one is of the first moment.
    let from = s.film[first].ms as f64;
    let (w, h) = s.size;
    let ground: [u32; 3] = if light { [235, 230, 226] } else { [58, 40, 30] };
    let turning = (0..6).map(|i| i * 60).chain([400, 640]).map(|t| ("in", t));
    let words = TIMES.iter().map(|t| ("word", TURNS + t));
    let after = (1..8).map(|i| ("out", TURNS + LIFTS + 60 * i)).chain([("out", TURNS + LIFTS + 900)]);
    for (kind, t) in turning.chain(words).chain(after) {
        let f = s.film.iter().min_by(|a, b| (a.ms as f64 - from - t as f64).abs().total_cmp(&(b.ms as f64 - from - t as f64).abs())).unwrap();
        let bgra: Vec<u8> =
            f.px.as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let a = 255 - p[3] as u32;
                    [0, 1, 2].map(|i| (p[i] as u32 + ground[i] * a / 255).min(255) as u8).into_iter().chain([255])
                })
                .collect();
        let shown = if kind == "word" { t - TURNS } else { t };
        save_png(&std::path::Path::new(&dir).join(format!("{kind}-{shown:05}.png")), &Pixels { w: w as u32, h: h as u32, bgra }).unwrap();
    }
    assert!(s.o.surface(crate::overlay::Slot::Guise).is_none());
}
