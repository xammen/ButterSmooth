// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Pictures that were taken. A new one glides to the corner of its screen and says what can be done with it. Whoever leaves it alone finds
//! it saved, and it goes. Pinned or carried away by hand it stays over the screens until somebody closes it.
//!
//! Each screen has one window that they are seen in, only while one of them is on it, and that lets every click through. So a picture goes
//! from one screen to the next like any other movement in a window, and no window ever moves with the hand. What takes the clicks is a
//! window for each picture, no larger than that. Once everything rests there is no timer and no picture to be made, and all that is kept
//! is what is seen, in just the size it is seen in, and the packed original.
use super::*;
use crate::input::Grab;
use crate::jobs::Link;
use crate::ui::g;
use smooth_compose::float::{self, Face, Ghost, Lift, Node, Ring, Skin};
use smooth_compose::{Align, Gfx, Layer, Painter, TextStyle};
use smooth_core::afloat::{self, Speed};
use smooth_core::sketch::render;
use smooth_motion::Fade;
use smooth_platform::giving;
use smooth_platform::util::Monitor;
use windows::core::Interface;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};

/// A picture, with all it takes to show it again or to draw on it. Something was drawn on it that no copy has yet: `waits`.
pub struct Bundle {
    pub(super) of: Taken,
    pub(super) waits: bool,
    pub(super) filing: Option<(u64, Receiver<keeping::Filed>)>,
}

/// The window of a screen they are seen in.
struct View {
    m: Monitor,
    win: isize,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
    /// It lies over the bar.
    up: bool,
    /// Something is full screen there, or a game.
    off: bool,
}
impl View {
    fn new(gfx: &Rc<Gfx>, m: &Monitor) -> windows::core::Result<View> {
        let win = win::air(m.x, m.y, m.w, m.h)?;
        let made = (|| -> windows::core::Result<_> {
            let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(util::hwnd(win), false)? };
            let root = gfx.compositor.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok((target, root))
        })();
        let (target, root) = made.inspect_err(|_| win::destroy(win))?;
        win::visible(win, true);
        Ok(View { m: m.clone(), win, root, _target: target, up: false, off: false })
    }
}
impl Drop for View {
    fn drop(&mut self) {
        win::destroy(self.win);
    }
}

