// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The themes side by side, each as a small control centre with a piece of bar below it. One of them is in the middle, and
//! that is the one worn; the others wait beside it.
//!
//! Every slide is painted once and then only moved. All of them hang on one number, so a finger, the wheel, a key and a
//! spring all do the same thing: they send that number somewhere. When the program turns from one theme into another, its
//! old page and its new one both show the gallery for a moment. They share the pictures and the number, so nothing in it is
//! painted again, and nothing jumps.
use crate::state::State;
use crate::surface::{px, Cx};
use crate::ui::{g, Ui};
use crate::views::small;
use smooth_compose::glass::steer;
use smooth_compose::pieces::Veil;
use smooth_compose::{Align, Gfx, Layer, Painter};
use smooth_core::color::Palette;
use smooth_core::config::{Controls, Glass, Look};
use smooth_core::i18n::tr;
use smooth_core::theme::{self, ALL};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Spring};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// From the middle of one slide to the middle of the next.
pub const STEP: f32 = small::SLIDE.0 + 40.0;
/// The buttons at the sides, and how far they are from the edge.
const ARROW: f32 = 36.0;
const ASIDE: f32 = 16.0;
/// How much of a neighbour is seen.
pub const DIMMED: f32 = 0.34;
/// From dot to dot, and how wide the one that counts is.
const DOT: f32 = 14.0;
const PILL: (f32, f32) = (16.0, 6.0);
/// How high the part is in which the slides pass by, and the name with the dots below it.
pub const PASS: f32 = small::SLIDE.1 + 2.0 * 18.0;
pub const FOOT: f32 = 58.0;
const NAME: f32 = 24.0;

/// Where it lies on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    /// All of its card.
    pub r: Rect,
    /// The theme that is worn.
    pub now: usize,
}
/// The button on the left, or the one on the right.
pub fn arrow(card: Rect, right: bool) -> Rect {
    let x = if right { card.right() - ASIDE - ARROW } else { card.x + ASIDE };
    rect(x, (card.y + (PASS - ARROW) / 2.0).round(), ARROW, ARROW)
}
/// Where the name stands.
pub fn name(card: Rect) -> Rect {
    rect(card.x, card.y + PASS, card.w, NAME)
}
pub fn draw_arrow(p: &Painter, c: &Palette, r: Rect, right: bool) {
    // Solid: the slides pass below it.
    p.fill(r, ARROW / 2.0, c.solid.alpha(1.0));
    p.fill(r, ARROW / 2.0, c.track);
    p.icon(if right { g::RIGHT } else { g::LEFT }, r, 13.0, c.text);
}
/// The dots in a row.
pub fn dots(card: Rect) -> impl Iterator<Item = Rect> {
    let from = card.cx() - (ALL.len() - 1) as f32 * DOT / 2.0;
    (0..ALL.len()).map(move |i| rect(from + i as f32 * DOT, card.y + PASS + NAME + 12.0, 0.0, 0.0).center(PILL.1, PILL.1))
}
/// The one that counts lies on its dot, and is wider.
pub fn pill(card: Rect, now: usize) -> Rect {
    dots(card).nth(now).unwrap_or_default().center(PILL.0, PILL.1)
}
pub fn draw_name(p: &Painter, c: &Palette, r: Rect, i: usize) {
    p.text(tr(ALL[i].name), r, Ui::style(16.0, 600, c.text, Align::Center));
}
/// Which one a click is meant for, `x` from the middle. `low`: below the slides.
pub fn pick(x: f32, now: usize, low: bool) -> Option<usize> {
    let i = if low { (x / DOT + (ALL.len() - 1) as f32 / 2.0).round() } else { now as f32 + (x / STEP).round() };
    (i >= 0.0 && i < ALL.len() as f32).then_some(i as usize)
}
/// Where it comes to rest when the hand lets go at `x`, `speed` a second, both in slides. A short push is enough for the
/// next one.
pub fn rest(from: f32, x: f32, speed: f32) -> usize {
    let far = x + speed * 0.16;
    let to = far.round();
    let to = if to == from.round() && (far - from).abs() > 0.18 { from.round() + (far - from).signum() } else { to };
    to.clamp(0.0, (ALL.len() - 1) as f32) as usize
}

