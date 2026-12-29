// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Films of the chat as the compositor really moves it, off stage:
//! `SMOOTH_FILM=<folder> cargo test -p smooth-shell chat::film -- --ignored --nocapture`, one at a time.
use super::*;
use crate::overlay::{Overlay, Panel, Shown};
use crate::reel::{on_stage, Camera, Frame};
use smooth_compose::Gfx;
use smooth_core::color::rgb;
use smooth_core::config::{Glass, Island};
use smooth_core::rect;
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use windows_numerics::{Vector2, Vector3};

const W: usize = 1000;
const H: usize = 1000;

struct Reel {
    o: Overlay,
    st: State,
    camera: Camera,
    film: Vec<Frame>,
    /// How long the program had to work for what happened.
    took: Vec<f32>,
}
impl Reel {
    fn new(name: &str) -> Reel {
        if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
            smooth_core::i18n::set_language("fr");
        }
        let mut st = crate::render::demo(true, None, Some(rgb(0xffd87a)));
        st.cfg.look.glass = Glass::Solid;
        crate::render::pick(&mut st, name).unwrap();
        st.cfg.bar.order = vec![Island::Chat, Island::Status];
        let gfx = Gfx::new().unwrap();
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: W as i32, h: H as i32, scale: 1.0, primary: true };
        let (o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: W as f32, Y: H as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3::default()).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        Reel { o, st, camera: Camera::new(stage).unwrap(), film: vec![], took: vec![] }
    }
    fn show(&mut self, open: bool) {
        let t = Instant::now();
        let panel = open.then(|| Panel { what: What::Chat, monitor: 1, from: rect(470.0, 944.0, 48.0, 48.0) });
        self.o.refresh(&self.st, Motion::default(), &Shown { panel, ..Default::default() }, topic::ALL).unwrap();
        self.took.push(t.elapsed().as_secs_f32() * 1e3);
    }
    fn write(&mut self, s: &str) {
        let c = &mut self.st.chat;
        let id = c.open.clone().unwrap();
        c.talk_mut(&id).unwrap().messages.last_mut().unwrap().text += s;
        c.turn += 1;
        let t = Instant::now();
        let slot = [Slot::Sheet, Slot::Pop].into_iter().find(|s| self.o.surface(*s).is_some()).unwrap();
        // Where a piece of code begins there is a button too, and the page is painted as a whole.
        if self.o.with(&self.st, Motion::default(), slot, |cx, s| s.page.write(cx, &What::Chat).unwrap()) != Some(true) {
            return self.show(true);
        }
        self.took.push(t.elapsed().as_secs_f32() * 1e3);
    }
    fn roll(&mut self, ms: u64) {
        let o = &mut self.o;
        self.camera.roll(ms, &mut self.film, || _ = o.tick(Instant::now())).unwrap();
    }
    /// What is filmed from here on. Its first frame is what was there before.
    fn cut(&mut self) {
        let last = self.film.pop();
        self.film.clear();
        self.film.extend(last);
        self.took.clear();
    }
    /// How much one frame changes against the one before, in the parts that change at all.
    fn judge(&self, name: &str) {
        let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).step_by(7).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32;
        let steps: Vec<(f32, f32)> = self.film.windows(2).map(|f| (f[1].ms, far(&f[0], &f[1]))).collect();
        let way = steps.iter().map(|s| s.1).sum::<f32>().max(1.0);
        let most = steps.iter().fold((0.0, 0.0f32), |m, s| if s.1 > m.1 { *s } else { m });
        let t0 = self.film.get(1).map_or(0.0, |f| f.ms);
        let mut took = self.took.clone();
        took.sort_by(f32::total_cmp);
        println!(
            "{name}: {} frames in {:.0} ms, biggest step {:.0}% at {:.0} ms, painted in {:.1} ms, at most {:.1}",
            self.film.len(),
            self.film.last().unwrap().ms - t0,
            most.1 / way * 100.0,
            most.0 - t0,
            took[took.len() / 2],
            took[took.len() - 1]
        );
    }
    /// The frames at these moments beside each other, on nearly black. `r`: the part that matters.
    fn sheet(&self, name: &str, times: &[f32], r: smooth_core::Rect, cols: usize) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let t0 = self.film.get(1).map_or(0.0, |f| f.ms);
        let (x0, y0, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        const GAP: usize = 10;
        let (aw, ah) = (cols * (w + GAP) + GAP, times.len().div_ceil(cols) * (h + GAP) + GAP);
        let mut bgra = [0x1c, 0x1a, 0x1a, 255].repeat(aw * ah);
        for (n, t) in times.iter().enumerate() {
            let f = self.film.iter().rfind(|f| f.ms - t0 <= *t + 4.0).unwrap_or(&self.film[0]);
            let (ox, oy) = (GAP + n % cols * (w + GAP), GAP + n / cols * (h + GAP));
            for y in 0..h {
                for x in 0..w {
                    let (i, to) = (((y0 + y) * W + x0 + x) * 4, ((oy + y) * aw + ox + x) * 4);
                    let a = 255 - f.px[i + 3] as u32;
                    for k in 0..3 {
                        bgra[to + k] = (f.px[i + k] as u32 + a * 11 / 255).min(255) as u8;
                    }
                }
            }
        }
        image::save_png(&PathBuf::from(dir).join(format!("{name}.png")), &Pixels { w: aw as u32, h: ah as u32, bgra }).unwrap();
    }
}
const FEW: [f32; 8] = [0.0, 34.0, 67.0, 100.0, 150.0, 200.0, 300.0, 600.0];