/// A few numbers on their way, as the compositor has them.
#[derive(Clone, Copy)]
struct Way<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    fade: Fade,
    end: Instant,
}
impl<const N: usize> Way<N> {
    fn still(to: [f32; N]) -> Way<N> {
        Way { from: to, to, fade: Fade::still(1.0), end: Instant::now() }
    }
    fn go(&mut self, to: [f32; N], time: Duration) {
        let now = Instant::now();
        *self = Way { from: self.at(now), to, fade: Fade::new(now, 0.0, 1.0, Duration::ZERO, time).on(float::NEARING), end: now + time };
    }
    fn at(&self, now: Instant) -> [f32; N] {
        if now >= self.end {
            return self.to;
        }
        let t = self.fade.at(now);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Picture,
    Close,
    Pin,
    Corner,
    /// Of the row under it: something between its buttons, and these.
    Row,
    Edit,
    Remove,
    Save,
    Give,
}
/// What the row has, from left to right. The last one only once the picture stays.
pub(super) const ROW: [Part; 4] = [Part::Edit, Part::Remove, Part::Save, Part::Give];
/// In units of the interface: how large the round buttons are, and how far they stand out.
pub(super) const ROUND: f32 = 24.0;
pub(super) const OUT: f32 = 9.0;
pub(super) const CORNER: f32 = 15.0;
/// The row: how high it and its buttons are, how far it is from the picture, and from the edge of the screen.
pub(super) const TALL: f32 = 36.0;
pub(super) const BUTTON: f32 = 30.0;
pub(super) const GAP: f32 = 8.0;
const EDGE: f32 = 6.0;
/// Between the words of a button and its end, and between two buttons.
const SIDE: f32 = 11.0;
const BETWEEN: f32 = 1.0;
const WORDS_SIZE: f32 = 12.5;
const GREEN: Color = Color { r: 0.42, g: 0.86, b: 0.55, a: 1.0 };
/// A new one keeps so far from the edges, and from the next one.
pub(super) const MARGIN: f32 = 18.0;
/// So far a press may wander and still be a click.
const STILL: f32 = 3.0;
/// The small one that goes to a program, lying and standing.
const GHOST: (f32, f32) = (120.0, 80.0);
pub const DARK: Color = Color { r: 0.043, g: 0.043, b: 0.047, a: 0.93 };
const GOLD: Color = Color { r: 1.0, g: 0.851, b: 0.471, a: 1.0 };
const INK: Color = Color { r: 0.09, g: 0.075, b: 0.039, a: 1.0 };
/// How long what is thrown goes on, and how long "copied" is read, in milliseconds.
const GLIDES: u16 = (afloat::SLOWS * float::FIRST) as u16;
const TOLD_HERE: Duration = Duration::from_millis(1300);
/// How long a new one waits for somebody, how long one is seen once it is saved, and once it is only in the clipboard.
const UNTOUCHED: Duration = Duration::from_secs(10);
const SAVED: Duration = Duration::from_millis(1400);
const REMOVED: Duration = Duration::from_millis(850);
/// The line that is there for the first time only.
const HINT: Duration = Duration::from_millis(6500);

/// What hangs on a picture while the pointer is on it. All pictures on a screen have the same.
pub(super) struct Tools {
    k: f32,
    of: u64,
    pub(super) close: [Layer; 2],
    /// Not pinned, and pinned.
    pub(super) pin: [[Layer; 2]; 2],
    pub(super) corner: Layer,
    /// What the row lies on, without and with its last button.
    pub(super) plate: [Layer; 2],
    pub(super) row: [[Layer; 2]; 4],
    saved: Layer,
    copied: Layer,
    pub(super) widths: Widths,
}
/// How wide each button of the row is, in units. The one that saves has room for both of its words.
pub(super) type Widths = [f32; 4];
/// How wide the row is with so many of them, in pixels, and where the one with this number begins.
pub(super) fn row_wide(w: &Widths, n: usize, k: f32) -> f32 {
    row_from(w, n, k) - BETWEEN * k + (TALL - BUTTON) / 2.0 * k
}
pub(super) fn row_from(w: &Widths, n: usize, k: f32) -> f32 {
    ((TALL - BUTTON) / 2.0 + w[..n].iter().sum::<f32>() + n as f32 * BETWEEN) * k
}
fn label(p: &mut Painter, text: &str, r: Rect, c: Color) {
    p.text(text, r, TextStyle { size: WORDS_SIZE, weight: 600, align: Align::Center, color: c, wrap: false });
}
fn word(p: &mut Painter, text: &str, r: Rect, c: Color) {
    p.text(text, r, TextStyle { size: 11.5, weight: 600, align: Align::Center, color: c, wrap: false });
}
impl Tools {
    pub(super) fn new(gfx: &Rc<Gfx>, k: f32) -> windows::core::Result<Tools> {
        let painted = |w: f32, h: f32, draw: &dyn Fn(&mut Painter)| -> windows::core::Result<Layer> {
            let l = gfx.layer()?;
            // In whole pixels, and an even number of them, so that it lies between none in the middle of something even.
            let even = |v: f32| (v * k / 2.0).ceil() * 2.0 / k;
            l.paint(even(w), even(h), k, |p| draw(p))?;
            Ok(l)
        };
        let button = |icon: char, size: f32, lit: bool| {
            painted(ROUND, ROUND, &|p| {
                let r = p.area();
                p.circle(r.cx(), r.cy(), r.w / 2.0, Color::WHITE.alpha(0.3));
                p.circle(r.cx(), r.cy(), r.w / 2.0 - 1.0, if lit { Color { r: 0.173, g: 0.173, b: 0.192, a: 1.0 } } else { DARK });
                p.icon(icon, r, size, Color::WHITE);
            })
        };
        let wide = |t: &str| gfx.shared.measure(t, 11.5, 600, None).0.ceil();
        let even = |v: f32| (v * k / 2.0).ceil() * 2.0 / k;
        let says = |t: &str| even(gfx.shared.measure(t, WORDS_SIZE, 600, None).0.ceil() + 2.0 * SIDE);
        // The tick stands before the word.
        const TICK: f32 = 15.0;
        let (save, done) = (tr("Save"), tr("Saved"));
        let words = [tr("Edit it"), tr("Copy and delete"), save, tr("Paste into…")];
        let mut widths = words.map(says);
        widths[2] = widths[2].max(even(says(done) + TICK));
        let button_of = |n: usize, lit: bool| {
            painted(widths[n], BUTTON, &|p| {
                let r = p.area();
                if lit {
                    p.fill(r, 8.0, Color::WHITE.alpha(0.14));
                }
                label(p, words[n], r, Color::WHITE.alpha(if lit { 1.0 } else { 0.92 }));
            })
        };
        let pair = |n: usize| Ok::<_, windows::core::Error>([button_of(n, false)?, button_of(n, true)?]);
        let row = [pair(0)?, pair(1)?, pair(2)?, pair(3)?];
        let saved = painted(widths[2], BUTTON, &|p| {
            let r = p.area();
            let w = says(done) - 2.0 * SIDE + TICK;
            let x = r.cx() - w / 2.0;
            p.icon(g::CHECK, rect(x, r.y, TICK - 3.0, r.h), 10.0, GREEN);
            label(p, done, rect(x + TICK, r.y, w - TICK, r.h), Color::WHITE);
        })?;
        let plate = |n: usize| {
            painted(row_wide(&widths, n, k) / k, TALL, &|p| {
                let r = p.area();
                p.fill(r, 11.0, Color::WHITE.alpha(0.16));
                p.fill(r.inset(1.0, 1.0), 10.0, DARK);
            })
        };
        let plate = [plate(3)?, plate(4)?];
        let corner = painted(CORNER, CORNER, &|p| {
            for (c, w) in [(Color::BLACK.alpha(0.45), 3.2), (Color::WHITE, 1.6)] {
                p.line((8.0, 2.5), (8.0, 8.0), w, c);
                p.line((2.5, 8.0), (8.0, 8.0), w, c);
            }
        })?;
        let t = tr("Copied!");
        let copied = painted(wide(t) + 18.0, 22.0, &|p| {
            let r = p.area();
            p.fill(r, 9.0, DARK);
            word(p, t, r, Color::WHITE);
        })?;
        let close = [button(g::CLOSE, 9.5, false)?, button(g::CLOSE, 9.5, true)?];
        let held = |lit: bool| {
            painted(ROUND, ROUND, &|p| {
                let r = p.area();
                p.circle(r.cx(), r.cy(), r.w / 2.0, DARK);
                p.circle(r.cx(), r.cy(), r.w / 2.0 - 1.0, if lit { Color::WHITE } else { Color::WHITE.alpha(0.94) });
                p.icon(g::PINNED, r, 11.0, INK);
            })
        };
        let pin = [[button(g::PIN, 11.0, false)?, button(g::PIN, 11.0, true)?], [held(false)?, held(true)?]];
        Ok(Tools { k, of: gfx.generation(), close, pin, corner, plate, row, saved, copied, widths })
    }
    fn widths(&self) -> Widths {
        self.widths
    }
}
/// What hangs on it on one of the screens.
struct Hung {
    close: SpriteVisual,
    pin: SpriteVisual,
    corner: SpriteVisual,
    plate: SpriteVisual,
    row: Vec<(Part, SpriteVisual)>,
    saved: SpriteVisual,
}
impl Hung {
    fn all(&self) -> impl Iterator<Item = &SpriteVisual> {
        [&self.corner, &self.plate, &self.pin, &self.close].into_iter().chain(self.row.iter().map(|r| &r.1)).chain([&self.saved])
    }
}

/// What it was before it was carried: where it lay, how wide it was, on which screen, and whether it was pinned and parked.
type Before = (Rect, f32, Monitor, (bool, bool));

struct Float {
    all: Bundle,
    /// How large it is in its own pixels and in units, and how wide it is shown, in units.
    size: (i32, i32),
    natural: (f32, f32),
    wide: f32,
    /// The screen it is on, and the pixels for a unit there.
    m: Monitor,
    k: f32,
    /// Where it is held, on the desktop, and how it lies around that.
    hand: Way<2>,
    lies: Way<4>,
    face: Face,
    skin: Rc<Skin>,
    of: u64,
    nodes: Vec<(isize, Node)>,
    hung: Vec<Hung>,
    /// For what that was made: whether it stays, and with which tools. And whether it is to be seen.
    hung_for: (bool, u64, u32),
    shows: bool,
    widths: Widths,
    /// The part of its screen that is not the bar's.
    room: Rect,
    /// It stays until somebody closes it.
    pinned: bool,
    /// It is where it came to by itself, and makes room for the next one.
    parked: bool,
    /// Nobody has touched it since, so it goes then.
    until: Option<Instant>,
    /// It is a file as it is now, or is becoming one: that turn of it.
    saved: bool,
    saving: Option<u32>,
    /// That did not work, so it does not go by itself.
    stuck: bool,
    /// It is on its way into the clipboard, and nothing of it is to be left: that turn of it. Then it only says so, and goes.
    removing: Option<u32>,
    leaves: bool,
    /// What takes the clicks.
    input: isize,
    /// The higher, the more of the others it lies on.
    top: u64,
    over: Option<Part>,
    /// "Copied", on each screen it is on.
    told: Vec<SpriteVisual>,
    told_until: Instant,
    /// The line that is only there once.
    hint: Option<(Instant, Layer, Vec<SpriteVisual>)>,
    /// The marks on it that nobody has kept have their dot.
    dot: Option<(Layer, Vec<SpriteVisual>)>,
    /// All of its pixels, as long as that takes: in the hand, and while it finds its size.
    whole: Option<Arc<Pixels>>,
    shown: (u32, u32),
    asked: bool,
    /// What it looks like now could not be painted, and what it has is from before that. So nothing of it is seen until that is done.
    blank: bool,
    /// Until then something on it still changes, though it lies there already.
    settles: Instant,
    /// Somebody draws on it, and it is not here meanwhile.
    away: bool,
}
impl Drop for Float {
    fn drop(&mut self) {
        win::destroy(self.input);
    }
}
impl Float {
    fn id(&self) -> u64 {
        self.all.of.id
    }
    fn hush(&mut self) {
        self.told.drain(..).for_each(|v| unhang(&v));
    }
    fn show(&self, p: &Pixels) -> windows::core::Result<()> {
        step(PIXELS)?;
        self.face.show((p.w, p.h), &p.bgra)
    }
    fn now(&self) -> Rect {
        let now = Instant::now();
        let ([x, y], [l, t, w, h]) = (self.hand.at(now), self.lies.at(now));
        rect(x + l, y + t, w, h)
    }
    /// Where it is going to be.
    fn there(&self) -> Rect {
        let ([x, y], [l, t, w, h]) = (self.hand.to, self.lies.to);
        rect(x + l, y + t, w, h)
    }
    fn end(&self) -> Instant {
        self.hand.end.max(self.lies.end).max(self.settles)
    }
    /// In pixels, for a width in units. The width is even, so what hangs in the middle lies between no pixels.
    fn box_of(&self, wide: f32, k: f32) -> (f32, f32) {
        let w = (wide * k / 2.0).round() * 2.0;
        (w, (w * self.size.1 as f32 / self.size.0 as f32).round().max(1.0))
    }
    fn on(&self, id: isize) -> bool {
        self.nodes.iter().any(|n| n.0 == id)
    }
    fn each(&self, views: &[View], f: impl Fn(&Node, (f32, f32)) -> windows::core::Result<()>) {
        for (id, n) in &self.nodes {
            if let Some(v) = views.iter().find(|v| v.m.id == *id) {
                let _ = f(n, (v.m.x as f32, v.m.y as f32));
            }
        }
    }
    fn set(&self, views: &[View]) {
        let (h, l) = (self.hand.to, self.lies.to);
        self.each(views, |n, o| n.at((h[0] - o.0, h[1] - o.1)).and_then(|_| n.lies(rect(l[0], l[1], l[2], l[3]))));
    }
    /// From now on it is held at this point. It stays as it is.
    fn hold(&mut self, (x, y): (f32, f32), views: &[View]) {
        let r = self.now();
        let w = (r.w / 2.0).round() * 2.0;
        self.hand = Way::still([x, y]);
        self.lies = Way::still([(r.x - x).round(), (r.y - y).round(), w, r.h.round()]);
        self.set(views);
    }
    fn fly(&mut self, to: (f32, f32), time: Duration, views: &[View]) {
        self.hand.go([to.0, to.1], time);
        self.each(views, |n, o| n.fly((to.0 - o.0, to.1 - o.1), time));
    }
    fn grow(&mut self, to: Rect, time: Duration, views: &[View]) {
        self.lies.go([to.x, to.y, to.w, to.h], time);
        self.each(views, |n, _| n.grow(to, time));
    }
    /// As wide as `self.wide` says, and the point it is held at stays the same one.
    fn fit(&mut self, time: Duration, views: &[View]) {
        let [l, t, w, h] = self.lies.at(Instant::now());
        let (nw, nh) = self.box_of(self.wide, self.k);
        self.grow(rect((l / w.max(1.0) * nw).round(), (t / h.max(1.0) * nh).round(), nw, nh), time, views);
    }
    /// Where something that hangs on it is, on the desktop.
    fn part(&self, p: Part) -> Rect {
        let (r, k) = (self.there(), self.k);
        let (round, out, corner) = (ROUND * k, OUT * k, CORNER * k);
        match p {
            Part::Picture => r,
            Part::Close => rect(r.right() + out - round, r.y - out, round, round),
            Part::Pin => rect(r.x - out, r.y - out, round, round),
            Part::Corner => rect(r.right() + 5.0 * k - corner, r.bottom() + 5.0 * k - corner, corner, corner),
            // Under it in the middle, but all of it on the screen, and never under the bar: then it lies on the picture.
            Part::Row => {
                let (w, h, room) = (row_wide(&self.widths, self.buttons(), k), TALL * k, self.room.inset(EDGE * k, EDGE * k));
                let x = (r.cx() - w / 2.0).min(room.right() - w).max(room.x);
                rect(x.round(), (r.bottom() + GAP * k).min(room.bottom() - h).max(room.y).round(), w, h)
            }
            p => {
                let (row, n) = (self.part(Part::Row), ROW.iter().position(|q| *q == p).unwrap_or(0));
                rect(row.x + row_from(&self.widths, n, k), row.y + (TALL - BUTTON) / 2.0 * k, self.widths[n] * k, BUTTON * k)
            }
        }
    }
    fn buttons(&self) -> usize {
        ROW.len() - !self.pinned as usize
    }
    fn hit(&self, (x, y): (i32, i32)) -> Part {
        let on = |p: &Part| self.part(*p).contains(x as f32, y as f32);
        let all = [Part::Close, Part::Pin].into_iter().chain(ROW[..self.buttons()].iter().copied()).chain([Part::Row, Part::Corner, Part::Picture]);
        all.filter(|p| self.shows || *p == Part::Picture).find(on).unwrap_or(Part::Row)
    }
    /// The button the pointer is on is lit.
    fn light(&self, t: &Tools) {
        for h in &self.hung {
            let lit = |v: &SpriteVisual, of: &[Layer; 2], p: Part| v.SetBrush(of[(self.over == Some(p)) as usize].brush());
            let _ = lit(&h.close, &t.close, Part::Close).and_then(|_| lit(&h.pin, &t.pin[self.pinned as usize], Part::Pin));
            for (n, (p, v)) in h.row.iter().enumerate() {
                let _ = lit(v, &t.row[n], *p);
            }
        }
    }
    /// The word of one button turns into the other.
    fn says_saved(&self, time: Duration) {
        let yes = self.saved as u32 as f32;
        for h in &self.hung {
            let _ = float::fade(&h.saved, yes, time).and_then(|_| h.row.iter().find(|r| r.0 == Part::Save).map_or(Ok(()), |r| float::fade(&r.1, 1.0 - yes, time)));
        }
    }
    /// Everything hangs where it belongs, however large the picture is and wherever it lies.
    fn place(&self) {
        let r = self.there();
        let to = |v: &SpriteVisual, p: Rect, (x, y): (f32, f32)| v.SetOffset(windows_numerics::Vector3 { X: (p.x - x).round(), Y: (p.y - y).round(), Z: 0.0 });
        for h in &self.hung {
            let low = (r.cx(), r.bottom());
            let _ = to(&h.close, self.part(Part::Close), (r.right(), r.y)).and_then(|_| to(&h.pin, self.part(Part::Pin), (r.x, r.y)));
            let _ = to(&h.corner, self.part(Part::Corner), (r.right(), r.bottom())).and_then(|_| to(&h.plate, self.part(Part::Row), low));
            let _ = to(&h.saved, self.part(Part::Save), low);
            h.row.iter().for_each(|(p, v)| _ = to(v, self.part(*p), low));
        }
    }
    /// Its buttons are there: always while it is new, and else as long as the pointer is on it.
    fn offers(&self) -> bool {
        !self.leaves && !self.away && self.removing.is_none() && (!self.pinned || self.over.is_some())
    }
    /// Its window takes the clicks where it is seen, and where its buttons are while they can be. `on`: the screens it is seen on.
    /// `through`: they go to what is under it.
    fn take_clicks(&self, on: &[(i32, i32, i32, i32)], through: bool) {
        if on.is_empty() {
            return win::visible(self.input, false);
        }
        let (there, row) = (self.there(), self.part(Part::Row));
        let (r, low, pad) = (Area::around(there), Area::around(row), (12.0 * self.k).ceil() as i32);
        let (x, y) = (r.x.min(low.x) - pad, r.y.min(low.y) - pad);
        let all = Area::new(x, y, r.right().max(low.right()) + pad - x, r.bottom().max(low.bottom()) + pad - y);
        win::place(self.input, all.x, all.y, all.w, all.h);
        let of = |r: Rect, round: f32| {
            let a = Area::around(r);
            (a.x, a.y, a.right(), a.bottom(), round as i32)
        };
        let mut boxes = vec![of(r.rect(), self.skin.round)];
        if self.shows {
            boxes.extend([Part::Close, Part::Pin].map(|p| self.part(p)).map(|r| of(r, r.h / 2.0)));
            boxes.extend([of(self.part(Part::Corner), 0.0), of(row, 11.0 * self.k)]);
            // On the way from one to the other nothing is lost sight of.
            let (x, w) = (there.x.max(row.x), there.right().min(row.right()));
            boxes.push(of(rect(x, there.bottom() - 1.0, (w - x).max(0.0), (row.y - there.bottom() + 2.0).max(0.0)), 0.0));
        }
        win::region_in(self.input, (all.x, all.y), if through { &[] } else { &boxes }, Some(on));
        if !win::is_visible(self.input) {
            win::visible(self.input, true);
        }
    }
}

/// What the hand does with it.
enum How {
    Carry,
    /// The corner is pulled: how wide it was, in pixels, and where the pointer was.
    Size(f32, i32),
    Give(Box<Giving>),
    /// One of its buttons is down.
    Press(Part),
}
struct Giving {
    id: u64,
    /// Which time this is. An answer to an earlier one is none to this one.
    drag: u64,
    seeker: Option<giving::Seeker>,
    /// Nothing is held down, and this says where the pointer goes and clicks.
    stroll: Option<giving::Stroll>,
    /// It ends by itself then, and at once when something else is full screen than there was.
    until: Instant,
    full: Vec<isize>,
    /// On which screens, each with the line around the field.
    ghosts: Vec<(isize, Ghost, SpriteVisual)>,
    ring: Ring,
    _words: [Layer; 2],
    size: (f32, f32),
    /// The one with the line around it, and the place of the pointer that is certain for.
    field: Option<giving::Field>,
    sure: Option<(i32, i32)>,
}
/// One that was let go. `released`: there, and what is there is not known yet. It is waited for until then, and otherwise that is when
/// nothing of it is seen any more.
struct Sent {
    until: Instant,
    released: Option<(i32, i32)>,
    g: Box<Giving>,
}
/// So long the program under the pointer has to say what is there once it was let go.
const ANSWERS: Duration = Duration::from_millis(400);
/// The picture is in the way of the field again, whatever became of the thread that pasted it.
struct Pasted(Link, u64);
impl Drop for Pasted {
    fn drop(&mut self) {
        let drag = self.1;
        self.0.send(Msg::Then(Box::new(move |a: &mut App| a.float_pasted(drag))));
    }
}
struct Hand {
    id: u64,
    how: How,
    from: (i32, i32),
    at: (i32, i32),
    when: Instant,
    speed: Speed,
    /// It has been lifted. A press that goes nowhere is a click.
    moved: bool,
    /// No button is held down any more: the next click says where it goes.
    free: bool,
    swayed: Instant,
    /// Where it was before, how wide, and whether it was pinned and parked.
    before: Before,
}

#[derive(Default)]
pub struct Floats {
    all: Vec<Float>,
    /// The screens there are.
    screens: Vec<Monitor>,
    views: Vec<View>,
    skins: Vec<(u64, Rc<Skin>)>,
    /// The deeper shadow for each way it can look, as long as something is in the hand.
    lifts: Vec<(Rc<Skin>, Rc<Lift>)>,
    tools: Vec<Rc<Tools>>,
    hand: Option<Hand>,
    /// Buttons that others have taken the place of.
    faded: Vec<(Instant, SpriteVisual)>,
    /// Those on their way out, until when, and the small one that went to a program.
    gone: Vec<(Instant, Float)>,
    giving: Option<Sent>,
    drags: u64,
    /// Which time is being pasted, and which picture that is.
    pasting: Vec<(u64, u64)>,
}
impl Floats {
    fn get(&mut self, id: u64) -> Option<&mut Float> {
        self.all.iter_mut().find(|f| f.id() == id)
    }
    pub(super) fn bundle(&mut self, id: u64) -> Option<&mut Bundle> {
        self.get(id).map(|f| &mut f.all)
    }
    pub(super) fn taken(&self) -> impl Iterator<Item = &Taken> {
        self.all.iter().map(|f| &f.all.of)
    }
    pub(super) fn has(&self, id: u64) -> bool {
        self.all.iter().any(|f| f.id() == id)
    }
    fn held(&self, id: u64) -> bool {
        self.hand.as_ref().is_some_and(|h| h.id == id)
    }
    /// Clicks go through it, as somebody means what is under it.
    fn passes(&self, id: u64) -> bool {
        self.hand.as_ref().is_some_and(|h| h.id == id && matches!(h.how, How::Give(_)))
            || self.giving.as_ref().is_some_and(|s| s.g.id == id && s.released.is_some())
            || self.pasting.iter().any(|p| p.1 == id)
    }
    /// Nothing of this is on the screens any more.
    fn strip(&self, g: &Giving) {
        for (id, ghost, line) in &g.ghosts {
            if let Some(v) = self.views.iter().find(|v| v.m.id == *id) {
                let _ = v.root.Children().map(|k| (k.Remove(&ghost.outer), k.Remove(line)));
            }
        }
    }
    fn sends(&mut self, s: Sent) {
        if let Some(old) = self.giving.replace(s) {
            self.strip(&old.g);
        }
    }
    fn skin(&mut self, gfx: &Rc<Gfx>, k: f32, cut: (f32, f32)) -> windows::core::Result<Rc<Skin>> {
        let of = gfx.generation();
        self.skins.retain(|s| s.0 == of && Rc::strong_count(&s.1) > 1);
        if let Some((_, s)) = self.skins.iter().find(|s| (s.1.k, (s.1.round, s.1.deep)) == (k, cut)) {
            return Ok(s.clone());
        }
        let s = Rc::new(Skin::new(gfx, k, cut)?);
        self.skins.push((of, s.clone()));
        Ok(s)
    }
    fn tools(&mut self, gfx: &Rc<Gfx>, k: f32) -> windows::core::Result<Rc<Tools>> {
        let of = gfx.generation();
        self.tools.retain(|t| t.of == of);
        if let Some(t) = self.tools.iter().find(|t| t.k == k) {
            return Ok(t.clone());
        }
        let t = Rc::new(Tools::new(gfx, k)?);
        self.tools.push(t.clone());
        Ok(t)
    }
    fn lift(&mut self, gfx: &Rc<Gfx>, s: &Rc<Skin>) -> Option<Rc<Lift>> {
        if let Some(l) = self.lifts.iter().find(|l| Rc::ptr_eq(&l.0, s)) {
            return Some(l.1.clone());
        }
        let l = Rc::new(Lift::new(gfx, s).ok()?);
        self.lifts.push((s.clone(), l.clone()));
        Some(l)
    }
    /// A window for each of these screens that has none yet, and in it all that is to be seen there.
    fn open(&mut self, gfx: &Rc<Gfx>, all: &[Monitor], wants: impl Fn(&Float, &Monitor) -> bool) -> windows::core::Result<()> {
        for m in all {
            if !self.all.iter().any(|f| wants(f, m) && !f.on(m.id)) {
                continue;
            }
            step(OPENS)?;
            if !self.views.iter().any(|v| v.m.id == m.id) {
                self.views.push(View::new(gfx, m)?);
            }
            let v = self.views.iter().find(|v| v.m.id == m.id).unwrap();
            for i in 0..self.all.len() {
                let f = &self.all[i];
                if !wants(f, m) || f.on(m.id) {
                    continue;
                }
                // Under those that lie on it elsewhere.
                let over = self.all.iter().filter(|o| o.top > f.top).filter_map(|o| Some((o.top, o.nodes.iter().find(|n| n.0 == m.id)?.1.outer.clone()))).min_by_key(|o| o.0);
                let f = &mut self.all[i];
                let n = Node::new(gfx, &f.face, &f.skin)?;
                if f.away || f.blank {
                    n.outer.SetOpacity(0.0)?;
                }
                let ([x, y], l) = (f.hand.to, f.lies.to);
                n.at((x - m.x as f32, y - m.y as f32))?;
                n.lies(rect(l[0], l[1], l[2], l[3]))?;
                let kids = v.root.Children()?;
                match over {
                    Some((_, o)) => kids.InsertBelow(&n.outer, &o)?,
                    None => kids.InsertAtTop(&n.outer)?,
                }
                f.nodes.push((m.id, n));
            }
        }
        Ok(())
    }
    fn highest(&self) -> u64 {
        self.all.iter().map(|f| f.top).max().unwrap_or(0)
    }
    fn comes_on_top(&mut self, id: u64) {
        let top = self.highest() + 1;
        let Some(f) = self.all.iter_mut().find(|f| f.id() == id) else { return };
        f.top = top;
        f.each(&self.views, |n, _| {
            let kids = n.outer.Parent()?.Children()?;
            kids.Remove(&n.outer)?;
            kids.InsertAtTop(&n.outer)
        });
    }
}
/// It touches this screen, with its shadow.
fn touches(r: Rect, k: f32, m: &Monitor) -> bool {
    !Area::around(r).grown((34.0 * k) as i32).meet(screen::area(m)).is_empty()
}
/// All of a picture as it was kept last, with its marks and nothing else.
fn whole(of: &Taken) -> Option<Arc<Pixels>> {
    let under = match &of.under {
        Under::Plain(p) => p.clone(),
        Under::Packed(b) => Arc::new(image::decode(b, 0).ok()?),
    };
    if of.edits.now == History::default().now {
        return Some(under);
    }
    let size = (under.w as i32, under.h as i32);
    let p = Pixels { w: under.w, h: under.h, bgra: render(&under.bgra, size, &of.edits.now, of.k / of.zoom) };
    let keep = of.edits.now.keep(size);
    Some(Arc::new(if keep == Area::new(0, 0, size.0, size.1) { p } else { cut(&p, keep) }))
}
/// How large that is, without unpacking it.
fn size_of(of: &Taken) -> (i32, i32) {
    let all = match &of.under {
        Under::Plain(p) => (p.w as i32, p.h as i32),
        Under::Packed(b) => {
            let n = |at: usize| b.get(at..at + 4).map_or(1, |b| u32::from_be_bytes(b.try_into().unwrap()) as i32);
            (n(16), n(20))
        }
    };
    let keep = of.edits.now.keep(all);
    (keep.w.max(1), keep.h.max(1))
}

impl App {
    // On the screens.