/// Everything a slide depends on.
#[derive(Clone, PartialEq)]
struct Dress {
    pal: Palette,
    glass: Glass,
    controls: Controls,
    scale: f32,
    /// The picture behind it all, and the language.
    wall: usize,
    tongue: String,
    generation: u64,
}
impl Dress {
    fn new(cx: &Cx, look: &Look) -> Dress {
        let glass = if cx.st.may_shine() { look.glass } else { Glass::Solid };
        Dress {
            pal: cx.st.colours(look),
            glass,
            controls: look.controls,
            scale: cx.scale,
            wall: cx.st.wallpaper.as_ref().filter(|_| glass != Glass::Solid).map_or(0, |w| Rc::as_ptr(w) as usize),
            tongue: cx.st.cfg.general.language.clone(),
            generation: cx.gfx.generation(),
        }
    }
}
/// These settings with that theme on.
pub fn worn(look: &Look, i: usize) -> Look {
    let mut look = look.clone();
    look.wear(ALL[i].id);
    look
}

type Painted = (Dress, Rc<Layer>);
/// What all pages have in common.
struct Slides {
    gfx: Rc<Gfx>,
    /// How far along it is, in pixels.
    at: CompositionPropertySet,
    x: RefCell<Animated>,
    /// A hand is on it.
    held: Cell<bool>,
    all: RefCell<Vec<Option<Painted>>>,
}
thread_local!(static SHARED: RefCell<Weak<Slides>> = const { RefCell::new(Weak::new()) });

impl Slides {
    fn get(gfx: &Rc<Gfx>, x: f32) -> Result<Rc<Slides>> {
        if let Some(s) = SHARED.with_borrow(Weak::upgrade).filter(|s| Rc::ptr_eq(&s.gfx, gfx)) {
            return Ok(s);
        }
        let at = gfx.compositor.CreatePropertySet()?;
        at.InsertScalar(h!("x"), x)?;
        let s = Rc::new(Slides { gfx: gfx.clone(), at, x: RefCell::new(Animated::new(x)), held: Cell::new(false), all: RefCell::new(ALL.iter().map(|_| None).collect()) });
        SHARED.set(Rc::downgrade(&s));
        Ok(s)
    }
    fn go(&self, to: f32, speed: Option<f32>, on: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let mut x = self.x.borrow_mut();
        if x.target() == to && speed.is_none() {
            return Ok(());
        }
        let (at, was) = x.at(now);
        *x = Animated::launch(now, at, speed.unwrap_or(was), to, on);
        steer(&self.at, h!("x"), &x, now)
    }
    /// The picture of one, painted if it is not there yet or looks different now.
    /// And whether it had to be.
    fn slide(&self, cx: &Cx, i: usize, sample: &OnceCell<RefCell<State>>) -> Result<(Rc<Layer>, bool)> {
        let look = worn(&cx.st.cfg.look, i);
        let dress = Dress::new(cx, &look);
        if let Some((_, l)) = self.all.borrow()[i].as_ref().filter(|s| s.0 == dress) {
            return Ok((l.clone(), false));
        }
        // Those nobody has come by since then would hold on to a device of which nothing else is left.
        self.all.borrow_mut().iter_mut().for_each(|s| _ = s.take_if(|s| s.0.generation != dress.generation));
        // On a new layer: the old one may still be seen, turning into this one.
        let layer = Rc::new(cx.gfx.layer()?);
        let mut s = sample.get_or_init(|| RefCell::new(small::centre(cx.st, cx.ctx))).borrow_mut();
        (s.pal, s.cfg.look) = (dress.pal, Look { glass: dress.glass, ..look });
        layer.paint(small::SLIDE.0, small::SLIDE.1, cx.scale, |p| small::theme(p, &s, cx.ctx))?;
        self.all.borrow_mut()[i] = Some((dress, layer.clone()));
        Ok((layer, true))
    }
}