#[test]
#[ignore = "needs a desktop; writes films"]
fn opens() {
    on_stage();
    for (name, from, r) in [("opening-new", "chat-new", rect(140.0, 660.0, 720.0, 340.0)), ("opening-long", "chat-long", rect(140.0, 130.0, 720.0, 870.0))] {
        let mut a = Reel::new(from);
        a.show(false);
        a.roll(700);
        a.cut();
        a.show(true);
        a.roll(900);
        a.judge(name);
        a.sheet(name, &FEW, r, 4);
        a.cut();
        a.show(false);
        a.roll(700);
        a.judge(&format!("{name}, closing"));
    }
}
/// The first question: the panel grows around it, then the answer is written.
#[test]
#[ignore = "needs a desktop; writes films"]
fn streams() {
    on_stage();
    let mut a = Reel::new("chat-new");
    a.show(true);
    a.roll(900);
    a.cut();
    crate::render::pick(&mut a.st, "chat-waiting").unwrap();
    a.show(true);
    a.roll(900);
    a.judge("first question");
    a.sheet("first-question", &FEW, rect(140.0, 130.0, 720.0, 870.0), 4);
    a.cut();
    // In steps of what a quick answer brings in 70 ms.
    let text: Vec<char> = include_str!("../answer.md").chars().take(1500).collect();
    for s in text.chunks(14) {
        a.write(&s.iter().collect::<String>());
        a.roll(55);
    }
    a.judge("streaming");
    let end = a.film.last().unwrap().ms - a.film[1].ms;
    let times: Vec<f32> = (0..8).map(|i| end * (i as f32 + 0.5) / 8.0).collect();
    a.sheet("streaming", &times, rect(140.0, 130.0, 720.0, 870.0), 4);
    let near: Vec<f32> = (0..8).map(|i| end * 0.3 + i as f32 * 34.0).collect();
    a.sheet("streaming-close", &near, rect(150.0, 640.0, 700.0, 240.0), 2);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn changes() {
    on_stage();
    let r = rect(140.0, 560.0, 720.0, 440.0);
    let mut a = Reel::new("chat-new");
    a.show(true);
    a.roll(900);
    a.cut();
    a.st.chat.choosing = true;
    a.show(true);
    a.roll(800);
    a.judge("choosing opens");
    a.sheet("choosing", &FEW, r, 4);
    a.cut();
    a.st.cfg.chat.maker = Maker::ChatGpt;
    a.show(true);
    a.roll(800);
    a.judge("another assistant");
    a.sheet("another-assistant", &FEW, r, 4);
    a.cut();
    a.st.chat.choosing = false;
    a.show(true);
    a.roll(800);
    a.judge("choosing closes");
    // The list beside a conversation, and another conversation.
    let mut a = Reel::new("chat-long");
    a.show(true);
    a.roll(900);
    a.cut();
    a.st.chat.list = true;
    a.show(true);
    a.roll(800);
    a.judge("the list");
    a.sheet("list", &FEW, rect(0.0, 130.0, 1000.0, 870.0), 4);
    a.cut();
    a.st.chat.open = Some("2".into());
    a.st.chat.turn += 1;
    a.show(true);
    a.roll(800);
    a.judge("another conversation");
    a.sheet("another-conversation", &[0.0, 136.0, 152.0, 168.0, 185.0, 200.0, 234.0, 500.0], rect(0.0, 130.0, 1000.0, 870.0), 4);
}
/// The first opening, and from the click to the answer.
#[test]
#[ignore = "needs a desktop; writes films"]
fn begins() {
    on_stage();
    let r = rect(140.0, 440.0, 720.0, 560.0);
    let mut a = Reel::new("chat-first");
    a.show(false);
    a.roll(700);
    a.cut();
    a.show(true);
    a.roll(900);
    a.judge("the first opening");
    a.sheet("begin-opening", &FEW, r, 4);
    for (to, name, r) in [
        ("chat-first-asked", "held", r),
        ("chat-first-asked-browser", "browser", r),
        ("chat-first-asked-plan", "plan", r),
        ("chat-first-asked-fetching", "fetching", r),
        ("chat-first-asked-ready", "ready", r),
        ("chat-account-waiting", "asked", rect(140.0, 130.0, 720.0, 870.0)),
    ] {
        a.cut();
        crate::render::pick(&mut a.st, to).unwrap();
        a.show(true);
        a.roll(900);
        a.judge(name);
        a.sheet(&format!("begin-{name}"), &FEW, r, 4);
    }
}