    pub(crate) fn float_k(&self, m: &Monitor) -> f32 {
        self.screen(m.id).map_or(m.scale * self.st.size(), |s| s.scale)
    }
    /// How round it is, in pixels: a window as its window was, and anything else only a little.
    /// And how far into it what lies around it may reach, in pixels as well: a very long one is so low that there is hardly any room.
    fn float_cut(of: &Taken, shown: f32, natural: (f32, f32), m: &Monitor, k: f32) -> (f32, f32) {
        let own = of.round * shown / natural.0.max(1.0);
        let round = if of.round > 0.0 { own.max(6.0) * k } else { 3.0 * k };
        let least = afloat::within(0.0, natural, (m.w as f32 / k, m.h as f32 / k));
        let half = (least * k * natural.1 / natural.0.max(1.0) / 2.0 - 1.0).max(0.0);
        let round = (round.min(half) * 2.0).floor() / 2.0;
        (round, (half - round).min(Skin::DEEP * k).floor())
    }
    /// The windows of the bar on that screen: all of this lies under them once it rests.
    fn over_floats(&self, id: isize) -> Vec<isize> {
        self.screen(id).map_or(vec![], |s| vec![s.show, s.input])
    }
    /// One that is new on the screens. `r`: where it is. Without a `picture` nothing is seen of it until that is unpacked.
    fn float_new(&mut self, all: Bundle, picture: Option<&Arc<Pixels>>, r: Rect, m: Monitor) -> Result<u64, Box<Bundle>> {
        let (k, size) = (self.float_k(&m), size_of(&all.of));
        let natural = (size.0 as f32 / all.of.k, size.1 as f32 / all.of.k);
        let wide = afloat::popup(natural, (m.w as f32 / k, m.h as f32 / k)).0;
        let cut = Self::float_cut(&all.of, wide, natural, &m, k);
        let room = self.float_room_on(&m);
        let mut made = || -> windows::core::Result<_> {
            let face = Face::new(&self.gfx)?;
            step(PIXELS)?;
            picture.map_or(Ok(()), |p| face.show((p.w, p.h), &p.bgra))?;
            let skin = self.work.floats.skin(&self.gfx, k, cut)?;
            face.wear(&skin)?;
            let widths = self.work.floats.tools(&self.gfx, k)?.widths();
            Ok((face, skin, widths, win::handle()?))
        };
        let Ok((face, skin, widths, input)) = made() else { return Err(Box::new(all)) };
        let (id, of) = (all.of.id, self.gfx.generation());
        self.work.floats.screens = self.displays();
        let top = self.work.floats.highest() + 1;
        let (hand, lies) = (Way::still([r.x, r.y]), Way::still([0.0, 0.0, r.w, r.h]));
        self.work.floats.all.push(Float {
            all,
            size,
            natural,
            wide,
            m,
            k,
            hand,
            lies,
            face,
            skin,
            of,
            nodes: vec![],
            hung: vec![],
            hung_for: (false, 0, 0),
            shows: false,
            widths,
            room,
            pinned: false,
            parked: true,
            until: None,
            saved: false,
            saving: None,
            stuck: false,
            removing: None,
            leaves: false,
            input,
            top,
            over: None,
            told: vec![],
            told_until: Instant::now(),
            hint: None,
            dot: None,
            whole: picture.cloned(),
            shown: (0, 0),
            asked: false,
            blank: picture.is_none(),
            settles: Instant::now(),
            away: false,
        });
        Ok(id)
    }
    /// A new one. `from`: where it was taken, on the desktop, and `seen`: it is there already. From there it glides to the corner of its
    /// screen. It never takes the keyboard.
    pub(super) fn float_arrives(&mut self, of: Taken, picture: &Arc<Pixels>, from: Rect, m: Monitor, seen: bool) {
        let id = of.id;
        let filing = self.work.filing.take_if(|f| f.0 == id);
        match self.float_comes(Bundle { of, waits: false, filing }, Some(picture), from, m, seen) {
            Ok(()) => self.float_hints(id),
            Err(b) => {
                // Nobody can say what is to become of it, so it is as if they had left it alone.
                if self.st.cfg.tools.save {
                    self.keep_picture(id, saves(b.of.clone()), b.filing);
                }
                self.part_with(Bundle { filing: None, ..*b });
                self.tell(Said::Trouble(tr("The picture could not be shown"), ""));
            }
        }
    }
    fn float_comes(&mut self, b: Bundle, picture: Option<&Arc<Pixels>>, from: Rect, m: Monitor, seen: bool) -> Result<(), Box<Bundle>> {
        let (gfx, all, screen, shine) = (self.gfx.clone(), self.displays(), m.id, self.motion.shine());
        let id = self.float_new(b, picture, from, m).inspect_err(|_| slip())?;
        let fl = &mut self.work.floats;
        if fl.open(&gfx, &all, |f, m| f.id() == id && (m.id == screen || touches(f.there(), f.k, m))).is_err() {
            slip();
        }
        let f = fl.all.iter().find(|f| f.id() == id).unwrap();
        for v in fl.views.iter_mut().filter(|v| f.on(v.m.id) && !v.up) {
            v.up = true;
            win::raise(v.win);
        }
        if !seen && !f.blank {
            f.each(&fl.views, |n, _| n.outer.SetOpacity(0.0).and_then(|_| float::fade(&n.outer, 1.0, shine)));
        }
        self.float_dots(id);
        self.floats_park(screen, self.motion.homing().0);
        self.float_follows(id);
        Ok(())
    }
    /// One that was closed is in its corner again, with all that was drawn on it. Says whether that is so.
    pub(super) fn float_shows_up(&mut self, b: Bundle) -> bool {
        let all = self.displays();
        let Some(m) = all.iter().find(|m| m.id == b.of.screen).or(all.first()).cloned() else { return false };
        let (k, size, room) = (self.float_k(&m), size_of(&b.of), self.float_room_on(&m));
        let (w, h) = afloat::popup((size.0 as f32 / b.of.k, size.1 as f32 / b.of.k), (m.w as f32 / k, m.h as f32 / k));
        let r = rect((room.right() - (w + MARGIN) * k).round(), (room.bottom() - (h + MARGIN + GAP + TALL) * k).round(), (w * k).round(), (h * k).round());
        self.float_comes(b, None, r, m, true).map_err(|b| self.part_with(*b)).is_ok()
    }
    /// The first time only: that it can be carried away, which nobody guesses.
    fn float_hints(&mut self, id: u64) {
        if self.st.cfg.tools.hinted {
            return;
        }
        let (gfx, calm) = (self.gfx.clone(), self.motion.reduced);
        let Some(f) = self.work.floats.get(id) else { return };
        let (r, k, edge) = (f.there(), f.k, f.room.right() - EDGE * f.k);
        let made = || -> windows::core::Result<_> {
            let (t, l) = (tr("Move it wherever you like."), gfx.layer()?);
            let (w, h) = ((gfx.shared.measure(t, WORDS_SIZE, 600, None).0.ceil() / 2.0).ceil() * 2.0 + 2.0 * SIDE, 28.0);
            l.paint(w, h, k, |p| {
                let r = p.area();
                p.fill(r, 9.0, DARK);
                label(p, t, r, Color::WHITE);
            })?;
            let x = (r.cx() - w * k / 2.0).min(edge - w * k) - r.cx();
            let on = |n: &Node| {
                let v = n.hangs(n.inner(), &l, (0.5, 0.0), (x.round(), (-(OUT + 4.0 + h) * k).round()))?;
                float::flash(&v, HINT, calm)?;
                windows::core::Result::Ok(v)
            };
            let all = f.nodes.iter().map(|n| on(&n.1)).collect::<windows::core::Result<Vec<_>>>()?;
            Ok((Instant::now() + HINT, l, all))
        };
        f.hint = made().ok();
        if f.hint.is_some() {
            self.after(Tick::Float, HINT.as_millis() as u64 + 30);
            self.set(|c| c.tools.hinted = true);
        }
    }
    /// The new ones stand over one another in the corner of their screen, the newest one at the bottom, and all of each can be reached.
    /// Where there is no room for one more, the next column begins.
    fn floats_park(&mut self, screen: isize, time: Duration) {
        let fl = &self.work.floats;
        let mut all: Vec<&Float> = fl.all.iter().filter(|f| f.m.id == screen && f.parked && !f.away && !f.leaves && !fl.held(f.id()) && !self.float_is_drawn_on(f.id())).collect();
        all.sort_by_key(|f| std::cmp::Reverse(f.id()));
        let Some(m) = all.first().map(|f| f.m.clone()) else { return };
        let room = self.float_room_on(&m);
        let (mut y, mut right, mut column) = (f32::MAX, room.right(), 0f32);
        let mut to = vec![];
        for f in all {
            let (k, (w, h)) = (f.k, f.box_of(f.wide, f.k));
            let (margin, wide) = (MARGIN * k, w.max(row_wide(&f.widths, ROW.len(), k)));
            let tall = h + (OUT + GAP + TALL) * k;
            if y == f32::MAX {
                (y, right) = (room.bottom() - margin, room.right() - margin);
            } else if y - tall < room.y + EDGE * k {
                (y, right, column) = (room.bottom() - margin, (right - column - margin).max(room.x + margin + wide), 0.0);
            }
            let r = rect((right - wide / 2.0 - w / 2.0).round(), (y - tall + OUT * k).round(), w, h);
            (y, column) = (y - tall - margin * 0.6, column.max(wide));
            if f.there() != r {
                to.push((f.id(), r));
            }
        }
        to.into_iter().for_each(|(id, r)| self.float_goes(id, r, time));
    }
    /// Which of its buttons are there, and whether, follows from what is so. Nobody else says it.
    fn float_offers(&mut self, id: u64) {
        let (gfx, time, opens) = (self.gfx.clone(), self.motion.glimpse(), self.float_is_drawn_on(id));
        let fl = &mut self.work.floats;
        let held = fl.hand.as_ref().is_some_and(|h| h.id == id && (h.moved && matches!(h.how, How::Carry) || matches!(h.how, How::Give(_))));
        let Some(f) = fl.get(id) else { return };
        let (k, was, shows) = (f.k, f.shows, f.offers() && !held && !opens);
        let now = Instant::now();
        if shows {
            let Ok(t) = fl.tools(&gfx, k) else { return slip() };
            let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
            f.widths = t.widths();
            let wanted = (f.pinned, t.of, k.to_bits());
            if f.hung.len() != f.nodes.len() || f.hung_for != wanted {
                // What was there goes while the other comes.
                let time = if was { time } else { Duration::ZERO };
                for v in f.hung.drain(..).flat_map(|h| h.all().cloned().collect::<Vec<_>>()) {
                    let _ = float::fade(&v, 0.0, time);
                    fl.faded.push((now + time, v));
                }
                f.hung = hang(f, &t, time).unwrap_or_default();
                f.hung_for = wanted;
            }
            f.place();
            f.light(&t);
        }
        let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
        f.shows = shows;
        if was != shows {
            // They come once it has nearly arrived.
            let late = if shows { f.lies.end.saturating_duration_since(now).mul_f32(0.5) } else { Duration::ZERO };
            f.each(&fl.views, |n, _| float::fade_late(&n.tools, shows as u32 as f32, time, late));
            self.float_clicks(id);
        }
        if was != shows || !self.work.floats.faded.is_empty() {
            self.after(Tick::Float, 400);
        }
        self.float_clock();
    }
    /// Nobody touches a new one: then it goes after a while. There is one timer for all of them, and none if none waits.
    fn float_clock(&mut self) {
        let (now, opens) = (Instant::now(), self.work.on_float.as_ref().map(|o| o.id));
        let w = &mut self.work;
        let owes = |id: u64| w.trail.iter().any(|t| t.id == id && t.owes && t.done == t.turn);
        let hand = w.floats.hand.as_ref().map(|h| h.id);
        for f in &mut w.floats.all {
            let id = Some(f.id());
            let busy = f.pinned || f.over.is_some() || f.away || f.saving.is_some() || f.removing.is_some() || f.stuck || f.all.waits || hand == id || opens == id;
            if f.leaves {
                continue;
            }
            f.until = if busy || owes(f.id()) { None } else { f.until.or(Some(now + if f.saved { SAVED } else { UNTOUCHED })) };
        }
        self.cancel(Tick::Shot(Due::Leaves));
        if let Some(t) = self.work.floats.all.iter().filter_map(|f| f.until).min() {
            self.at(Tick::Shot(Due::Leaves), t);
        }
    }
    /// The time of some of them is over. Nothing is lost by that: it is saved first, if somebody wants that at all.
    pub(super) fn floats_leave(&mut self) {
        let now = Instant::now();
        let due: Vec<(u64, bool)> = self.work.floats.all.iter().filter(|f| f.until.is_some_and(|t| t <= now)).map(|f| (f.id(), f.leaves || f.saved)).collect();
        for (id, done) in due {
            if !done && self.st.cfg.tools.save {
                self.float_saves(id);
            } else if let Some(b) = self.float_leaves(id, self.motion.shine()) {
                self.part_with(b);
            }
        }
        self.float_clock();
    }
    fn float_taken(&mut self, id: u64, how: How, at: (i32, i32)) {
        if self.work.floats.hand.as_ref().is_some_and(|h| h.free) {
            self.float_never_mind();
        }
        if let Some(s) = self.work.floats.giving.take_if(|s| s.released.is_some()) {
            // Nobody waits for that one any more.
            self.float_settles(s.g, None);
        }
        let now = Instant::now();
        let Some(before) = self.work.floats.get(id).map(|f| (f.there(), f.wide, f.m.clone(), (f.pinned, f.parked))) else { return };
        self.work.floats.hand = Some(Hand { id, how, from: at, at, when: now, speed: Speed::default(), moved: false, free: false, swayed: now, before });
        // An earlier press does not count.
        if !self.run.hands_off {
            util::pressed(VK_ESCAPE);
        }
        self.later(Tick::FloatKey, 60);
        self.link.send(Msg::Then(Box::new(move |a: &mut App| a.float_ready(id))));
    }
    /// It may go to any screen now, and there it has another shadow. All that is made while the hand has not gone far yet, one thing at a
    /// time, so that a move that comes in between does not wait.
    fn float_ready(&mut self, id: u64) {
        let more = |a: &App| a.link.send(Msg::Then(Box::new(move |a: &mut App| a.float_ready(id))));
        let (all, gfx) = (self.displays(), self.gfx.clone());
        let ks: Vec<f32> = all.iter().map(|m| self.float_k(m)).collect();
        let fl = &mut self.work.floats;
        let Some(moved) = fl.hand.as_ref().filter(|h| h.id == id && matches!(h.how, How::Carry)).map(|h| h.moved) else { return };
        let Some(f) = fl.all.iter().find(|f| f.id() == id) else { return };
        let skin = f.skin.clone();
        let looks: Vec<_> = all.iter().zip(&ks).map(|(m, k)| (*k, Self::float_cut(&f.all.of, f.wide, f.natural, m, *k))).collect();
        if let Some(m) = all.iter().find(|m| !f.on(m.id)) {
            if fl.open(&gfx, std::slice::from_ref(m), |f, _| f.id() == id).is_err() {
                return slip();
            }
            if moved {
                let lift = fl.lift(&gfx, &skin);
                if let (Some(l), Some(f)) = (lift, fl.all.iter().find(|f| f.id() == id)) {
                    f.nodes.iter().filter(|n| n.0 == m.id).for_each(|n| _ = n.1.lifted(&l, Duration::ZERO));
                }
            }
            self.floats_aside();
        } else if let Some(v) = fl.views.iter_mut().find(|v| !v.up) {
            v.up = true;
            win::raise(v.win);
        } else {
            let had = fl.lifts.len();
            for (k, cut) in looks {
                let Ok(s) = fl.skin(&gfx, k, cut) else { return slip() };
                if fl.lift(&gfx, &s).is_none() {
                    return slip();
                }
                if fl.lifts.len() > had {
                    break;
                }
            }
            if fl.lifts.len() == had {
                // All is there. The dot belongs on each screen as well.
                return self.float_dots(id);
            }
        }
        more(self);
    }
    /// It comes up from where it lies: over the bar, and with a deeper shadow.
    fn float_lifts(&mut self) {
        let (all, m, gfx) = (self.displays(), self.motion, self.gfx.clone());
        let fl = &mut self.work.floats;
        let Some(h) = &mut fl.hand else { return };
        h.moved = true;
        let (id, at) = (h.id, (h.at.0 as f32, h.at.1 as f32));
        if fl.open(&gfx, &all, |f, m| f.id() == id && f.m.id == m.id).is_err() {
            slip();
        }
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return };
        for v in fl.views.iter_mut().filter(|v| !v.up && f.on(v.m.id)) {
            v.up = true;
            win::raise(v.win);
        }
        f.hold(at, &fl.views);
        // Whoever carries it somewhere wants it there.
        (f.over, f.pinned, f.parked, f.shows) = (None, true, false, false);
        let skin = f.skin.clone();
        let lift = fl.lift(&gfx, &skin);
        let Some(f) = fl.all.iter().find(|f| f.id() == id) else { return };
        f.each(&fl.views, |n, _| {
            float::fade(&n.tools, 0.0, m.glimpse())?;
            lift.as_ref().map_or(Ok(()), |l| n.lifted(l, m.shine()))
        });
        fl.comes_on_top(id);
        win::cursor(win::Cursor::Hand);
        self.floats_aside();
        self.float_sharpen(id);
    }
    /// The dot of what nobody has kept, as on the small one in the bar.
    fn float_dots(&mut self, id: u64) {
        let (gfx, c) = (self.gfx.clone(), self.st.pal.accent);
        let Some(f) = self.work.floats.get(id) else { return };
        if let Some((_, old)) = f.dot.take() {
            for ((_, n), v) in f.nodes.iter().zip(old) {
                let _ = n.inner().Children().and_then(|k| k.Remove(&v));
            }
        }
        if !f.all.waits {
            return;
        }
        let made = || -> windows::core::Result<_> {
            let l = gfx.layer()?;
            l.paint(9.0, 9.0, f.k, |p| {
                p.circle(4.5, 4.5, 4.5, Color::BLACK.alpha(0.4));
                p.circle(4.5, 4.5, 3.5, c);
            })?;
            let all = f.nodes.iter().map(|(_, n)| {
                let v = n.hangs(n.inner(), &l, (1.0, 0.0), ((-6.0 * f.k).round(), (-3.0 * f.k).round()))?;
                // Under the cross, which has the same corner.
                let kids = n.inner().Children()?;
                kids.Remove(&n.tools)?;
                kids.InsertAtTop(&n.tools)?;
                Ok(v)
            });
            let all = all.collect::<windows::core::Result<Vec<_>>>()?;
            Ok((l, all))
        };
        f.dot = made().ok();
    }