struct Seen {
    sprite: SpriteVisual,
    shows: Option<Rc<Layer>>,
    /// In the colours of the page, unlike the slide.
    name: Option<Layer>,
}
/// The gallery on one page.
pub struct Gallery {
    pub visual: ContainerVisual,
    slides: Rc<Slides>,
    seen: Vec<Seen>,
    arrows: Vec<Layer>,
    pill: Layer,
    stage: Option<(Stage, f32)>,
    /// Nobody sees it before all of it is painted.
    pub dark: bool,
}
impl Gallery {
    pub fn new(cx: &Cx, stage: &Stage) -> Result<Gallery> {
        let c = &cx.gfx.compositor;
        let slides = Slides::get(cx.gfx, stage.now as f32 * step(cx.scale))?;
        let visual = c.CreateContainerVisual()?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        let mut seen = vec![];
        for _ in ALL {
            let sprite = c.CreateSpriteVisual()?;
            visual.Children()?.InsertAtTop(&sprite)?;
            seen.push(Seen { sprite, shows: None, name: None });
        }
        let arrows = vec![cx.gfx.layer()?, cx.gfx.layer()?];
        for a in &arrows {
            visual.Children()?.InsertAtTop(&a.visual)?;
        }
        let pill = cx.gfx.layer()?;
        visual.Children()?.InsertAtTop(&pill.visual)?;
        Ok(Gallery { visual, slides, seen, arrows, pill, stage: None, dark: false })
    }
    /// Bring it to what the page says. `few`: no more than one slide is painted. Returns whether all are there.
    pub fn update(&mut self, cx: &Cx, stage: Stage, veil: Option<&Veil>, few: bool) -> Result<bool> {
        let (k, r) = (cx.scale, px(stage.r, cx.scale));
        if self.stage.is_none_or(|(s, was)| (s.r, was) != (stage.r, k)) || self.arrows[0].stale() {
            self.visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            self.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
            let (w, h) = ((small::SLIDE.0 * k).ceil(), (small::SLIDE.1 * k).ceil());
            let (x, y) = (((r.w - w) / 2.0).round(), ((PASS * k - h) / 2.0).round());
            for (i, s) in self.seen.iter_mut().enumerate() {
                s.sprite.SetSize(Vector2 { X: w, Y: h })?;
                s.sprite.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
                // As far from the middle as the number is from it.
                self.slides.follow(&s.sprite, h!("Offset.X"), format!("{x} + {} - p.x", i as f32 * step(k)))?;
                self.slides.follow(&s.sprite, h!("Opacity"), format!("1 - {} * Min(Abs(p.x / {} - {i}), 1)", 1.0 - DIMMED, step(k)))?;
                s.shows = None;
                if let Some(l) = s.name.take() {
                    self.visual.Children()?.Remove(&l.visual)?;
                }
            }
            let q = px(pill(stage.r, 0), k);
            self.pill.paint(PILL.0, PILL.1, k, |p| p.fill(p.area(), PILL.1 / 2.0, cx.st.pal.text))?;
            self.pill.visual.SetOffset(Vector3 { X: q.x - r.x, Y: q.y - r.y, Z: 0.0 })?;
            self.slides.follow(&self.pill.visual, h!("Offset.X"), format!("{} + p.x * {}", q.x - r.x, DOT * k / step(k)))?;
            veil.map_or(Ok(()), |v| v.over(&self.pill, q.y))?;
            // Written twice on purpose. In a loop the side is only known as it runs, and LLVM 23 cannot build that for Windows
            // with whole-program optimisation: a `bool` handed over on the stack, beside numbers just rounded, makes its scheduler
            // grow without end ("SmallVector unable to grow"). See llvm/llvm-project#233209.
            self.arrow(cx, &self.arrows[0], px(arrow(stage.r, false), k), r, false, veil)?;
            self.arrow(cx, &self.arrows[1], px(arrow(stage.r, true), k), r, true, veil)?;
        }
        self.stage = Some((stage, k));
        if !self.slides.held.get() {
            self.slides.go(stage.now as f32 * step(k), None, cx.motion.room())?;
        }
        self.fill(cx, stage.now, veil, few)
    }
    fn arrow(&self, cx: &Cx, l: &Layer, q: Rect, r: Rect, right: bool, veil: Option<&Veil>) -> Result<()> {
        l.paint(ARROW, ARROW, cx.scale, |p| draw_arrow(p, &cx.st.pal, p.area(), right))?;
        l.visual.SetOffset(Vector3 { X: q.x - r.x, Y: q.y - r.y, Z: 0.0 })?;
        // There is none where nothing comes any more.
        let far = format!("p.x / {}", step(cx.scale));
        let left = if right { format!("{} - {far}", ALL.len() - 1) } else { far };
        self.slides.follow(&l.visual, h!("Opacity"), format!("Clamp({left}, 0, 1)"))?;
        veil.map_or(Ok(()), |v| v.over(l, q.y))
    }
    /// Paint what can be seen on the way from where it is to `to`, and beside that.
    fn fill(&mut self, cx: &Cx, to: usize, veil: Option<&Veil>, few: bool) -> Result<bool> {
        let at = self.slides.x.borrow().value(Instant::now()) / step(cx.scale);
        // On a wide page a second one looks in at each side.
        let beside = self.stage.map_or(1.0, |(s, _)| (s.r.w / 2.0 / STEP + small::SLIDE.0 / 2.0 / STEP).floor().max(1.0));
        let (from, till) = (at.floor().min(to as f32) - beside, at.ceil().max(to as f32) + beside);
        let sample = OnceCell::new();
        let Some((stage, _)) = self.stage else { return Ok(true) };
        for (i, s) in self.seen.iter_mut().enumerate() {
            if (i as f32) < from || i as f32 > till {
                continue;
            }
            if s.name.is_none() {
                let (l, r) = (cx.gfx.layer()?, name(stage.r));
                l.paint(r.w, r.h, cx.scale, |p| draw_name(p, &cx.st.pal, p.area(), i))?;
                l.visual.SetOffset(Vector3 { X: 0.0, Y: (PASS * cx.scale).round(), Z: 0.0 })?;
                // One is gone before the next one comes: two words on top of each other cannot be read.
                self.slides.follow(&l.visual, h!("Opacity"), format!("Clamp(1 - 2.2 * Abs(p.x / {} - {i}), 0, 1)", step(cx.scale)))?;
                veil.map_or(Ok(()), |v| v.over(&l, px(r, cx.scale).y))?;
                self.visual.Children()?.InsertAtTop(&l.visual)?;
                s.name = Some(l);
            }
            let (l, painted) = self.slides.slide(cx, i, &sample)?;
            if s.shows.as_ref().is_some_and(|o| Rc::ptr_eq(o, &l)) {
                continue;
            }
            let y = s.sprite.Offset()?.Y + self.visual.Offset()?.Y;
            match veil {
                Some(v) => s.sprite.SetBrush(&v.mask(l.brush(), y, None)?)?,
                None => s.sprite.SetBrush(l.brush())?,
            }
            s.shows = Some(l);
            if painted && few {
                return Ok(false);
            }
        }
        Ok(true)
    }
    /// Send it to one of them, at once: the colours may have to wait for a change that is still on.
    pub fn go(&mut self, cx: &Cx, to: usize, speed: Option<f32>, veil: Option<&Veil>) -> Result<()> {
        self.slides.held.set(false);
        self.fill(cx, to, veil, false)?;
        self.slides.go(to as f32 * step(cx.scale), speed.map(|s| s * step(cx.scale)), cx.motion.room())
    }
    /// A hand takes hold of it where it is. Returns where that is, in slides.
    pub fn catch(&mut self, cx: &Cx) -> f32 {
        let x = self.slides.x.borrow().value(Instant::now());
        self.slides.held.set(true);
        x / step(cx.scale)
    }
    /// The hand moves it to `x`, in slides. Over the ends it goes with it less and less.
    pub fn drag(&mut self, cx: &Cx, x: f32, veil: Option<&Veil>) -> Result<()> {
        let end = (ALL.len() - 1) as f32;
        let over = x - x.clamp(0.0, end);
        let x = x.clamp(0.0, end) + over / (1.0 + 2.5 * over.abs());
        self.fill(cx, x.clamp(0.0, end).round() as usize, veil, false)?;
        let mut a = self.slides.x.borrow_mut();
        a.set(x * step(cx.scale));
        steer(&self.slides.at, h!("x"), &a, Instant::now())
    }
    /// The slides that have been painted so far, and where it is, in slides.
    #[cfg(test)]
    pub fn state(&self, k: f32) -> (usize, f32) {
        (self.slides.all.borrow().iter().flatten().count(), self.slides.x.borrow().value(Instant::now()) / step(k))
    }
}
impl Slides {
    fn follow(&self, v: &SpriteVisual, name: &HSTRING, e: String) -> Result<()> {
        let e = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("p"), &self.at)?;
        v.StartAnimation(name, &e)
    }
}
/// In pixels, and whole ones: at rest every slide is as sharp as it was painted.
fn step(k: f32) -> f32 {
    (STEP * k).round()
}
/// The theme these settings wear.
pub fn now(look: &Look) -> usize {
    let id = theme::find(&look.scheme).id;
    ALL.iter().position(|t| t.id == id).unwrap_or(0)
}

