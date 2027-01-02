// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar opens for its tools and turns into one of them, filmed off stage at its true speed.
//!
//! `SMOOTH_FILM=<folder> cargo test -p smooth-shell toolbox_film -- --ignored --nocapture`, one test at a time.
use crate::guise::Guise;
use crate::overlay::{Overlay, Shown, Slot};
use crate::reel::{on_stage, Camera, Frame};
use crate::shoot::{Aim, Said};
use crate::state::*;
use crate::views::topic;
use smooth_compose::Gfx;
use smooth_core::color::rgb;
use smooth_core::config::{Glass, Island};
use smooth_core::zones::Ready;
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use std::time::Instant;
use windows_numerics::{Vector2, Vector3};

const SCALE: f32 = 1.5;
pub struct Set {
    pub o: Overlay,
    pub st: State,
    camera: Camera,
    pub size: (usize, usize),
    pub film: Vec<Frame>,
}
impl Set {
    pub fn new(dark: bool, set: impl FnOnce(&mut State)) -> Set {
        smooth_core::i18n::set_language("fr");
        crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut st = crate::render::demo(dark, None, Some(rgb(0xffd978)));
        crate::render::pick(&mut st, "toolbox").unwrap();
        st.cfg.look.glass = Glass::Solid;
        set(&mut st);
        let gfx = Gfx::new().unwrap();
        let size = (1920usize, 108usize);
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: size.0 as i32, h: 1080, scale: SCALE, primary: true };
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        for _ in 0..3 {
            o.refresh(&st, Motion::default(), &Shown::default(), topic::ALL).unwrap();
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k, None).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
        }
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3 { X: 0.0, Y: size.1 as f32 - 1080.0, Z: 0.0 }).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        let mut s = Set { o, st, camera: Camera::new(stage).unwrap(), size, film: vec![] };
        s.roll(1500);
        s.film.drain(..s.film.len().saturating_sub(1));
        s
    }
    pub fn roll(&mut self, time: u64) {
        let o = &mut self.o;
        self.camera.roll(time, &mut self.film, || _ = o.tick(Instant::now())).unwrap();
    }
    pub fn then(&mut self, time: u64, f: impl FnOnce(&mut State)) {
        f(&mut self.st);
        self.o.refresh(&self.st, Motion::default(), &Shown::default(), topic::VIEW).unwrap();
        self.roll(time);
    }
    /// How many bytes differ clearly between two pictures, in these columns.
    fn far(&self, a: usize, b: usize, (from, to): (usize, usize)) -> usize {
        let row = self.size.0 * 4;
        let part = |f: usize, y: usize| &self.film[f].px[y * row + from * 4..y * row + to * 4];
        (0..self.size.1).map(|y| part(a, y).iter().zip(part(b, y)).filter(|(a, b)| a.abs_diff(**b) > 6).count()).sum()
    }
    /// The left and the right end of the bar in this picture.
    fn ends(&self, n: usize) -> (usize, usize) {
        let y = self.size.1 / 2;
        let solid = |x: &usize| self.film[n].px[(y * self.size.0 + x) * 4 + 3] > 250;
        ((0..self.size.0).find(solid).unwrap_or(0), (0..self.size.0).rev().find(solid).unwrap_or(0))
    }
    fn write(&self, name: &str, light: bool) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let ground: [u32; 3] = if light { [235, 230, 226] } else { [58, 40, 30] };
        let mut all = [self.size.0 as u32, self.size.1 as u32, self.film.len() as u32].map(u32::to_le_bytes).concat();
        let start = self.film.get(1).map_or(0.0, |f| f.ms);
        for f in &self.film {
            all.extend((f.ms - start).to_le_bytes());
            all.extend(f.px.as_chunks::<4>().0.iter().flat_map(|p| {
                let a = 255 - p[3] as u32;
                [0, 1, 2].map(|i| (p[i] as u32 + ground[i] * a / 255).min(255) as u8).into_iter().chain([255])
            }));
        }
        std::fs::write(std::path::Path::new(&dir).join(name).with_extension("raw"), all).unwrap();
    }
}
fn open(st: &mut State) {
    st.toolbox.open = Some(1);
}
fn shut(st: &mut State) {
    st.toolbox.open = None;
}
/// In every kind of bar the button and all that is before it stay where they are, from the first picture to the last.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_bar_opens_for_its_tools() {
    on_stage();
    for (name, ready) in [("unfold", None), ("unfold-spread", Some(Ready::ALL[1])), ("unfold-sides", Some(Ready::ALL[2]))] {
        let mut s = Set::new(true, |st| {
            if let Some(r) = ready {
                st.cfg.bar.row.ready(r);
            }
        });
        let at = s.o.surface(Slot::Bar(Island::Toolbox)).unwrap().rect;
        s.then(900, open);
        let n = s.film.len();
        s.then(700, shut);
        let before = crate::views::toolbox::before(&s.st, 1);
        // The button without its ground, and what is on its other side.
        let button = (((at.x + 9.0) * SCALE) as usize, ((at.x + 27.0) * SCALE) as usize);
        let still = if before { (button.0, s.size.0 - 200) } else { (((at.x - 180.0) * SCALE) as usize, ((at.x - 6.0) * SCALE) as usize) };
        let worst = (0..s.film.len()).map(|i| s.far(0, i, still)).max().unwrap();
        let ground = (0..s.film.len()).map(|i| s.far(0, i, button)).max().unwrap();
        println!("{name}: {} pictures, {worst} bytes move beside the button, {ground} on it, ends {:?} {:?}", s.film.len(), s.ends(0), s.ends(n - 1));
        s.write(name, false);
        assert!(s.film.len() > 40);
        if !before {
            assert_eq!(worst, 0, "{name}");
        }
        let far = s.far(0, s.film.len() - 1, (0, s.size.0));
        assert!(far < 40, "{name} is not as it was: {far}");
    }
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_bar_turns_into_a_tool() {
    on_stage();
    for (name, light, ready) in [("guise", false, None), ("guise-light", true, None), ("guise-spread", false, Some(Ready::ALL[1]))] {
        let mut s = Set::new(!light, |st| {
            if let Some(r) = ready {
                st.cfg.bar.row.ready(r);
            }
        });
        s.then(700, open);
        s.then(800, |st| {
            shut(st);
            st.guise = Some((1, Guise::Pick));
        });
        s.then(400, |st| st.shoot.aim = Aim::Text);
        s.then(700, |st| st.guise = Some((1, Guise::Edit)));
        s.then(900, |st| {
            st.shoot.said = Some(Said::Text("La boucle fait 9 km, avec 310 m de montée. Comptez trois heures avec les pauses.".into()));
            st.guise = Some((1, Guise::Say));
        });
        s.then(900, |st| st.guise = None);
        s.write(name, light);
        let far = s.far(0, s.film.len() - 1, (0, s.size.0));
        println!("{name}: {} pictures, {far} bytes are not as they were", s.film.len());
        assert!(far < 40, "{name}: {far}");
        assert!(s.o.surface(Slot::Guise).is_none());
    }
}