    // Its pixels.

    fn float_is_drawn_on(&self, id: u64) -> bool {
        self.work.on_float.as_ref().is_some_and(|o| o.id == id)
    }
    /// As many pixels as it is shown in, no more and no less. They are made on another thread, and until then it is seen a little soft.
    fn float_sharpen(&mut self, id: u64) {
        let link = self.link.clone();
        if self.float_is_drawn_on(id) {
            return;
        }
        let Some(f) = self.work.floats.get(id) else { return };
        let to = (f.lies.to[2] as u32, f.lies.to[3] as u32);
        if f.asked || f.shown == to && !f.face.stale() {
            return;
        }
        if !f.blank && !f.face.stale() && f.whole.is_some() && Instant::now() < f.lies.end && f.lies.from[2] > f.lies.to[2] {
            // It has more pixels than it needs, and still is as large as that. This is asked once more when it rests.
            return;
        }
        f.asked = true;
        let (all, of) = (f.whole.clone(), f.all.of.clone());
        util::urgent_thread("afloat", move || {
            let all = all.or_else(|| whole(&of));
            let less = all.as_ref().filter(|p| to.0 <= p.w && to.1 <= p.h && to != (p.w, p.h)).map(|p| {
                let bgra = afloat::smaller(&p.bgra, (p.w as usize, p.h as usize), (to.0 as usize, to.1 as usize));
                Pixels { w: to.0, h: to.1, bgra }
            });
            link.send(Msg::Then(Box::new(move |a: &mut App| a.float_sharp(id, of.look, to, all, less))));
        });
    }
    fn float_sharp(&mut self, id: u64, look: Arc<AtomicBool>, to: (u32, u32), all: Option<Arc<Pixels>>, less: Option<Pixels>) {
        let (gfx, of, drawn_on) = (self.gfx.clone(), self.gfx.generation(), self.float_is_drawn_on(id));
        let time = self.motion.shine();
        // Of before it was drawn on: something may be covered now, and new ones are on their way.
        let Some(f) = self.work.floats.get(id).filter(|f| Arc::ptr_eq(&f.all.of.look, &look)) else { return };
        f.asked = false;
        if drawn_on {
            return;
        }
        let Some(all) = all.filter(|a| (a.w as i32, a.h as i32) == f.size) else { return slip() };
        let p = less.as_ref().unwrap_or(&all);
        if f.show(p).is_err() {
            return slip();
        }
        let blank = std::mem::take(&mut f.blank);
        f.shown = to;
        f.whole = Some(all.clone());
        if f.of != of {
            // The graphics card is another one, or the same one again: what lies around it is gone as well.
            f.of = of;
            let (k, cut) = (f.k, (f.skin.round, f.skin.deep));
            if let Ok(s) = self.work.floats.skin(&gfx, k, cut) {
                let f = self.work.floats.get(id).unwrap();
                let _ = f.face.wear(&s);
                f.nodes.iter().for_each(|(_, n)| _ = n.wear(&s));
                f.skin = s;
            }
            self.float_dots(id);
            self.float_offers(id);
        }
        if blank {
            let fl = &self.work.floats;
            fl.all.iter().filter(|f| f.id() == id).for_each(|f| f.each(&fl.views, |n, _| float::fade(&n.outer, 1.0, time)));
            self.float_clicks(id);
        }
        // It may be another size by now.
        self.float_sharpen(id);
        if self.work.floats.hand.is_none() {
            self.after(Tick::Float, 30);
        }
    }

    // The hand.