/// A hand on it.
#[derive(Clone, Copy, Debug)]
pub struct Swipe {
    /// Where the pointer took hold, and where the gallery was then, in slides.
    from: f32,
    was: f32,
    at: f32,
    since: Instant,
    speed: f32,
    pub moved: bool,
}
impl Swipe {
    pub fn new(x: f32, was: f32) -> Swipe {
        Swipe { from: x, was, at: was, since: Instant::now(), speed: 0.0, moved: false }
    }
    /// The pointer is at `x` now. Returns where the gallery belongs, once it is more than a trembling hand.
    pub fn to(&mut self, x: f32, now: Instant) -> Option<f32> {
        if !self.moved && (x - self.from).abs() < 4.0 {
            return None;
        }
        self.moved = true;
        let at = self.was - (x - self.from) / STEP;
        let time = now.saturating_duration_since(self.since).as_secs_f32();
        if time > 0.004 {
            // The last moments count, not a single one.
            self.speed += ((at - self.at) / time - self.speed) * (time / 0.05).min(1.0);
            (self.at, self.since) = (at, now);
        }
        Some(at)
    }
    /// Where it goes when the hand lets go, and how fast it sets out.
    pub fn end(&self, now: Instant) -> (usize, f32) {
        // Somebody who stops first does not throw it.
        let speed = if now.saturating_duration_since(self.since).as_millis() > 80 { 0.0 } else { self.speed };
        (rest(self.was, self.at, speed), speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Run, Tick};
    use crate::overlay::Slot;
    use crate::state::{Act, Slide};
    use crate::win::{self, Button, Ev};
    use smooth_compose::tally;
    use smooth_core::config::{Config, Island};
    use smooth_platform::util::Monitor;
    use std::time::Duration;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_RIGHT};
    #[test]
    fn a_push_goes_one_further_and_a_tremble_nowhere() {
        assert_eq!(rest(2.0, 2.05, 0.0), 2);
        assert_eq!(rest(2.0, 2.3, 0.0), 3);
        assert_eq!(rest(2.0, 1.95, -3.0), 1);
        assert_eq!(rest(2.0, 4.4, 0.0), 4);
        assert_eq!(rest(0.0, -0.4, -9.0), 0);
        assert_eq!(rest(8.0, 8.4, 9.0), ALL.len() - 1);
        let t = Instant::now();
        let mut s = Swipe::new(100.0, 1.0);
        assert_eq!(s.to(102.0, t + Duration::from_millis(8)), None);
        let to = s.to(100.0 - STEP / 2.0, t + Duration::from_millis(60)).unwrap();
        assert!((to - 1.5).abs() < 1e-3 && s.moved);
        assert_eq!(s.end(t + Duration::from_millis(62)).0, 3);
        // Held still for a moment first.
        assert_eq!(s.end(t + Duration::from_millis(400)), (2, 0.0));
    }
    #[test]
    fn a_click_finds_the_one_it_is_on() {
        assert_eq!(pick(0.0, 3, false), Some(3));
        assert_eq!(pick(STEP, 3, false), Some(4));
        assert_eq!(pick(-STEP, 0, false), None);
        let card = rect(20.0, 0.0, 400.0, PASS + FOOT);
        for (i, d) in dots(card).enumerate() {
            assert_eq!(pick(d.cx() - card.cx(), 3, true), Some(i));
            assert!(d.y > name(card).bottom() && d.bottom() < card.bottom() && pill(card, i).cx() == d.cx());
        }
    }
    #[test]
    fn looking_does_not_change_the_settings_beside_it() {
        let look = Look::default();
        for (i, t) in ALL.iter().enumerate() {
            let w = worn(&look, i);
            assert_eq!((w.scheme.as_str(), now(&w)), (t.id, i));
            assert_eq!(worn(&w, 0), look);
        }
    }

    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);
    /// The whole program on a desktop nobody sees, with the mouse, the wheel and the keys on the gallery.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell every_way_to_choose -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop"]
    fn every_way_to_choose_a_theme() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothThemes"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: true }]);
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        (cfg.ai.t3, cfg.ai.codex) = (false, false);
        cfg.bar.order = vec![Island::Apps, Island::Status];
        cfg.save(&crate::app::file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
        a.run_for(1200);
        a.open_settings(crate::state::Page::Look, Some(1));
        a.run_for(900);
        let h = a.screens.own.as_ref().unwrap().input;
        let is = |a: &App| ALL[super::now(&a.st.cfg.look)].id;
        assert_eq!(is(&a), "butter");
        // Where something is, in pixels of the desktop.
        let find = |a: &App, f: &dyn Fn(&Act) -> bool| {
            let s = a.screens.own.as_ref().unwrap();
            let page = &s.surface(Slot::Sheet).unwrap().page;
            let r = page.order().into_iter().find_map(|p| s.spot(Slot::Sheet, p).filter(|x| f(&x.0.act)).map(|x| x.1)).expect("it is not there");
            (s.m.x + ((r.x + r.w / 2.0) * s.scale) as i32, s.m.y + (r.y * s.scale) as i32, s.scale)
        };
        let gallery = |a: &App| find(a, &|x| matches!(x, Act::Slide(Slide::Theme)));
        let at = |a: &mut App| a.screens.own.as_mut().unwrap().with(&a.st, a.motion, Slot::Sheet, |cx, s| s.page.gallery(|g, _| g.state(cx.scale)).unwrap()).unwrap();
        let click = |a: &mut App, x: i32, y: i32| {
            win::push(Ev::Press(h, Button::Left, x, y));
            a.run_for(30);
            win::push(Ev::Release(h, Button::Left, x, y));
            a.run_for(30);
        };
        // The arrow on the right, twice in a hurry: the second one does not wait to be seen.
        for want in ["graphite", "onyx"] {
            let (x, y, k) = find(&a, &|x| matches!(x, Act::Wear(i) if ALL[*i].id == want));
            click(&mut a, x, y + (18.0 * k) as i32);
            assert_eq!(is(&a), want);
            if want == "graphite" {
                a.run_for(700);
            }
        }
        a.run_for(900);
        assert_eq!((at(&mut a).1, a.st.pal), (2.0, a.st.colours(&a.st.cfg.look)));
        let (x, top, k) = gallery(&a);
        let y = top + (60.0 * k) as i32;
        // A click on the neighbour, and one on the last dot.
        click(&mut a, x + (STEP * k) as i32, y);
        assert_eq!(is(&a), "lime");
        a.run_for(900);
        let dots = top + ((PASS + NAME + 12.0) * k) as i32;
        click(&mut a, x + (4.0 * DOT * k) as i32, dots);
        assert_eq!(is(&a), "echo");
        a.run_for(900);
        // Pushed to the right by a hand: one back. It is under the hand all the time.
        win::push(Ev::Press(h, Button::Left, x, y));
        for i in 1..=12 {
            win::push(Ev::Move(h, x + i * 10, y));
            a.run_for(12);
        }
        let on = at(&mut a).1;
        assert!((on - (8.0 - 120.0 / STEP / k)).abs() < 0.03, "{on}");
        assert_eq!(is(&a), "echo", "nothing is chosen before it lets go");
        win::push(Ev::Release(h, Button::Left, x + 120, y));
        a.run_for(900);
        assert_eq!((is(&a), at(&mut a).1), ("frost", 7.0));
        // Taken away in the middle of it: back to where it was.
        win::push(Ev::Press(h, Button::Left, x, y));
        win::push(Ev::Move(h, x - 90, y));
        a.run_for(30);
        a.let_go();
        a.run_for(900);
        assert_eq!((is(&a), at(&mut a).1), ("frost", 7.0));
        // A wheel that is pushed to the side, and a touchpad, which sends a lot and goes on doing so.
        win::push(Ev::Aside(h, -120, x, y));
        a.run_for(500);
        assert_eq!(is(&a), "paper");
        for d in [-9, -20, -31, -40, -33, -22, -14, -8, -5, -3, -2, -1] {
            win::push(Ev::Aside(h, d, x, y));
            a.run_for(12);
        }
        assert_eq!(is(&a), "ember");
        // Down over the page the wheel scrolls it, as everywhere.
        a.run_for(700);
        win::push(Ev::Wheel(h, -120, x, y));
        a.run_for(700);
        assert_eq!(is(&a), "ember");
        assert!(a.screens.own.as_ref().unwrap().surface(Slot::Sheet).unwrap().page.scrolled() > 40.0);
        win::push(Ev::Wheel(h, 240, x, y));
        a.run_for(500);
        // What was changed stays with its theme, and can be taken back.
        a.set(|c| c.look.accent = "#4ade80".into());
        a.run_for(600);
        let place = a
            .screens
            .own
            .as_ref()
            .unwrap()
            .surface(Slot::Sheet)
            .unwrap()
            .page
            .order()
            .into_iter()
            .find(|p| a.screens.own.as_ref().unwrap().spot(Slot::Sheet, *p).is_some_and(|s| matches!(s.0.act, Act::Slide(Slide::Theme))));
        a.enter_window();
        a.focus = Some((h, Slot::Sheet, place.unwrap()));
        for (key, want) in [(VK_RIGHT, "paper"), (VK_LEFT, "ember"), (VK_LEFT, "iris"), (VK_RIGHT, "ember")] {
            win::push(Ev::Key(key.0));
            a.run_for(600);
            assert_eq!(is(&a), want);
        }
        assert!(a.st.cfg.look.altered());
        a.set(|c| c.look.restore());
        a.run_for(700);
        assert!(!a.st.cfg.look.altered());

        // The row below it: the slide in the middle shows the other layout, and the rest stays.
        let shown = |a: &App| a.screens.own.as_ref().unwrap().surface(Slot::Sheet).unwrap().turns();
        a.set(|c| c.look.controls = Controls::Ruler);
        let _ = a.settle();
        assert!(shown(&a) && a.st.cfg.look.altered());
        a.run_for(700);
        assert!(!shown(&a) && is(&a) == "ember");
        a.set(|c| c.look.restore());
        a.run_for(700);

        // What it costs, and that nothing goes on once it has been seen.
        let sums = tally::sums();
        let t = Instant::now();
        a.wear(4, None);
        let _ = a.settle();
        let took = t.elapsed();
        let turns = |a: &App| a.screens.all().map(|s| s.bar.iter().map(|b| &*b.1).chain(s.surface(Slot::Sheet)).filter(|x| x.turns()).count()).sum::<usize>();
        assert_eq!(turns(&a), a.screens[0].bar.len() + 1, "all of the bar and the settings glide");
        a.run_for(900);
        assert_eq!(turns(&a), 0);
        let painted = tally::sums()[0] - sums[0];
        let sums = tally::sums();
        let quiet = Instant::now();
        a.run_for(1500);
        println!("another theme: {painted} pictures, busy for {} ms; then {} in {} ms of rest", took.as_millis(), tally::sums()[0] - sums[0], quiet.elapsed().as_millis());
        assert_eq!(tally::sums()[0], sums[0], "something is painted while nobody does anything");
        // The page is gone, and all of it with it.
        a.open_settings(crate::state::Page::General, Some(1));
        a.run_for(900);
        assert!(SHARED.with_borrow(Weak::upgrade).is_none(), "the pictures are kept for nobody");
    }
}