    /// Something happened with a picture that floats, or while one is in the hand. Says whether it did.
    pub fn over_float(&mut self, e: &Ev) -> bool {
        if matches!(self.grab, Grab::Float) {
            match *e {
                Ev::Move(_, x, y) => {
                    self.last = (x, y);
                    self.float_moves((x, y));
                }
                Ev::Release(_, Button::Left, x, y) => {
                    self.last = (x, y);
                    if self.work.floats.hand.as_ref().is_some_and(|h| h.at != (x, y)) {
                        self.float_moves((x, y));
                    }
                    self.grab = Grab::None;
                    win::capture(None);
                    self.float_let_go(true);
                }
                Ev::Wheel(_, d, x, y) => self.float_wheel(d, (x, y)),
                Ev::Key(k) if k == VK_ESCAPE.0 => self.float_never_mind(),
                Ev::Lost if !win::captured() && !self.run.hands_off => self.let_go(),
                Ev::Lost | Ev::Press(..) | Ev::Release(..) | Ev::Leave(_) | Ev::Aside(..) => {}
                _ => return false,
            }
            return true;
        }
        let (Ev::Move(h, ..) | Ev::Leave(h) | Ev::Press(h, ..) | Ev::Release(h, ..) | Ev::Wheel(h, ..) | Ev::Aside(h, ..)) = e else { return false };
        let Some(id) = self.work.floats.all.iter().find(|f| f.input == *h).map(|f| f.id()) else { return false };
        match *e {
            Ev::Move(_, x, y) => {
                self.last = (x, y);
                if let Some(n) = self.pointer.and_then(|p| self.screens.iter().position(|s| s.input == p.0)) {
                    self.point(n, None);
                }
                self.float_pointed(id, Some((x, y)));
            }
            Ev::Leave(_) => self.float_pointed(id, None),
            Ev::Press(h, b, x, y) => {
                self.last = (x, y);
                self.float_pointed(id, Some((x, y)));
                let part = self.work.floats.get(id).and_then(|f| f.over).unwrap_or(Part::Picture);
                match (b, part) {
                    (Button::Left, Part::Row) => {}
                    (Button::Middle, _) => self.close_float(id),
                    (Button::Left, part) => {
                        self.close(false);
                        win::capture(Some(h));
                        self.grab = Grab::Float;
                        let wide = self.work.floats.get(id).map_or(0.0, |f| f.there().w);
                        let how = match part {
                            Part::Picture => How::Carry,
                            Part::Corner => {
                                self.work.floats.comes_on_top(id);
                                How::Size(wide, x)
                            }
                            Part::Give => {
                                self.float_gives(id, (x, y));
                                return true;
                            }
                            p => How::Press(p),
                        };
                        self.float_taken(id, how, (x, y));
                    }
                    _ => {}
                }
            }
            Ev::Wheel(_, d, x, y) => {
                self.last = (x, y);
                self.float_sized(id, d, (x, y));
            }
            _ => {}
        }
        true
    }
    /// The pointer is there, or has left it. What stays by itself has its buttons only meanwhile.
    fn float_pointed(&mut self, id: u64, at: Option<(i32, i32)>) {
        let Some(f) = self.work.floats.get(id).filter(|f| !f.away && !f.leaves) else { return };
        let over = at.map(|p| f.hit(p));
        win::cursor(match over {
            Some(Part::Corner) => win::Cursor::Fall,
            None | Some(Part::Row) => win::Cursor::Arrow,
            _ => win::Cursor::Hand,
        });
        if std::mem::replace(&mut f.over, over) != over {
            self.float_offers(id);
        }
    }
    fn float_moves(&mut self, at: (i32, i32)) {
        let (now, motion) = (Instant::now(), self.motion);
        let Some(h) = &mut self.work.floats.hand else { return };
        let (id, by) = (h.id, ((at.0 - h.at.0) as f32, (at.1 - h.at.1) as f32));
        let ms = now.saturating_duration_since(h.when).as_secs_f32() * 1000.0;
        let far = ((at.0 - h.from.0) as f32).hypot((at.1 - h.from.1) as f32);
        (h.at, h.when) = (at, now);
        match &h.how {
            How::Press(_) => return,
            How::Give(_) => return self.float_seeks(at),
            How::Size(wide, x) => {
                let to = wide + (at.0 - x) as f32;
                h.moved = true;
                let fl = &mut self.work.floats;
                let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return };
                f.wide = afloat::within(to / f.k, f.natural, (f.m.w as f32 / f.k, f.m.h as f32 / f.k));
                let r = f.now();
                f.hand = Way::still([r.x.round(), r.y.round()]);
                let (w, h) = f.box_of(f.wide, f.k);
                f.lies = Way::still([0.0, 0.0, w, h]);
                f.set(&fl.views);
                f.place();
                (f.pinned, f.parked) = (true, false);
                self.float_reaches(id);
                return;
            }
            How::Carry => {}
        }
        h.speed.tell(by, ms);
        let speed = h.speed.aside();
        if !h.moved {
            let k = self.work.floats.get(id).map_or(1.0, |f| f.k);
            if far <= STILL * k {
                return;
            }
            self.float_lifts();
        }
        let fl = &mut self.work.floats;
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return };
        let p = (at.0 as f32, at.1 as f32);
        f.hand = Way::still([p.0, p.1]);
        f.each(&fl.views, |n, o| n.at((p.0 - o.0, p.1 - o.1)));
        let h = fl.hand.as_mut().unwrap();
        // It leans into the way it is carried, a little. As a part of the screen, so that it is the same on a large one.
        let lean = (1700.0 * speed / f.m.w.max(1) as f32).clamp(-4.0, 4.0);
        if !motion.reduced && lean.abs() > 0.15 && now.saturating_duration_since(h.swayed) > Duration::from_millis(8) {
            h.swayed = now;
            f.each(&fl.views, |n, _| n.sway(lean, Duration::from_millis(600)));
        }
        let other = fl.views.iter().find(|v| v.m.id != f.m.id && screen::area(&v.m).contains(at.0, at.1)).map(|v| v.m.clone());
        if let Some(m) = other {
            self.float_crosses(id, m);
        }
    }
    /// It is on another screen now. If a unit has another size there it grows or shrinks around the hand, and all around it is made for that.
    fn float_crosses(&mut self, id: u64, m: Monitor) {
        let (k, gfx, motion) = (self.float_k(&m), self.gfx.clone(), self.motion);
        let fl = &mut self.work.floats;
        let Some(f) = fl.get(id) else { return };
        let same = f.k == k;
        (f.m, f.k) = (m, k);
        if same {
            return;
        }
        let cut = Self::float_cut(&f.all.of, f.wide, f.natural, &f.m, k);
        if let Ok(s) = fl.skin(&gfx, k, cut) {
            let lift = fl.lift(&gfx, &s);
            let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
            let _ = f.face.wear(&s);
            f.each(&fl.views, |n, _| n.wear(&s).and_then(|_| lift.as_ref().map_or(Ok(()), |l| n.lifted(l, Duration::ZERO))));
            f.skin = s;
        }
        let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
        f.fit(motion.seek(), &fl.views);
        self.float_dots(id);
        self.float_sharpen(id);
    }
    fn float_wheel(&mut self, delta: i32, at: (i32, i32)) {
        if let Some(id) = self.work.floats.hand.as_ref().filter(|h| matches!(h.how, How::Carry)).map(|h| h.id) {
            self.float_sized(id, delta, at);
        }
    }
    /// The wheel makes it larger or smaller around the pointer.
    fn float_sized(&mut self, id: u64, delta: i32, at: (i32, i32)) {
        let time = self.motion.seek();
        let fl = &mut self.work.floats;
        let held = fl.held(id);
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id && !f.away) else { return };
        let wide = afloat::within(afloat::wheeled(f.wide, delta), f.natural, (f.m.w as f32 / f.k, f.m.h as f32 / f.k));
        if wide == f.wide {
            return;
        }
        f.wide = wide;
        f.hold((at.0 as f32, at.1 as f32), &fl.views);
        f.fit(time, &fl.views);
        if held {
            // The rest follows once it is let go.
            self.float_reaches(id);
        } else {
            self.float_follows(id);
        }
    }
    /// The hand has let go of it. `on_purpose`: and was not just interrupted.
    pub fn float_let_go(&mut self, on_purpose: bool) {
        self.cancel(Tick::FloatKey);
        let Some(h) = self.work.floats.hand.take() else { return };
        let id = h.id;
        match h.how {
            How::Give(g) if on_purpose && !h.free && ((h.at.0 - h.from.0) as f32).hypot((h.at.1 - h.from.1) as f32) <= 2.0 * STILL * self.work.floats.get(id).map_or(1.0, |f| f.k) => {
                self.float_strolls_on(g, (id, h.at, h.before));
            }
            How::Give(g) if on_purpose && g.sure != Some(h.at) => {
                // What is there now is not known yet. What was there before does not count.
                self.work.floats.sends(Sent { until: Instant::now() + ANSWERS, released: Some(h.at), g });
                self.after(Tick::Float, ANSWERS.as_millis() as u64 + 5);
                self.later(Tick::FloatKey, 60);
            }
            How::Give(g) => {
                let to = g.field.filter(|_| on_purpose);
                self.float_settles(g, to);
            }
            How::Press(p) => {
                if on_purpose && self.work.floats.get(id).is_some_and(|f| f.hit(h.at) == p) {
                    match p {
                        Part::Close => self.close_float(id),
                        Part::Pin => self.float_pins(id),
                        Part::Edit => self.open_float(id),
                        Part::Remove => self.remove_float(id),
                        Part::Save => self.float_saves(id),
                        _ => {}
                    }
                }
                self.float_follows(id);
            }
            How::Size(..) => self.float_lands(id, (0.0, 0.0), h.at),
            How::Carry if !h.moved => {
                // Somebody who has turned the wheel meanwhile has not clicked.
                if on_purpose && self.work.floats.get(id).is_some_and(|f| f.wide == h.before.1) {
                    self.open_float(id);
                }
                // The wheel may have turned meanwhile.
                self.float_follows(id);
            }
            How::Carry => {
                let ms = h.when.elapsed().as_secs_f32() * 1000.0;
                let throw = if on_purpose && !self.motion.reduced { h.speed.throw(ms) } else { (0.0, 0.0) };
                self.float_lands(id, throw, h.at);
            }
        }
    }
    /// The screens it may lie on, without the edge that belongs to the bar. Not one that something else has all of, unless there is no other.
    fn float_room(&self) -> Vec<(Monitor, Rect)> {
        let all: Vec<_> = self.displays().into_iter().map(|m| (m.clone(), self.float_room_on(&m))).collect();
        let free: Vec<_> = all.iter().filter(|(m, _)| !self.has_screen_full(m.id)).cloned().collect();
        if free.is_empty() {
            all
        } else {
            free
        }
    }
    fn float_room_on(&self, m: &Monitor) -> Rect {
        let mut a = screen::area(m);
        if let Some(s) = self.screen(m.id) {
            let strip = strip_of(s, &self.st);
            (a.y, a.h) = (if strip.y == 0 { a.y + strip.h } else { a.y }, a.h - strip.h);
        }
        a.rect()
    }
    /// It would lie under a widget of the bar: how far it has to go for that not to be.
    fn float_off_the_bar(&self, r: Rect, m: &Monitor) -> f32 {
        let Some(s) = self.screen(m.id) else { return 0.0 };
        let on = |i: &Island| {
            s.island(*i).filter(|_| s.shows(*i)).is_some_and(|b| {
                let b = rect(m.x as f32 + b.x * s.scale, m.y as f32 + b.y * s.scale, b.w * s.scale, b.h * s.scale);
                b.x < r.right() && r.x < b.right() && b.y < r.bottom() && r.y < b.bottom()
            })
        };
        if !Island::ALL.iter().any(on) {
            return 0.0;
        }
        let strip = strip_of(s, &self.st);
        if strip.y == 0 {
            (m.y + strip.h) as f32 - r.y
        } else {
            (m.y + strip.y) as f32 - r.bottom()
        }
    }
    /// It goes on as far as it was thrown, and stays there. Never where nobody could take it again.
    fn float_lands(&mut self, id: u64, by: (f32, f32), at: (i32, i32)) {
        let (motion, room) = (self.motion, self.float_room());
        let Some(f) = self.work.floats.get(id) else { return };
        let aim = |f: &Float| {
            let r = f.there().offset(by.0.round(), by.1.round());
            let boxes: Vec<Rect> = room.iter().map(|r| r.1).collect();
            let (dx, dy) = afloat::inside((r.cx(), r.cy()), &boxes, 8.0 * f.k);
            r.offset(dx.round(), dy.round())
        };
        let r = aim(f);
        let on = room.iter().find(|(_, b)| b.inset(-1.0, -1.0).contains(r.cx(), r.cy())).map(|r| r.0.clone());
        if let Some(m) = on.filter(|m| m.id != f.m.id) {
            // Thrown to another screen, or it is mostly there: then it is as large as things are there.
            let fl = &mut self.work.floats;
            let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
            if fl.hand.is_none() && f.hand.to != [at.0 as f32, at.1 as f32] {
                f.hold((at.0 as f32, at.1 as f32), &fl.views);
            }
            self.float_crosses(id, m);
        }
        let f = self.work.floats.get(id).unwrap();
        let (r, m) = (aim(f), f.m.clone());
        let r = r.offset(0.0, self.float_off_the_bar(r, &m).round());
        let fl = &mut self.work.floats;
        let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
        let was = f.there();
        let (dx, dy) = (r.x - was.x, r.y - was.y);
        if (dx, dy) != (0.0, 0.0) {
            let time = if by == (0.0, 0.0) { motion.seek() } else { motion.frame(GLIDES) };
            f.fly((f.hand.to[0] + dx, f.hand.to[1] + dy), time, &fl.views);
        }
        f.each(&fl.views, |n, _| n.lowered(motion.shine()));
        self.float_follows(id);
    }

    // What follows from where it is.

    /// Whatever moved it, changed its size or let go of it ends here: on which screens it is seen, where it takes clicks, what it lies on and
    /// in how many pixels all follow from where it is going to be. Once it is there the rest is put in order.
    fn float_follows(&mut self, id: u64) {
        let Some(m) = self.work.floats.get(id).map(|f| f.m.clone()) else { return };
        let room = self.float_room_on(&m);
        self.work.floats.get(id).unwrap().room = room;
        if !self.float_reaches(id) {
            slip();
        }
        self.floats_aside();
        self.float_offers(id);
        self.float_clicks(id);
        self.floats_in_order();
        self.float_sharpen(id);
        let now = Instant::now();
        let settles = now + self.motion.shine();
        let f = self.work.floats.get(id).unwrap();
        f.settles = settles;
        let end = f.end();
        self.at(Tick::Float, end + Duration::from_millis(30));
    }
    /// It is to be seen on every screen it touches, and the same hangs on it there. Says whether that is so. Nothing is done if it was so before,
    /// as this is asked with every move of the hand.
    fn float_reaches(&mut self, id: u64) -> bool {
        let gfx = self.gfx.clone();
        let fl = &mut self.work.floats;
        let to = |f: &Float, m: &Monitor| f.id() == id && !f.away && touches(f.there(), f.k, m);
        let Some(had) = fl.all.iter().find(|f| fl.screens.iter().any(|m| to(f, m) && !f.on(m.id))).map(|f| f.nodes.len()) else { return true };
        let (all, seen) = (fl.screens.clone(), fl.views.len());
        let done = fl.open(&gfx, &all, to).is_ok();
        let new: Vec<_> = fl.views[seen..].iter().map(|v| (v.win, v.m.id)).collect();
        let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
        if f.nodes.len() > had {
            let shows = f.shows as u32 as f32;
            f.nodes[had..].iter().for_each(|(_, n)| _ = n.tools.SetOpacity(shows));
            self.float_offers(id);
            self.float_dots(id);
        }
        if !new.is_empty() {
            new.iter().for_each(|(w, m)| win::below(*w, &self.over_floats(*m)));
            self.floats_aside();
        }
        done
    }
    /// Where it takes clicks: where it is, as far as it is seen there. Nobody else says so.
    fn float_clicks(&self, id: u64) {
        let fl = &self.work.floats;
        let Some(f) = fl.all.iter().find(|f| f.id() == id) else { return };
        let seen = |id: &isize| fl.views.iter().find(|v| v.m.id == *id && !v.off).map(|v| (v.m.x, v.m.y, v.m.x + v.m.w, v.m.y + v.m.h));
        let on: Vec<_> = f.nodes.iter().filter(|_| !f.away && !f.leaves && !f.blank && !self.float_is_drawn_on(id)).filter_map(|n| seen(&n.0)).collect();
        f.take_clicks(&on, fl.passes(id));
    }
    /// What takes their clicks lies under the bar, each on its screen, and one on the other as they are seen.
    fn floats_in_order(&self) {
        let mut all: Vec<_> = self.work.floats.all.iter().map(|f| (f.top, f.input, f.m.id)).collect();
        all.sort();
        all.iter().for_each(|(_, w, m)| win::below(*w, &self.over_floats(*m)));
    }
    /// The keyboard belongs to another program, so nobody tells us about its keys. Only while something is in the hand.
    pub fn float_key(&mut self) {
        let waits = self.work.floats.giving.as_ref().is_some_and(|s| s.released.is_some());
        if self.work.floats.hand.is_none() && !waits {
            return;
        }
        let over = |g: &Giving| self.game || self.locked || Instant::now() >= g.until || self.covered.iter().any(|c| !g.full.contains(c));
        if self.work.floats.hand.as_ref().is_some_and(|h| h.free && matches!(&h.how, How::Give(g) if over(g))) {
            return self.float_never_mind();
        }
        if !self.run.hands_off && util::pressed(VK_ESCAPE) {
            if let Some(s) = self.work.floats.giving.take_if(|s| s.released.is_some()) {
                return self.float_settles(s.g, None);
            }
            return self.float_never_mind();
        }
        self.later(Tick::FloatKey, 60);
    }
    /// Escape, with one in the hand: it goes back to where it was.
    fn float_never_mind(&mut self) {
        self.cancel(Tick::FloatKey);
        let Some(h) = self.work.floats.hand.take() else { return };
        if !h.free {
            win::capture(None);
            self.grab = Grab::None;
        }
        let (r, wide, m, (pinned, parked)) = h.before;
        match h.how {
            How::Give(g) => self.float_settles(g, None),
            How::Press(_) => self.float_follows(h.id),
            _ if h.moved || self.work.floats.get(h.id).is_some_and(|f| f.wide != wide) => {
                if let Some(f) = self.work.floats.get(h.id) {
                    (f.wide, f.pinned, f.parked) = (wide, pinned, parked);
                }
                self.float_crosses(h.id, m);
                self.float_goes(h.id, r, self.motion.homing().1);
            }
            _ => self.float_follows(h.id),
        }
    }
    /// It flies there, and gets as large as that.
    fn float_goes(&mut self, id: u64, r: Rect, time: Duration) {
        let shine = self.motion.shine();
        let fl = &mut self.work.floats;
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return };
        let now = f.now();
        f.hold((now.x.round(), now.y.round()), &fl.views);
        f.fly((r.x, r.y), time, &fl.views);
        f.grow(rect(0.0, 0.0, r.w, r.h), time, &fl.views);
        f.each(&fl.views, |n, _| n.lowered(shine));
        self.float_follows(id);
    }

    // What its buttons do.

    /// It goes out. What is left is all it takes to have it again.
    fn float_leaves(&mut self, id: u64, time: Duration) -> Option<Bundle> {
        let fl = &mut self.work.floats;
        let n = fl.all.iter().position(|f| f.id() == id)?;
        let mut f = fl.all.remove(n);
        f.each(&fl.views, |n, _| float::fade(&n.outer, 0.0, time));
        win::visible(f.input, false);
        // Only its look is left here, so another one with the same number is not taken for this one.
        let bare = Taken { id: 0, under: Under::Plain(Arc::new(Pixels { w: 1, h: 1, bgra: vec![0; 4] })), edits: History::default(), aside: None, ..f.all.of.clone() };
        let b = std::mem::replace(&mut f.all, Bundle { of: bare, waits: false, filing: None });
        f.whole = None;
        fl.gone.push((Instant::now() + time, f));
        self.after(Tick::Float, time.as_millis() as u64 + 30);
        win::cursor(win::Cursor::Arrow);
        Some(b)
    }
    /// The cross, or a click with the wheel: nobody wants it. It is no file then, and still in the clipboard and its list. What is drawn on it
    /// and nowhere else is never lost by that: it waits in the list.
    fn close_float(&mut self, id: u64) {
        let Some(f) = self.work.floats.get(id).filter(|f| !f.away && !f.leaves && f.removing.is_none()) else { return };
        if f.all.waits && f.all.of.aside.is_some() && self.listed(id).is_none() {
            return self.tell(Said::Trouble(tr("Not closed yet"), tr("What you drew on it is not kept anywhere. Open it and keep it first.")));
        }
        if let Some(b) = self.float_leaves(id, self.motion.glimpse()) {
            self.part_with(b);
        }
        self.float_clock();
    }
    /// It stays, or it goes by itself as if it were new.
    fn float_pins(&mut self, id: u64) {
        let Some(f) = self.work.floats.get(id) else { return };
        f.pinned = !f.pinned;
        let says = if f.pinned { tr("It stays on the screen") } else { tr("It leaves by itself") };
        crate::uia::announce(self, says);
        self.float_offers(id);
        self.float_clicks(id);
    }
    /// It becomes a file, unless it is one.
    fn float_saves(&mut self, id: u64) {
        let Some(f) = self.work.floats.get(id).filter(|f| !f.saved && !f.away && !f.leaves && f.saving.is_none() && f.removing.is_none()) else { return };
        let of = f.all.of.clone();
        let turn = self.keep_picture(id, saves(of), None);
        let f = self.work.floats.get(id).unwrap();
        (f.saving, f.stuck) = (Some(turn), false);
        self.float_clock();
    }
    pub(super) fn floats_save(&mut self) {
        if self.st.cfg.tools.save {
            let all: Vec<u64> = self.work.floats.all.iter().map(|f| f.id()).collect();
            all.into_iter().for_each(|id| self.float_saves(id));
        }
    }
    /// It goes into the clipboard as it is now, and only once it is there none of its files stays.
    fn remove_float(&mut self, id: u64) {
        let Some(f) = self.work.floats.get(id).filter(|f| !f.away && !f.leaves && f.removing.is_none()) else { return };
        let of = f.all.of.clone();
        let snip = of.snip.clone();
        let order = Order { picture: Box::new(move || whole(&of)), pack: keeping::Pack::No, copy: true, text: false, file: keeping::Fate::Goes, covers: false, snip, as_is: false };
        let turn = self.keep_picture(id, order, None);
        self.work.floats.get(id).unwrap().removing = Some(turn);
        self.float_offers(id);
    }
    /// What has come of one of the turns of a picture is known.
    pub(super) fn float_job_done(&mut self, id: u64, turn: u32, saved: bool, trouble: Option<keeping::Trouble>) {
        let (time, now) = (self.motion.glimpse(), Instant::now());
        let Some(f) = self.work.floats.get(id) else { return };
        let was = f.saved;
        if f.removing == Some(turn) {
            f.removing = None;
            if matches!(trouble, None | Some(keeping::Trouble::Changed)) {
                (f.leaves, f.until) = (true, Some(now + REMOVED));
            } else {
                f.stuck = true;
            }
        } else {
            let asked = f.saving == Some(turn);
            if asked {
                f.saving = None;
            }
            f.saved = saved;
            f.stuck = asked && !saved || trouble == Some(keeping::Trouble::Held);
        }
        if f.saved != was {
            f.until = f.until.filter(|_| f.leaves);
            f.says_saved(time);
            if f.saved {
                crate::uia::announce(self, tr("Saved"));
            }
        }
        self.float_offers(id);
        self.float_clicks(id);
    }
    /// It says so itself, for a moment.
    pub(super) fn float_copied(&mut self, id: u64, turn: u32, done: bool) {
        if !done {
            // So nothing of it was removed either.
            if let Some(f) = self.work.floats.get(id) {
                f.removing.take_if(|t| *t == turn);
            }
            self.float_offers(id);
            return self.tell(Said::Trouble(tr("Not copied"), tr("Another program is keeping the clipboard to itself.")));
        }
        crate::uia::announce(self, tr("Screenshot copied"));
        let (gfx, calm) = (self.gfx.clone(), self.motion.reduced);
        let fl = &mut self.work.floats;
        let Some(k) = fl.get(id).map(|f| f.k) else { return };
        let Ok(t) = fl.tools(&gfx, k) else { return };
        let f = fl.get(id).unwrap();
        f.hush();
        for (_, n) in &f.nodes {
            let told: windows::core::Result<SpriteVisual> = (|| {
                let s = t.copied.visual.Size()?;
                let v = n.hangs(n.inner(), &t.copied, (0.5, 0.5), (-(s.X / 2.0).round(), -(s.Y / 2.0).round()))?;
                float::flash(&v, TOLD_HERE, calm)?;
                Ok(v)
            })();
            f.told.extend(told);
        }
        f.told_until = Instant::now() + TOLD_HERE;
        self.after(Tick::Float, TOLD_HERE.as_millis() as u64 + 30);
    }

    // Giving it to a program.

    /// From its handle and in no other way. It stays where it is, and a small one goes with the pointer.
    fn float_gives(&mut self, id: u64, at: (i32, i32)) {
        let Ok(g) = self.giving_made(id) else {
            // As if nobody had pressed it.
            slip();
            self.grab = Grab::None;
            win::capture(None);
            return self.float_follows(id);
        };
        // All of it is there, so from here on nothing can fail.
        self.float_taken(id, How::Give(g), at);
        let fl = &mut self.work.floats;
        fl.views.iter().for_each(|v| win::raise(v.win));
        if let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) {
            f.over = None;
        }
        self.float_offers(id);
        // Nothing of ours is in the way of what is under it.
        self.float_clicks(id);
        self.float_seeks(at);
    }
    /// What goes with the pointer, on every screen. If any of it cannot be made nothing of it is there.
    fn giving_made(&mut self, id: u64) -> windows::core::Result<Box<Giving>> {
        let (all, gfx, link) = (self.displays(), self.gfx.clone(), self.link.clone());
        let fl = &mut self.work.floats;
        fl.open(&gfx, &all, |f, _| f.id() == id)?;
        let f = fl.all.iter().find(|f| f.id() == id).ok_or(windows::core::Error::empty())?;
        let k = f.k;
        let w = ((if f.size.0 > f.size.1 { GHOST.0 } else { GHOST.1 }) * k).round();
        let size = (w, (w * f.size.1 as f32 / f.size.0 as f32).round().min(3.0 * w));
        let said = |t: &str, ground: Color, ink: Color| {
            step(WORDS)?;
            let l = gfx.layer()?;
            let wide = gfx.shared.measure(t, 11.5, 600, None).0.ceil() + 18.0;
            l.paint(wide, 22.0, k, |p| {
                let r = p.area();
                p.fill(r, 8.0, ground);
                word(p, t, r, ink);
            })?;
            windows::core::Result::Ok(l)
        };
        let words = [said(tr("Go to a text field"), DARK, Color::WHITE)?, said(tr("Paste here"), GOLD, INK)?];
        step(RING)?;
        let ring = Ring::new(&gfx, k, Color { r: 0.94, g: 0.66, b: 0.0, a: 1.0 })?;
        let mut ghosts = vec![];
        for v in &fl.views {
            step(GHOSTS)?;
            let (g, line) = (Ghost::new(&gfx, &f.face, size, [&words[0], &words[1]], (6.0 * k).round())?, ring.sprite(&gfx)?);
            g.say(0, Duration::ZERO)?;
            ghosts.push((v.m.id, g, line));
        }
        fl.drags += 1;
        let drag = fl.drags;
        let mut g = Box::new(Giving { id, drag, seeker: None, stroll: None, until: Instant::now(), full: vec![], ghosts, ring, _words: words, size, field: None, sure: None });
        let hung = g.ghosts.iter().zip(&fl.views).try_for_each(|((_, ghost, line), v)| {
            let kids = v.root.Children()?;
            kids.InsertAtTop(line)?;
            step(HANGS)?;
            kids.InsertAtTop(&ghost.outer)
        });
        if let Err(e) = hung {
            fl.strip(&g);
            return Err(e);
        }
        if !self.run.hands_off {
            g.seeker = Some(giving::Seeker::new(move |at, f| link.send(Msg::Then(Box::new(move |a: &mut App| a.float_found(drag, at, f))))));
        }
        Ok(g)
    }
    fn float_seeks(&mut self, at: (i32, i32)) {
        let fl = &mut self.work.floats;
        let Some(Hand { how: How::Give(g), id, .. }) = &mut fl.hand else { return };
        // Even if it has been there before: that was then.
        g.sure = None;
        let k = fl.all.iter().find(|f| f.id() == *id).map_or(1.0, |f| f.k);
        for (id, ghost, _) in &g.ghosts {
            if let Some(v) = fl.views.iter().find(|v| v.m.id == *id) {
                let _ = ghost.at((at.0 - v.m.x) as f32 + (8.0 * k).round(), (at.1 - v.m.y) as f32 + (8.0 * k).round());
            }
        }
        if let Some(s) = &g.seeker {
            s.look(at);
        }
        #[cfg(test)]
        let drag = g.drag;
        if g.field.is_some_and(|f| !f.at.contains(at.0, at.1)) {
            // Whatever is there now, it is not that one any more.
            self.float_shows(None);
        }
        #[cfg(test)]
        if self.run.hands_off && !LATE.get() {
            self.float_found(drag, at, FIELD.get());
        }
    }
    /// It was clicked and let go at once: from now on it goes with the pointer by itself, and the next click says where it goes. That click
    /// is the other program's as well, and nobody but Windows is asked for it: no hook, and only for as long as this lasts.
    fn float_strolls_on(&mut self, mut g: Box<Giving>, h: (u64, (i32, i32), Before)) {
        let (link, drag) = (self.link.clone(), g.drag);
        if !self.run.hands_off {
            // Of many places only the newest counts, so there is never more than one on its way.
            let waits = Arc::new(AtomicBool::new(false));
            g.stroll = Some(giving::Stroll::new(move |at, what| {
                if what == giving::Step::Goes && waits.swap(true, SeqCst) {
                    return false;
                }
                let waits = waits.clone();
                link.send(Msg::Then(Box::new(move |a: &mut App| {
                    waits.store(false, SeqCst);
                    a.float_strolls(drag, at, what);
                })));
                true
            }));
        }
        let ((id, at, before), now) = (h, Instant::now());
        (g.until, g.full) = (now + giving::STROLLS, self.covered.clone());
        self.work.floats.hand = Some(Hand { id, how: How::Give(g), from: at, at, when: now, speed: Speed::default(), moved: false, free: true, swayed: now, before });
        crate::uia::announce(self, tr("Go to a text field"));
        self.later(Tick::FloatKey, 60);
    }
    pub fn float_strolls(&mut self, drag: u64, at: (i32, i32), what: giving::Step) {
        let Some(h) = self.work.floats.hand.as_mut().filter(|h| h.free && matches!(&h.how, How::Give(g) if g.drag == drag)) else { return };
        if what == giving::Step::Ends || self.game {
            return self.float_never_mind();
        }
        h.at = at;
        self.float_seeks(at);
        if what == giving::Step::Clicks {
            self.float_let_go(true);
        }
    }
    /// The program under the pointer has answered what is at that place: a field, or none. It may have taken its time.
    fn float_found(&mut self, drag: u64, at: (i32, i32), found: Option<giving::Field>) {
        let found = found.filter(|f| f.at.contains(at.0, at.1)).map(|f| giving::Field { point: at, ..f });
        let fl = &mut self.work.floats;
        if let Some(Hand { how: How::Give(g), at: now, .. }) = &mut fl.hand {
            if g.drag == drag {
                let now = *now;
                if now == at {
                    g.sure = Some(at);
                }
                return self.float_shows(found.filter(|f| f.at.contains(now.0, now.1)));
            }
        }
        if let Some(s) = fl.giving.take_if(|s| s.g.drag == drag && s.released == Some(at)) {
            // The interface may have been held up, and then nobody is pointing there any more.
            let found = found.filter(|_| !self.game && Instant::now() < s.until);
            self.float_settles(s.g, found);
        }
    }
    /// The line lies around this one, and the small picture says so.
    fn float_shows(&mut self, found: Option<giving::Field>) {
        let time = self.motion.glimpse();
        let fl = &mut self.work.floats;
        let Some(Hand { how: How::Give(g), .. }) = &mut fl.hand else { return };
        let same = |a: Option<giving::Field>, b: Option<giving::Field>| a.map(|f| (f.window, f.at)) == b.map(|f| (f.window, f.at));
        let was = std::mem::replace(&mut g.field, found);
        if same(was, found) {
            return;
        }
        for (m, ghost, line) in &g.ghosts {
            let _ = ghost.say(found.is_some() as usize, time);
            if let (Some(f), Some(v)) = (found, fl.views.iter().find(|v| v.m.id == *m)) {
                let _ = g.ring.put(line, f.at.offset(-v.m.x, -v.m.y).rect());
            }
            let _ = float::fade(line, found.is_some() as u32 as f32, time);
        }
    }
    /// It was let go, and it is known what is there. Without a field nothing happens at all.
    fn float_settles(&mut self, mut g: Box<Giving>, to: Option<giving::Field>) {
        // Nobody is asked where the pointer is or what is under it any more.
        (g.stroll, g.seeker) = (None, None);
        let time = if self.motion.reduced { Duration::ZERO } else { self.motion.shine() };
        let (link, host, id, drag) = (self.link.clone(), self.link_host(), g.id, g.drag);
        let fl = &mut self.work.floats;
        let Some(f) = fl.all.iter().find(|f| f.id() == id) else { return fl.strip(&g) };
        let r = f.there();
        let from = ((r.cx() - g.size.0 / 2.0).round(), r.bottom());
        for (m, ghost, line) in &g.ghosts {
            let Some(v) = fl.views.iter().find(|v| v.m.id == *m) else { continue };
            let _ = float::fade(line, 0.0, time);
            let _ = if to.is_some() { float::fade(&ghost.outer, 0.0, time) } else { ghost.back((from.0 - v.m.x as f32, from.1 - v.m.y as f32), time) };
        }
        let of = f.all.of.clone();
        fl.sends(Sent { until: Instant::now() + time, released: None, g });
        self.after(Tick::Float, time.as_millis() as u64 + 5);
        let Some(to) = to else { return self.float_follows(id) };
        // The field may lie under it, and is looked for once more.
        self.work.floats.pasting.push((drag, id));
        self.float_follows(id);
        let done = Pasted(link.clone(), drag);
        #[cfg(test)]
        if self.run.hands_off {
            GIVEN.with_borrow_mut(|g| g.push(to));
            return;
        }
        util::urgent_thread("give", move || {
            let given = whole(&of).is_some_and(|p| image::png(&p).is_ok_and(|png| giving::give(host, to, &p, &png, || of.look.load(SeqCst))));
            drop(done);
            if !given {
                link.send(Msg::Then(Box::new(|a: &mut App| a.tell(Said::Trouble(tr("Not pasted"), tr("The field did not take it. Click in it and press Ctrl+V."))))));
            }
        });
    }
    fn float_pasted(&mut self, drag: u64) {
        let was = std::mem::take(&mut self.work.floats.pasting);
        let (done, rest) = was.into_iter().partition(|p| p.0 == drag);
        self.work.floats.pasting = rest;
        let done: Vec<(u64, u64)> = done;
        done.iter().for_each(|p| self.float_clicks(p.1));
    }

    // Drawing on it.

    /// A click on it, or on its button: it gets large, and what is under it dark.
    pub fn open_float(&mut self, id: u64) {
        if self.busy() || self.st.guise.is_some_and(|g| g.1 != Guise::Say) || self.game || self.screens.is_empty() {
            return;
        }
        let Some(f) = self.work.floats.get(id).filter(|f| !f.away && !f.leaves && f.removing.is_none()) else { return };
        let (r, m, k) = (f.there(), f.m.clone(), f.k);
        let bare = Taken { id, under: f.all.of.under.clone(), edits: History::default(), aside: None, ..f.all.of.clone() };
        let mut of = std::mem::replace(&mut f.all.of, bare);
        let (waits, filing) = (f.all.waits, f.all.filing.take());
        of.home = if self.screen(m.id).is_some() { m.id } else { self.screens[0].m.id };
        // In its own size right there, if there is room for it, and not against an edge: somebody draws up to its last pixel.
        let (w, h) = match &of.under {
            Under::Plain(p) => (p.w as i32, p.h as i32),
            Under::Packed(_) => size_of(&Taken { edits: History::default(), ..of.clone() }),
        };
        let bar = self.screen(m.id).map_or(Area::default(), |s| strip_of(s, &self.st));
        let (top, low) = if bar.y == 0 { (bar.h, m.h) } else { (0, bar.y) };
        let air = (28.0 * k) as i32;
        let fits = |at: f32, long: i32, from: i32, to: i32| {
            let air = air.min((to - from - long) / 2).max(0);
            (at as i32).clamp(from + air, (to - long - air).max(from + air))
        };
        of.at = Area::new(m.x + fits(r.cx() - w as f32 / 2.0 - m.x as f32, w, 0, m.w), m.y + fits(r.cy() - h as f32 / 2.0 - m.y as f32, h, top, low), w, h);
        of.screen = m.id;
        self.close(false);
        (self.work.last, self.work.waits, self.work.filing) = (Some(of), waits, filing);
        self.float_pointed(id, None);
        self.work.on_float = Some(On { id, mid: (r.cx(), r.cy()) });
        self.float_offers(id);
        self.again();
        if !self.work.opening {
            self.float_has_it_again();
        }
    }
    /// It flies to where it is drawn on, with all of its pixels. Says how long that takes.
    pub(super) fn float_opens(&mut self, picture: &Pixels, to: Rect, m: &Monitor) -> Duration {
        let shine = self.motion.shine();
        let (time, gfx, all) = (self.motion.homing().1, self.gfx.clone(), self.displays());
        let Some(id) = self.work.on_float.as_ref().map(|o| o.id) else { return Duration::ZERO };
        let fl = &mut self.work.floats;
        let _ = fl.open(&gfx, &all, |f, _| f.id() == id);
        fl.views.iter().for_each(|v| win::raise(v.win));
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return Duration::ZERO };
        if f.face.show((picture.w, picture.h), &picture.bgra).is_ok() && std::mem::take(&mut f.blank) {
            f.each(&fl.views, |n, _| float::fade(&n.outer, 1.0, shine));
        }
        f.shown = (0, 0);
        let now = f.now();
        f.hold((now.x.round(), now.y.round()), &fl.views);
        f.fly((to.x + m.x as f32, to.y + m.y as f32), time, &fl.views);
        f.grow(rect(0.0, 0.0, to.w, to.h), time, &fl.views);
        fl.comes_on_top(id);
        self.float_offers(id);
        self.float_clicks(id);
        time
    }
    /// It lies there, and what it is drawn on lies under it. Says whether that is so.
    pub(super) fn float_is_open(&mut self) -> bool {
        let Some(id) = self.work.on_float.as_ref().map(|o| o.id) else { return false };
        let fl = &mut self.work.floats;
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return false };
        f.away = true;
        f.each(&fl.views, |n, _| float::fade(&n.outer, 0.0, Duration::ZERO));
        self.after(Tick::Float, 60);
        true
    }
    /// Nobody draws on it any more, and what belongs to it is its own again.
    fn float_takes_back(&mut self) -> Option<(u64, (f32, f32))> {
        let on = self.work.on_float.take()?;
        let (of, waits, filing) = (self.work.last.take(), std::mem::take(&mut self.work.waits), self.work.filing.take());
        let b = self.work.floats.bundle(on.id)?;
        if let Some(of) = of {
            b.of = of;
        }
        (b.waits, b.filing) = (waits, filing);
        self.dirty |= topic::VIEW;
        Some((on.id, on.mid))
    }
    /// Somebody was called away from drawing, or it could not be opened. It is where it was, with what was drawn waiting on it.
    pub(super) fn float_has_it_again(&mut self) {
        let Some((id, mid)) = self.float_takes_back() else { return };
        self.float_comes_back(id, mid, None);
    }
    /// The end of the drawing. `picture`: as it looks now, `from`: where it lies on the screen.
    pub(super) fn float_returns(&mut self, of: Taken, picture: &Arc<Pixels>, from: Rect) {
        let m = self.displays().into_iter().find(|m| m.id == of.screen);
        (self.work.last, self.work.waits) = (Some(of), false);
        let Some((id, mid)) = self.float_takes_back() else { return };
        self.float_comes_back(id, mid, m.map(|m| (picture.clone(), from.offset(m.x as f32, m.y as f32))));
    }
    fn float_comes_back(&mut self, id: u64, mid: (f32, f32), by: Option<(Arc<Pixels>, Rect)>) {
        let (gfx, all, motion) = (self.gfx.clone(), self.displays(), self.motion);
        let fl = &mut self.work.floats;
        let Some(f) = fl.all.iter_mut().find(|f| f.id() == id) else { return };
        f.away = false;
        // It is as wide as before, or a part of that if some of it was cut off.
        let was = f.natural.0;
        f.size = size_of(&f.all.of);
        f.natural = (f.size.0 as f32 / f.all.of.k, f.size.1 as f32 / f.all.of.k);
        let screen = (f.m.w as f32 / f.k, f.m.h as f32 / f.k);
        f.wide = if f.parked && f.natural.0 != was { afloat::popup(f.natural, screen).0 } else { afloat::within(f.wide * f.natural.0 / was.max(1.0), f.natural, screen) };
        let (w, h) = f.box_of(f.wide, f.k);
        let r = rect((mid.0 - w / 2.0).round(), (mid.1 - h / 2.0).round(), w, h);
        (f.shown, f.whole, f.asked) = ((0, 0), None, false);
        let flies = by.is_some();
        if let Some((p, from)) = by {
            f.hand = Way::still([from.x.round(), from.y.round()]);
            f.lies = Way::still([0.0, 0.0, from.w.round(), from.h.round()]);
            f.blank = f.show(&p).is_err();
            f.whole = Some(p);
        } else {
            f.hand = Way::still([r.x, r.y]);
            f.lies = Way::still([0.0, 0.0, r.w, r.h]);
        }
        let _ = fl.open(&gfx, &all, |f, _| f.id() == id);
        let f = fl.all.iter_mut().find(|f| f.id() == id).unwrap();
        f.set(&fl.views);
        fl.views.iter().for_each(|v| win::raise(v.win));
        let time = if flies { Duration::ZERO } else { motion.shine() };
        let seen = !f.blank as u32 as f32;
        f.each(&fl.views, |n, _| float::fade(&n.outer, seen, time));
        self.float_dots(id);
        let (time, f) = (if flies { motion.homing().1 } else { Duration::ZERO }, self.work.floats.get(id).unwrap());
        if f.parked {
            // Smaller or larger than before it still stands in its corner.
            let m = f.m.id;
            self.floats_park(m, time);
            self.float_follows(id);
        } else {
            self.float_goes(id, r, time);
        }
    }

    // In order again.

    /// Everything that moved has arrived: what is not seen is let go, and from then on nothing happens any more.
    pub fn floats_rest(&mut self) {
        let now = Instant::now();
        if let Some(s) = self.work.floats.giving.take_if(|s| s.released.is_some() && s.until <= now) {
            // No answer is no field.
            self.float_settles(s.g, None);
        }
        let (hand, all) = (self.work.floats.hand.is_some(), self.displays());
        let fl = &mut self.work.floats;
        for (_, v) in fl.faded.extract_if(.., |v| v.0 <= now) {
            unhang(&v);
        }
        for (_, f) in fl.gone.extract_if(.., |g| g.0 <= now) {
            f.each(&fl.views, |n, _| n.outer.Parent()?.Children()?.Remove(&n.outer));
        }
        if let Some(s) = fl.giving.take_if(|s| s.until <= now) {
            fl.strip(&s.g);
        }
        let opens = self.work.on_float.as_ref().map(|o| o.id);
        let next = fl
            .gone
            .iter()
            .map(|g| g.0)
            .chain(fl.giving.as_ref().map(|s| s.until))
            .chain(fl.faded.iter().map(|v| v.0))
            .chain(fl.all.iter().flat_map(|f| [f.end(), f.told_until].into_iter().filter(|t| *t > now && Some(f.id()) != opens)))
            .min();
        let mut lost = false;
        for f in fl.all.iter_mut().filter(|f| f.end() <= now) {
            if fl.hand.as_ref().is_some_and(|h| h.id == f.id()) || fl.giving.is_some() || opens == Some(f.id()) && !f.away {
                continue;
            }
            // While somebody draws on it nothing of it is on any screen.
            let there = |m: &Monitor| !f.away && touches(f.there(), f.k, m);
            let gone: Vec<bool> = f.nodes.iter().map(|(id, _)| !all.iter().any(|m| m.id == *id && there(m))).collect();
            for (n, gone) in f.nodes.iter().zip(&gone) {
                let _ = n.1.straight().and_then(|_| n.1.bare());
                if *gone {
                    let _ = n.1.outer.Parent().and_then(|p| p.Children()).and_then(|k| k.Remove(&n.1.outer));
                }
            }
            if f.dot.is_some() && gone.contains(&true) {
                let mut keep = gone.iter();
                if let Some((_, d)) = &mut f.dot {
                    d.retain(|_| !*keep.next().unwrap_or(&false));
                }
            }
            if f.told_until <= now {
                f.hush();
            }
            if let Some((_, _, v)) = f.hint.take_if(|h| h.0 <= now) {
                v.iter().for_each(unhang);
            }
            if gone.len() == f.hung.len() {
                let mut keep = gone.iter();
                f.hung.retain(|_| !*keep.next().unwrap());
            }
            let mut keep = gone.iter();
            f.nodes.retain(|_| !*keep.next().unwrap());
            if !f.shows && !f.hung.is_empty() {
                f.hung.clear();
                f.nodes.iter().for_each(|(_, n)| _ = n.tools.Children().and_then(|k| k.RemoveAll()));
            }
            if !f.asked && !f.face.stale() && (f.away || f.shown == (f.lies.to[2] as u32, f.lies.to[3] as u32)) {
                lost |= f.whole.take().is_some();
            }
        }
        let blurred: Vec<u64> = fl.all.iter().filter(|f| !f.away && Some(f.id()) != opens && f.end() <= now).map(|f| f.id()).collect();
        if !hand && next.is_none() {
            fl.lifts.clear();
            if !fl.all.iter().any(|f| f.shows) {
                fl.tools.clear();
            }
            fl.views.retain(|v| fl.all.iter().any(|f| f.on(v.m.id)));
            for v in &mut fl.views {
                win::visible(v.win, !v.off);
            }
            let views: Vec<_> = self.work.floats.views.iter().map(|v| (v.win, v.m.id)).collect();
            if opens.is_none() || self.work.drawn.is_some() {
                views.iter().for_each(|(w, m)| win::below(*w, &self.over_floats(*m)));
                self.work.floats.views.iter_mut().for_each(|v| v.up = false);
            }
        }
        for id in blurred {
            if self.work.floats.held(id) {
                continue;
            }
            self.float_sharpen(id);
            // One of the windows could not be made. It is tried again, and meanwhile nothing is there that nobody sees.
            if !self.float_reaches(id) || self.work.floats.get(id).is_some_and(|f| f.blank) {
                self.after(Tick::Float, 1000);
            }
            self.float_clicks(id);
        }
        // The line that is there once only fades by itself, and nothing else waits for it.
        let hint = self.work.floats.all.iter().filter_map(|f| f.hint.as_ref().map(|h| h.0)).min();
        if let Some(t) = next.into_iter().chain(hint).min() {
            self.at(Tick::Float, t + Duration::from_millis(30));
        }
        if lost && next.is_none() {
            self.after(Tick::Trim, 1200);
        }
    }
    pub(crate) fn has_screen_full(&self, id: isize) -> bool {
        if self.screen(id).is_none() {
            // Nobody looks after a screen without a bar.
            return !self.run.hands_off && wins::fullscreen(wins::foreground()) == Some(id);
        }
        if self.game {
            crate::app::taken(&self.covered, id)
        } else {
            self.covered.contains(&id)
        }
    }
    /// Where a game or a film has all of a screen nothing floats, and it takes no clicks there. It is back afterwards. Only what somebody has
    /// in the hand right now is seen over a film.
    pub fn floats_aside(&mut self) {
        if self.work.floats.views.is_empty() {
            return;
        }
        let (game, time) = (self.game, self.motion.shine());
        let hand = self.work.floats.hand.is_some() && !game;
        let mut changed = false;
        let full: Vec<(isize, bool)> = self.work.floats.views.iter().map(|v| (v.m.id, self.has_screen_full(v.m.id))).collect();
        let is = |id: isize| full.contains(&(id, true));
        let fl = &mut self.work.floats;
        let mut later = false;
        for v in &mut fl.views {
            let off = is(v.m.id) && !hand;
            if std::mem::replace(&mut v.off, off) == off {
                continue;
            }
            changed = true;
            // Out of the way of a game at once: with something over it, it would go through the compositor.
            if game || !off {
                win::visible(v.win, !off);
            } else {
                later = true;
            }
            let _ = float::fade(&v.root, !off as u32 as f32, if game { Duration::ZERO } else { time });
        }
        if changed {
            let ids: Vec<u64> = fl.all.iter().map(|f| f.id()).collect();
            ids.into_iter().for_each(|id| self.float_clicks(id));
            self.floats_in_order();
        }
        if later {
            self.after(Tick::Float, time.as_millis() as u64 + 30);
        }
    }
    /// The screens may be other ones now. Whatever was on one that is gone, or lies beside all of them, comes to the nearest that is left,
    /// and what is on one that has changed is in the same place of it.
    pub fn floats_on_screens(&mut self) {
        let all = self.displays();
        if self.work.floats.all.is_empty() || all.is_empty() {
            return;
        }
        self.work.floats.screens = all.clone();
        let same = |fl: &Floats| fl.views.iter().all(|v| all.contains(&v.m)) && fl.all.iter().all(|f| all.contains(&f.m) && f.k == self.float_k(&f.m));
        if same(&self.work.floats) {
            // Windows may have pushed them aside, and the bar may be a new one.
            if self.work.floats.hand.is_none() {
                for v in &self.work.floats.views {
                    win::place(v.win, v.m.x, v.m.y, v.m.w, v.m.h);
                }
                self.floats_under();
            }
            return;
        }
        if matches!(self.grab, Grab::Float) {
            win::capture(None);
            self.grab = Grab::None;
        }
        self.float_let_go(false);
        let gfx = self.gfx.clone();
        let fl = &mut self.work.floats;
        (fl.gone, fl.giving, fl.lifts) = (vec![], None, vec![]);
        fl.all.iter_mut().for_each(|f| {
            (f.nodes, f.hung, f.told, f.hint, f.dot, f.over, f.shows) = (vec![], vec![], vec![], None, None, None, false);
        });
        fl.faded.clear();
        fl.views.clear();
        let ids: Vec<u64> = fl.all.iter().map(|f| f.id()).collect();
        for id in ids {
            let f = self.work.floats.get(id).unwrap();
            let (r, was) = (f.there(), f.m.clone());
            let m = all.iter().find(|m| m.id == was.id).cloned().unwrap_or_else(|| {
                let boxes: Vec<Rect> = all.iter().map(|m| screen::area(m).rect()).collect();
                let (dx, dy) = afloat::inside((r.cx(), r.cy()), &boxes, 8.0);
                let n = boxes.iter().position(|b| b.inset(-1.0, -1.0).contains(r.cx() + dx, r.cy() + dy)).unwrap_or(0);
                all[n].clone()
            });
            let k = self.float_k(&m);
            let f = self.work.floats.get(id).unwrap();
            // The same part of its screen, so that it does not hang over an edge it was far from.
            let part = |at: f32, from: i32, long: i32, to: i32, l: i32| to as f32 + (at - from as f32) / long.max(1) as f32 * l as f32;
            let mid = if m.id == was.id { (part(r.cx(), was.x, was.w, m.x, m.w), part(r.cy(), was.y, was.h, m.y, m.h)) } else { (r.cx(), r.cy()) };
            (f.m, f.k) = (m.clone(), k);
            f.wide = afloat::within(f.wide, f.natural, (m.w as f32 / k, m.h as f32 / k));
            let (w, h) = f.box_of(f.wide, k);
            (f.hand, f.lies) = (Way::still([(mid.0 - w / 2.0).round(), (mid.1 - h / 2.0).round()]), Way::still([0.0, 0.0, w, h]));
            let cut = Self::float_cut(&f.all.of, f.wide, f.natural, &f.m, k);
            if let Ok(s) = self.work.floats.skin(&gfx, k, cut) {
                let f = self.work.floats.get(id).unwrap();
                let _ = f.face.wear(&s);
                f.skin = s;
            }
            // Its middle on the screen, and not under the bar.
            let room: Vec<Rect> = self.float_room().into_iter().map(|r| r.1).collect();
            let r = self.work.floats.get(id).unwrap().there();
            let (dx, dy) = afloat::inside((r.cx(), r.cy()), &room, 8.0 * k);
            let r = r.offset(dx.round(), dy.round());
            let up = self.float_off_the_bar(r, &m).round();
            let f = self.work.floats.get(id).unwrap();
            f.hand = Way::still([r.x, r.y + up]);
            if let Some(m) = all.iter().find(|m| screen::area(m).contains(r.cx() as i32, r.cy() as i32)) {
                f.m = m.clone();
            }
        }
        if self.work.floats.open(&gfx, &all, |f, m| !f.away && touches(f.there(), f.k, m)).is_err() {
            slip();
        }
        let ids: Vec<u64> = self.work.floats.all.iter().map(|f| f.id()).collect();
        for id in ids {
            self.float_dots(id);
            if self.work.floats.get(id).is_some_and(|f| !f.away) {
                self.float_follows(id);
            }
        }
        all.iter().for_each(|m| self.floats_park(m.id, Duration::ZERO));
        self.floats_under();
    }
    /// Under the bar, each on its screen, and in the order they lie on each other.
    fn floats_under(&self) {
        self.floats_in_order();
        for v in &self.work.floats.views {
            win::below(v.win, &self.over_floats(v.m.id));
        }
    }
    /// After each turn. What was painted may be on a graphics card that is not there any more, and what was in the hand in no hand.
    pub fn look_at_floats(&mut self) {
        if self.work.floats.all.is_empty() {
            return;
        }
        if self.work.floats.hand.as_ref().is_some_and(|h| !h.free) && !matches!(self.grab, Grab::Float) {
            self.float_let_go(false);
        }
        let of = self.gfx.generation();
        let old: Vec<u64> = self.work.floats.all.iter().filter(|f| f.of != of && !f.away && !f.asked).map(|f| f.id()).collect();
        old.into_iter().for_each(|id| self.float_sharpen(id));
    }
    /// The program ends, and they go with it.
    pub fn floats_depart(&mut self) -> Duration {
        let time = if self.work.floats.views.is_empty() { Duration::ZERO } else { self.motion.shine() };
        for v in &self.work.floats.views {
            let _ = float::fade(&v.root, 0.0, time);
        }
        time
    }
    /// The windows of those that float. Whoever takes a picture of a window means the one under them.
    pub(super) fn float_windows(&self) -> Vec<isize> {
        self.work.floats.views.iter().map(|v| v.win).chain(self.work.floats.all.iter().map(|f| f.input)).collect()
    }
}
/// Which part of it cannot be made, in a test that wants to know what happens then.
const OPENS: u8 = 1;
const WORDS: u8 = 2;
const RING: u8 = 3;
const GHOSTS: u8 = 4;
const HANGS: u8 = 5;
const PIXELS: u8 = 6;
fn step(_n: u8) -> windows::core::Result<()> {
    #[cfg(test)]
    if BREAKS.get() == _n {
        return Err(windows::core::Error::empty());
    }
    Ok(())
}
fn slip() {
    smooth_core::report::slip("a picture could not float", None);
}
/// What a picture is to be saved with, by itself or by its button.
fn saves(of: Taken) -> Order {
    // Windows can only have saved it as it was.
    let (as_is, snip) = (bare(&of) && !of.snip.as_ref().is_some_and(|s| s.covered()), of.snip.clone());
    Order { picture: Box::new(move || whole(&of)), pack: keeping::Pack::No, copy: false, text: false, file: keeping::Fate::Save, covers: false, snip, as_is }
}
/// The buttons, on each screen it is on. They come in this time.
fn hang(f: &Float, t: &Tools, time: Duration) -> windows::core::Result<Vec<Hung>> {
    let mut all = vec![];
    for (_, n) in &f.nodes {
        let on = |l: &Layer, at: (f32, f32), much: f32| {
            let v = n.hangs(&n.tools, l, at, (0.0, 0.0))?;
            if !time.is_zero() {
                v.SetOpacity(0.0)?;
            }
            float::fade(&v, much, time)?;
            windows::core::Result::Ok(v)
        };
        let (corner, low, saved) = (on(&t.corner, (1.0, 1.0), 1.0)?, (0.5, 1.0), f.saved as u32 as f32);
        let plate = on(&t.plate[f.pinned as usize], low, 1.0)?;
        let row = ROW[..f.buttons()].iter().zip(&t.row).map(|(p, l)| Ok((*p, on(&l[0], low, if *p == Part::Save { 1.0 - saved } else { 1.0 })?))).collect::<windows::core::Result<Vec<_>>>()?;
        let saved = on(&t.saved, low, saved)?;
        let pin = on(&t.pin[f.pinned as usize][0], (0.0, 0.0), 1.0)?;
        all.push(Hung { close: on(&t.close[0], (1.0, 0.0), 1.0)?, pin, corner, plate, row, saved });
    }
    Ok(all)
}

/// A picture somebody draws on, and where its middle was.
pub struct On {
    id: u64,
    mid: (f32, f32),
}
fn unhang(v: &SpriteVisual) {
    let _ = v.Parent().and_then(|p| p.Children()).and_then(|k| k.Remove(v));
}
/// It looks as it was taken.
fn bare(of: &Taken) -> bool {
    of.edits.now == History::default().now
}
/// What a test sees of one of them.
#[cfg(test)]
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: u64,
    pub screen: isize,
    pub k: f32,
    pub wide: f32,
    pub there: Rect,
    pub now: Rect,
    /// On which screens it is to be seen, in how many pixels, and whether all of them are still there.
    pub on: Vec<isize>,
    pub shown: (u32, u32),
    pub whole: bool,
    pub away: bool,
    pub blank: bool,
    pub waits: bool,
    /// Its buttons are there, it stays, it is a file, nobody has touched it, and it only says that it is copied.
    pub shows: bool,
    pub pinned: bool,
    pub saved: bool,
    pub counts: bool,
    pub leaves: bool,
    pub row: Rect,
    pub over: Option<Part>,
    pub input: isize,
}
#[cfg(test)]
impl App {
    pub fn floating(&self) -> Vec<Seen> {
        let one = |f: &Float| Seen {
            id: f.id(),
            screen: f.m.id,
            k: f.k,
            wide: f.wide,
            there: f.there(),
            now: f.now(),
            on: f.nodes.iter().map(|n| n.0).collect(),
            shown: f.shown,
            whole: f.whole.is_some(),
            away: f.away,
            blank: f.blank,
            waits: f.all.waits,
            shows: f.shows,
            pinned: f.pinned,
            saved: f.saved,
            counts: f.until.is_some(),
            leaves: f.leaves,
            row: f.part(Part::Row),
            over: f.over,
            input: f.input,
        };
        self.work.floats.all.iter().map(one).collect()
    }
    /// The windows they are seen in: of which screen, whether something full screen hides it, and what is in it.
    pub fn float_views(&self) -> Vec<(isize, isize, bool, ContainerVisual)> {
        self.work.floats.views.iter().map(|v| (v.m.id, v.win, v.off, v.root.clone())).collect()
    }
    /// Nothing is there but what is seen.
    pub fn floats_are_still(&self) -> bool {
        let f = &self.work.floats;
        f.hand.is_none()
            && f.gone.is_empty()
            && f.faded.is_empty()
            && f.giving.is_none()
            && f.pasting.is_empty()
            && f.lifts.is_empty()
            && f.tools.is_empty() != f.all.iter().any(|f| f.shows)
            && f.all.iter().all(|f| f.told.is_empty() && f.hung.is_empty() != f.shows && f.whole.is_none())
    }
    /// What a program says is at that place, as an answer to this time that something is given, from 1 on.
    pub fn float_answer(&mut self, drag: u64, at: (i32, i32), found: Option<giving::Field>) {
        self.float_found(drag, at, found);
    }
    /// Its pixels in this size, begun now and there whenever the test wants.
    pub fn float_slowly(&mut self, id: u64, to: (u32, u32)) -> impl FnOnce(&mut App) {
        let f = self.work.floats.get(id).unwrap();
        let (all, look) = (whole(&f.all.of), f.all.of.look.clone());
        move |a: &mut App| a.float_sharp(id, look, to, all, None)
    }
    pub fn float_pixels(&mut self, id: u64) -> Option<Arc<Pixels>> {
        self.work.floats.get(id).unwrap().whole.clone()
    }
    /// What is kept of it.
    pub fn float_kept(&mut self, id: u64) -> Arc<Pixels> {
        whole(&self.work.floats.get(id).unwrap().all.of).unwrap()
    }
    /// The middle of one of its parts.
    pub fn float_part(&mut self, id: u64, p: Part) -> (i32, i32) {
        let r = self.work.floats.get(id).unwrap().part(p);
        (r.cx() as i32, r.cy() as i32)
    }
    /// One of them says that it is copied.
    pub fn float_tells(&self) -> bool {
        self.work.floats.all.iter().any(|f| !f.told.is_empty() && f.told_until > Instant::now())
    }
    /// The line that is only there once.
    pub fn float_hint(&self) -> bool {
        self.work.floats.all.iter().any(|f| f.hint.is_some())
    }
    /// Nobody has touched them for long enough.
    pub fn float_time_is_up(&mut self) {
        let now = Instant::now();
        self.work.floats.all.iter_mut().filter_map(|f| f.until.as_mut()).for_each(|t| *t = now);
        self.floats_leave();
    }
    /// Somebody has walked about with one of them for long enough.
    pub fn float_strolled(&mut self) {
        let Some(Hand { how: How::Give(g), .. }) = &mut self.work.floats.hand else { panic!("nothing is given") };
        assert!(g.until > Instant::now() + Duration::from_secs(15));
        g.until = Instant::now();
    }
    pub fn float_gives_nothing(&self) -> bool {
        self.work.floats.hand.is_none() && !self.waiting(Tick::FloatKey)
    }
    /// When the next of them goes by itself.
    pub fn float_until(&self) -> Option<Instant> {
        self.work.floats.all.iter().filter_map(|f| f.until).min()
    }
}
#[cfg(test)]
thread_local! {
    /// The one field there is, and what was pasted.
    pub static FIELD: std::cell::Cell<Option<giving::Field>> = const { std::cell::Cell::new(None) };
    /// Nobody answers by itself what is under the pointer.
    pub static LATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub static BREAKS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    pub static GIVEN: std::cell::RefCell<Vec<giving::Field>> = const { std::cell::RefCell::new(vec![]) };
}
