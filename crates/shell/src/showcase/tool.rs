// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The scenes about the tools of the bar: a screenshot, drawing on it, keeping it on the screens, and dictation. The bar, the tools, what
//! lies over the screen, the buttons of the picture, the drawing and the words are those of the program. Only the screen is made up.
use super::props::*;
use super::*;
use crate::dictation::{Face, Speak, Voice};
use crate::guise::Guise;
use crate::overlay::guise::Voice as Speech;
use crate::shoot::{Loose, Part, Pen, Shooting, DARKER, DIM};
use crate::toolbox::Tool as Of;
use smooth_compose::curtain::{Curtain, Frame};
use smooth_compose::painter::Painter;
use smooth_compose::Gfx;
use smooth_core::capture::Squares;
use smooth_core::color::{rgb, Color};
use smooth_core::sketch::{self, History, Look};
use std::sync::Arc;

/// Where the pointer goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    Button,
    Tool(Of),
    /// The corners of what is taken.
    Corner,
    Edit,
    Pen(Pen),
    /// Where a line begins.
    Begin(Pen),
    Keep,
    Pin,
    Middle,
    Write,
    Away,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beat {
    /// It sets out, and is there after so many milliseconds.
    Go(To, u16),
    Down,
    Up,
    Open,
    Choose,
    Pull(u8),
    Taken,
    Sharp,
    Lit,
    Take(Pen),
    Draw(Pen, u8),
    Done,
    Stays,
    Grab,
    Carry,
    Drop,
    Leaves,
    Talk,
    Say(u8),
    Loud(u16),
    Lifts,
    Lands,
}
/// So many steps has the hand that pulls an area, and one that draws.
const PULL: u8 = 40;
const DRAW: u8 = 36;
/// As often as a screen shows a picture, about.
const STEP: u64 = 16;
/// How long the picture is carried.
const CARRY: u64 = 1150;
/// When the first word comes, and how often we hear how loud it is.
const SPEAKS: u64 = 1750;
const HEARS: u64 = 33;

/// What is said, when, and how many characters of it are sure.
type Said = [(u64, &'static str, usize)];
const FRENCH: [(u64, &str, usize); 12] = [
    (150, "on", 0),
    (380, "on arrive", 0),
    (700, "on arrive plutot", 3),
    (980, "on arrive plutôt vers", 10),
    (1320, "on arrive plutôt vers dix-sept", 17),
    (1600, "on arrive plutôt vers dix-sept heures", 22),
    (2250, "On arrive plutôt vers 17 h.", 99),
    (2700, "On arrive plutôt vers 17 h. tu peux", 28),
    (3000, "On arrive plutôt vers 17 h. tu peux prendre", 28),
    (3230, "On arrive plutôt vers 17 h. tu peux prendre du", 36),
    (3460, "On arrive plutôt vers 17 h. tu peux prendre du pin", 44),
    (4100, "On arrive plutôt vers 17 h. Tu peux prendre du pain ?", 99),
];
const ENGLISH: [(u64, &str, usize); 12] = [
    (150, "we", 0),
    (380, "we should", 0),
    (700, "we should be their", 3),
    (980, "we should be there around", 10),
    (1320, "we should be there around five", 19),
    (1600, "we should be there around five pm", 26),
    (2250, "We should be there around 5 pm.", 99),
    (2700, "We should be there around 5 pm. can you", 31),
    (3000, "We should be there around 5 pm. can you get", 31),
    (3230, "We should be there around 5 pm. can you get some", 40),
    (3460, "We should be there around 5 pm. can you get some bed", 44),
    (4100, "We should be there around 5 pm. Can you get some bread?", 99),
];
fn said() -> &'static Said {
    if french() {
        &FRENCH
    } else {
        &ENGLISH
    }
}
fn french() -> bool {
    i18n::language_code() == "fr"
}
fn say(f: &'static str, e: &'static str) -> &'static str {
    if french() {
        f
    } else {
        e
    }
}
/// How loud the voice is at that time of the sentence.
fn loud(ms: u64) -> f32 {
    const ALL: [(u64, f32); 5] = [(0, 0.85), (1900, 0.12), (2550, 0.9), (3700, 0.06), (4400, 0.0)];
    ALL.iter().rev().find(|l| l.0 <= ms).map_or(0.0, |l| l.1)
}

pub fn script(s: Sight) -> Vec<(u64, Beat)> {
    use Beat::*;
    let steps = |from: u64, n: u8, b: &dyn Fn(u8) -> Beat| (1..=n).map(|i| (from + i as u64 * STEP, b(i))).collect::<Vec<_>>();
    match s {
        Sight::Shot => {
            let mut v = vec![(450, Go(To::Button, 560)), (1060, Down), (1140, Open), (1160, Up), (1750, Go(To::Tool(Of::Shot), 460)), (2270, Down), (2350, Choose), (2370, Up)];
            v.extend([(2750, Go(To::Corner, 560)), (3400, Down)]);
            v.extend(steps(3420, PULL, &Pull));
            v.extend([(4240, Up), (4270, Taken), (4900, Sharp), (5350, Go(To::Edit, 620)), (5800, Lit)]);
            v
        }
        Sight::Sketch => {
            let mut v = vec![(500, Go(To::Pen(Pen::Ring), 560)), (1110, Down), (1180, Take(Pen::Ring)), (1210, Up), (1420, Go(To::Begin(Pen::Ring), 520)), (2000, Down)];
            v.extend(steps(2010, DRAW, &|i| Draw(Pen::Ring, i)));
            v.extend([(2620, Up), (2630, Done), (2900, Go(To::Pen(Pen::Blur), 520)), (3470, Down), (3540, Take(Pen::Blur)), (3570, Up), (3780, Go(To::Begin(Pen::Blur), 520)), (4360, Down)]);
            v.extend(steps(4370, DRAW, &|i| Draw(Pen::Blur, i)));
            v.extend([(4980, Up), (4990, Done), (5350, Go(To::Keep, 560))]);
            v
        }
        Sight::Pinned => vec![
            (550, Go(To::Pin, 560)),
            (1170, Down),
            (1250, Stays),
            (1270, Up),
            (1850, Go(To::Middle, 420)),
            (2350, Down),
            (2420, Grab),
            (2500, Carry),
            (2500 + CARRY + 60, Drop),
            (2500 + CARRY + 70, Up),
            (4350, Go(To::Away, 480)),
            (4560, Leaves),
        ],
        Sight::Dictation => {
            let mut v = vec![(350, Go(To::Tool(Of::Dictate), 520)), (930, Down), (1010, Talk), (1030, Up), (1500, Go(To::Away, 460))];
            v.extend((0..FRENCH.len()).map(|i| (SPEAKS + FRENCH[i].0, Say(i as u8))));
            v.extend([(6250, Go(To::Write, 480)), (6800, Down), (6860, Lifts), (6900, Up), (6860 + crate::dictation::LIFTS, Lands)]);
            v.extend((0..(6860 + crate::dictation::LIFTS - SPEAKS) / HEARS).map(|i| (SPEAKS + i * HEARS, Loud(i as u16))));
            v
        }
        _ => vec![],
    }
}

/// How high the little screen is, in its units, and how far apart two of them are.
const HIGH: f32 = 372.0;
const APART: f32 = 14.0;
pub fn frame(cx: &Cx, s: Sight, room: Rect) -> (f32, (f32, f32)) {
    // In whole pixels, for a picture of all of it lies on it.
    let whole = |v: f32| (v * cx.scale).floor();
    let w = if s == Sight::Pinned { (room.w - APART) / 2.0 } else { room.w };
    // Each of the two has room for all buttons of a picture.
    let k = if s == Sight::Pinned { (room.h / 420.0).min(w / 470.0) } else { room.h / HIGH };
    (k, (whole(w) / (cx.scale * k), whole(room.h) / (cx.scale * k)))
}
pub fn made(s: &mut State, sight: Sight) {
    s.events.clear();
    s.todos.clear();
    s.own.clear();
    s.guise = None;
    s.toolbox.open = None;
    s.shoot = Default::default();
    s.cfg.bar.order = if sight == Sight::Pinned { vec![Island::Apps, Island::Status] } else { vec![Island::Apps, Island::System, Island::Toolbox, Island::Status] };
    match sight {
        Sight::Sketch => {
            s.shoot.pen = Pen::Take;
            s.guise = Some((s.main, Guise::Edit));
        }
        Sight::Dictation => {
            s.toolbox.open = Some(s.main);
            s.voice = Voice { live: true, ..Default::default() };
        }
        _ => {}
    }
}

/// The card of a place to stay, which is what is taken, drawn on and carried: its size, and where its lines are.
const CARD: (f32, f32) = (396.0, 168.0);
const TEXT: f32 = 152.0;
const ARRIVES: Rect = Rect { x: 132.0, y: 73.0, w: 172.0, h: 37.0 };
/// The code of the door, which is what nobody else has to see.
fn code() -> Rect {
    rect(if french() { 271.0 } else { 228.0 }, 112.0, 58.0, 28.0)
}
fn write(p: &Painter, s: &str, (x, y): (f32, f32), size: f32, weight: u16, c: Color) {
    p.text(s, rect(x, y, p.area().w - x - 8.0, (size * 1.5).round()), Ui::style(size, weight, c, Align::Left));
}
fn card(p: &mut Painter) {
    let a = p.area();
    let (ink, dim) = (rgb(0x17171b), rgb(0x55555e));
    p.fill(a, 0.0, rgb(0xfdfdfb));
    let sky = rect(0.0, 0.0, 128.0, a.h);
    p.clip(sky);
    p.fill(sky, 0.0, rgb(0x14309a));
    p.circle(82.0, 66.0, 42.0, rgb(0xd9392b));
    p.area_of(&[(0.0, 112.0), (34.0, 88.0), (58.0, 106.0), (92.0, 80.0), (128.0, 104.0), (128.0, 168.0), (0.0, 168.0)], rgb(0x0b1550));
    p.area_of(&[(0.0, 138.0), (40.0, 130.0), (80.0, 134.0), (128.0, 128.0), (128.0, 168.0), (0.0, 168.0)], rgb(0x070b22));
    p.unclip();
    write(p, say("La maison du lac", "The lake house"), (TEXT, 17.0), 21.0, 600, ink);
    write(p, say("Du 14 au 16 mai, deux nuits", "14 to 16 May, two nights"), (TEXT, 49.0), 14.5, 400, dim);
    write(p, say("Arrivée avant 19 h", "Arrive before 7 pm"), (TEXT, 80.0), 15.5, 600, ink);
    write(p, say("Code de la porte :", "Door code:"), (TEXT, 115.0), 14.5, 400, ink);
    write(p, "4821 B", (code().x + 5.0, 115.0), 14.5, 400, ink);
}
fn card_px(gfx: &Gfx, z: f32) -> Result<(Vec<u8>, (u32, u32))> {
    let size = ((CARD.0 * z).round() as u32, (CARD.1 * z).round() as u32);
    Ok((gfx.offscreen(size.0, size.1, z, card)?, size))
}
/// The window it is in, and where the card is on it.
const PAGE: (f32, f32) = (560.0, 268.0);
const ON_PAGE: (f32, f32) = (30.0, 74.0);
fn window(p: &mut Painter, title: &str) {
    let a = p.area();
    p.fill(rect(0.0, 0.0, a.w, 30.0), 0.0, rgb(0xe4e4e0));
    write(p, title, (14.0, 6.0), 12.5, 400, rgb(0x3c3c44));
    for (i, gl) in [crate::ui::g::MINIMIZE, crate::ui::g::WINDOW, crate::ui::g::CLOSE].into_iter().enumerate() {
        p.icon(gl, rect(a.w - 114.0 + i as f32 * 38.0, 0.0, 34.0, 30.0), 9.0, rgb(0x55555e));
    }
}
fn page(p: &mut Painter) {
    let a = p.area();
    p.within(a, 8.0);
    p.fill(a, 0.0, rgb(0xeeeeea));
    window(p, say("Votre séjour", "Your stay"));
    write(p, say("C’est réservé !", "You are booked!"), (ON_PAGE.0, 40.0), 18.0, 600, rgb(0x17171b));
    p.small(rect(ON_PAGE.0, ON_PAGE.1, CARD.0, CARD.1), 1.0, card);
    p.out();
}
/// Where somebody writes to a friend, and the field there.
const FIELD: Rect = Rect { x: 24.0, y: 178.0, w: 512.0, h: 62.0 };
fn chat(p: &mut Painter) {
    let a = p.area();
    p.within(a, 8.0);
    p.fill(a, 0.0, rgb(0xf5f5f2));
    window(p, "Camille");
    p.circle(44.0, 70.0, 17.0, rgb(0xe09a52));
    p.text("C", rect(27.0, 53.0, 34.0, 34.0), Ui::style(16.0, 600, rgb(0x17171b), Align::Center));
    for (y, s) in [(54.0, say("Vous arrivez vers quelle heure ?", "What time will you be there?")), (102.0, say("Je prépare une soupe.", "I am making soup."))] {
        let w = p.measure(s, 16.0, 400).ceil() + 28.0;
        p.fill(rect(74.0, y, w, 38.0), 14.0, rgb(0xe2e2dc));
        p.text(s, rect(88.0, y, w - 28.0, 38.0), Ui::style(16.0, 400, rgb(0x17171b), Align::Left));
    }
    p.out();
}
fn field(p: &mut Painter, text: Option<&str>) {
    let a = p.area();
    p.fill(a, 10.0, Color::WHITE); // typed: paper
    p.stroke(a, 10.0, 1.5, rgb(0x3a6fd8));
    let x = 16.0;
    let shown = text.unwrap_or(say("Écrire à Camille", "Write to Camille"));
    p.text(shown, rect(x, 0.0, a.w - 2.0 * x, a.h), Ui::style(17.0, 400, if text.is_some() { rgb(0x17171b) } else { rgb(0x8b8b93) }, Align::Left));
    let at = if text.is_some() { x + p.measure(shown, 17.0, 400) + 2.0 } else { x - 2.0 };
    p.fill(rect(at.min(a.w - 10.0), a.h / 2.0 - 11.0, 1.5, 22.0), 0.0, rgb(0x17171b));
}
/// What lies behind the windows.
fn ground(p: &Painter, dark: bool) {
    let stops = if dark { [rgb(0x2c3560), rgb(0x121527)] } else { [rgb(0xb9c8ee), rgb(0xe7ecf8)] };
    p.fill_gradient(p.area(), 0.0, &[(0.0, stops[0]), (1.0, stops[1])], false);
}
/// The place of the window on the screen.
fn lies(d: &Desk) -> Rect {
    rect(((d.ctx.w - PAGE.0) * 0.36).clamp(18.0, 150.0).round(), 20.0, PAGE.0, PAGE.1)
}
fn place(v: &Visual, x: f32, y: f32) -> Result<()> {
    v.SetOffset(Vector3 { X: x.round(), Y: y.round(), Z: 0.0 })
}
/// The corners of a screen, and what is painted on it.
fn screen(cx: &Cx, d: &Desk, draw: impl FnOnce(&mut Painter)) -> Result<Layer> {
    let c = &cx.gfx.compositor;
    let (size, geo) = (d.whole(), c.CreateRoundedRectangleGeometry()?);
    let size = Vector2 { X: size.0, Y: size.1 };
    geo.SetSize(size)?;
    geo.SetCornerRadius(Vector2 { X: 12.0 * cx.scale, Y: 12.0 * cx.scale })?;
    d.root.SetSize(size)?;
    d.root.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
    let l = cx.gfx.layer()?;
    l.paint(d.ctx.w, d.ctx.h, d.scale, draw)?;
    d.root.Children()?.InsertAtTop(&l.visual)?;
    Ok(l)
}
/// Where the button for that is, in units of the desk.
fn of(s: &Surface, is: &dyn Fn(&Act) -> bool) -> Option<Rect> {
    let p = s.page.order().into_iter().find(|p| s.page.spot(*p).is_some_and(|s| is(&s.act)))?;
    Some(s.page.place(p)?.offset(s.rect.x, s.rect.y))
}

enum Cast {
    /// What is taken, in pixels.
    Shot {
        curtain: Box<Curtain>,
        loose: Box<Loose>,
        area: Rect,
        sharp: (Vec<u8>, (u32, u32)),
    },
    /// The picture and its marks, where it lies, and pixels for a unit of it.
    Sketch {
        desk: Box<sketch::Desk>,
        bare: Vec<u8>,
        covers: Vec<Arc<Squares>>,
        size: (u32, u32),
        layer: Box<Layer>,
        at: (f32, f32),
        z: f32,
    },
    Pinned {
        loose: Box<Loose>,
        other: Box<Desk>,
        beyond: Box<Strip>,
        _ground: Layer,
    },
    Dictation {
        speech: Option<Box<Speech>>,
        fields: Box<[Layer; 2]>,
    },
}
pub struct Tool {
    cast: Cast,
    strip: Strip,
    hand: Thing,
    _ground: Layer,
    _dim: Option<SpriteVisual>,
}
impl Tool {
    pub fn new(cx: &Cx, d: &mut Desk, host: &ContainerVisual, sight: Sight) -> Result<Tool> {
        let (gfx, k, whole, dark) = (cx.gfx, d.scale, d.whole(), d.st.pal.dark);
        let whole = (whole.0.round(), whole.1.round());
        let at = lies(d);
        let paints = |p: &mut Painter, inside: fn(&mut Painter)| {
            ground(p, dark);
            p.fill(at.inset(-1.0, -1.0), 9.0, Color::BLACK.alpha(0.22));
            p.small(at, 1.0, inside);
        };
        let outside = (whole.0 * 0.6, whole.1 + 40.0 * cx.scale);
        // Where the picture floats: over the bar, with room for its buttons.
        let corner = |loose: &Loose, w: f32, strip: &Strip| {
            let (w, h) = ((w * k / 2.0).round() * 2.0, (w * k * CARD.1 / CARD.0).round());
            let mid = whole.0 - loose.beside() - loose.row().max(w) / 2.0;
            rect((mid - w / 2.0).round(), (strip.dock.y * k - loose.below() - h).round(), w, h)
        };
        let mut dim = None;
        let (_ground, strip, cast) = match sight {
            Sight::Shot => {
                let all = screen(cx, d, |p| paints(p, page))?;
                let mut curtain = Curtain::new(gfx, whole, k)?;
                curtain.freeze(&gfx.offscreen(whole.0 as u32, whole.1 as u32, k, |p| paints(p, page))?)?;
                d.root.Children()?.InsertAtTop(&curtain.root)?;
                let strip = Strip::new(cx, d)?;
                let (px, size) = card_px(gfx, k)?;
                let area = rect(((at.x + ON_PAGE.0) * k).round(), ((at.y + ON_PAGE.1) * k).round(), size.0 as f32, size.1 as f32);
                let loose = Loose::new(gfx, k, (&px, size), area, &[(&d.root, (0.0, 0.0))])?;
                loose.seen(false)?;
                let to = corner(&loose, 244.0, &strip);
                let sharp = card_px(gfx, to.w / CARD.0)?;
                (all, strip, Cast::Shot { curtain: Box::new(curtain), loose: Box::new(loose), area, sharp })
            }
            Sight::Sketch => {
                let all = screen(cx, d, |p| paints(p, page))?;
                let night = gfx.compositor.CreateSpriteVisual()?;
                night.SetSize(Vector2 { X: whole.0, Y: whole.1 })?;
                night.SetBrush(&gfx.compositor.CreateColorBrushWithColor(smooth_compose::glass::ui_color(rgb(0x04050a)))?)?;
                night.SetOpacity(DARKER)?;
                d.root.Children()?.InsertAtTop(&night)?;
                dim = Some(night);
                let mut strip = Strip::new(cx, d)?;
                // The tools are below the picture, and both are in the middle.
                let tall = crate::layout::BELOW + d.size(cx, &What::Guise(Guise::Edit)).1;
                let room = (d.ctx.w - 60.0, strip.dock.y - 36.0 - tall);
                let z = (room.0 / CARD.0).min(room.1 / CARD.1) * k;
                let (bare, size) = card_px(gfx, z)?;
                let at = (((whole.0 - size.0 as f32) / 2.0).round(), (((strip.dock.y - tall) * k - size.1 as f32) / 2.0).round());
                let layer = gfx.layer()?;
                layer.copy(size, &bare, None)?;
                place(&layer.visual.cast()?, at.0, at.1)?;
                d.root.Children()?.InsertAtTop(&layer.visual)?;
                d.st.shoot.lies = Some(rect(at.0 / k, at.1 / k, size.0 as f32 / k, size.1 as f32 / k));
                strip.refresh(cx, d, topic::VIEW, None)?;
                let look = Look { pen: Pen::Ring, ink: 0, size: 1 };
                let desk = Box::new(sketch::Desk::new(&bare, (size.0 as i32, size.1 as i32), k, look, History::default()));
                (all, strip, Cast::Sketch { desk, bare, covers: vec![], size, layer: Box::new(layer), at, z })
            }
            Sight::Pinned => {
                let first = |d: &Desk| rect(((d.ctx.w - PAGE.0 * 0.62) * 0.3).max(12.0).round(), 18.0, PAGE.0 * 0.62, PAGE.1 * 0.62);
                let pane = |d: &Desk, inside: fn(&mut Painter)| {
                    let at = first(d);
                    screen(cx, d, |p| {
                        ground(p, dark);
                        p.fill(at.inset(-1.0, -1.0), 7.0, Color::BLACK.alpha(0.22));
                        p.small(at, 0.62, inside);
                    })
                };
                let all = pane(d, page)?;
                let strip = Strip::new(cx, d)?;
                let st = Box::new(super::skit::made(cx.st, sight, |_| None));
                let mut other = Box::new(Desk::new(cx, st, (d.ctx.w, d.ctx.h), k / cx.scale)?);
                let beside = pane(&other, chat)?;
                let beyond = Box::new(Strip::new(cx, &mut other)?);
                let far = whole.0 + (APART * cx.scale).round();
                place(&other.root.cast()?, far, 0.0)?;
                host.Children()?.InsertAtTop(&other.root)?;
                let (px, size) = card_px(gfx, 244.0 / CARD.0 * k)?;
                let on = [(&d.root, (0.0, 0.0)), (&other.root, (far, 0.0))];
                let mut loose = Loose::new(gfx, k, (&px, size), rect(0.0, 0.0, size.0 as f32, size.1 as f32), &on)?;
                let to = corner(&loose, 244.0, &strip);
                loose.goes(rect(to.x, to.y, size.0 as f32, size.1 as f32), Duration::ZERO)?;
                loose.offers(false, Duration::ZERO, Duration::ZERO)?;
                (all, strip, Cast::Pinned { loose: Box::new(loose), other, beyond, _ground: beside })
            }
            _ => {
                let all = screen(cx, d, |p| paints(p, chat))?;
                let text = said().last().map(|s| s.1);
                let make = |t: Option<&str>| -> Result<Layer> {
                    let l = gfx.layer()?;
                    l.paint(FIELD.w, FIELD.h, k, |p| field(p, t))?;
                    place(&l.visual.cast()?, (at.x + FIELD.x) * k, (at.y + FIELD.y) * k)?;
                    d.root.Children()?.InsertAtTop(&l.visual)?;
                    Ok(l)
                };
                let fields = [make(None)?, make(text)?];
                fields[1].visual.SetOpacity(0.0)?;
                (all, Strip::new(cx, d)?, Cast::Dictation { speech: None, fields: Box::new(fields) })
            }
        };
        if let Cast::Shot { loose, .. } = &cast {
            // Over the bar, as it comes from there.
            loose.on_top()?;
        }
        Ok(Tool { cast, strip, hand: pointer(cx, host, outside)?, _ground, _dim: dim })
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let beyond = if let Cast::Pinned { beyond, .. } = &mut self.cast { beyond.tick(now) } else { None };
        self.strip.tick(now).into_iter().chain(beyond).min()
    }
    pub fn paint(&mut self, cx: &Cx, d: &mut Desk, news: u32) -> Result<()> {
        if let Cast::Pinned { beyond, other, .. } = &mut self.cast {
            beyond.refresh(cx, other, news, cx.motion.room())?;
        }
        self.strip.refresh(cx, d, news, cx.motion.room())
    }
    /// The tip of the pointer for that, in pixels of the scene.
    fn target(&mut self, cx: &Cx, d: &Desk, to: To) -> Option<(f32, f32)> {
        let k = d.scale;
        let on = |r: Rect| ((r.x + r.w * 0.55) * k, (r.y + r.h * 0.6) * k);
        let px = |r: Rect| (r.x + r.w * 0.6, r.y + r.h * 0.62);
        let guise = |is: &dyn Fn(&Act) -> bool| self.strip.guise.as_ref().or(self.strip.below.as_ref()).and_then(|s| of(s, is)).map(on);
        match (to, &self.cast) {
            (To::Button | To::Tool(_), _) => {
                let s = self.strip.of(Island::Toolbox)?;
                of(s, &|a| if let To::Tool(t) = to { matches!(a, Act::Use(u) if *u == t) } else { matches!(a, Act::Toolbox) }).map(on)
            }
            (To::Pen(p), _) => guise(&|a| matches!(a, Act::Shoot(Shooting::Pen(q)) if *q == p)),
            (To::Keep, _) => guise(&|a| matches!(a, Act::Shoot(Shooting::Keep))),
            (To::Write, _) => guise(&|a| matches!(a, Act::Speak(Speak::Write))),
            (To::Corner, Cast::Shot { area, .. }) => Some((area.x, area.y)),
            (To::Edit, Cast::Shot { loose, .. }) => Some(px(loose.part(Part::Edit))),
            (To::Pin, Cast::Pinned { loose, .. }) => Some(px(loose.part(Part::Pin))),
            (To::Middle, Cast::Pinned { loose, .. }) => Some(px(loose.at)),
            (To::Begin(p), Cast::Sketch { at, z, .. }) => Some(drawn(p, 0, *at, *z)),
            (To::Away, Cast::Pinned { loose, .. }) => Some((loose.at.x - 26.0 * k, loose.at.bottom() + 34.0 * k)),
            (To::Away, _) => Some((self.hand.at.0 + 40.0 * cx.scale, self.hand.at.1 - 84.0 * cx.scale)),
            _ => None,
        }
    }
    pub fn beat(&mut self, cx: &Cx, d: &mut Desk, b: Beat, still: bool) -> Result<()> {
        let (on, room, k) = (cx.motion.follow(), cx.motion.room(), d.scale);
        let time = |ms: u64| if still { Duration::ZERO } else { Duration::from_millis(ms) };
        let main = d.ctx.monitor;
        match (&mut self.cast, b) {
            (_, Beat::Go(to, ms)) => {
                let Some(at) = self.target(cx, d, to) else { return Ok(()) };
                self.hand.seen(true, time(120))?;
                self.hand.go(at, time(ms as u64))
            }
            (_, Beat::Down) => press(&self.hand, true, on),
            (_, Beat::Up) => press(&self.hand, false, on),
            (_, Beat::Open) => {
                d.st.toolbox.open = Some(main);
                self.strip.refresh(cx, d, topic::VIEW, room)
            }
            (Cast::Shot { curtain, .. }, Beat::Choose) => {
                d.st.toolbox.open = None;
                d.st.guise = Some((main, Guise::Pick));
                curtain.dim(DIM, &cx.motion)?;
                self.strip.refresh(cx, d, topic::VIEW, room)
            }
            (Cast::Shot { curtain, area, .. }, Beat::Pull(i)) => {
                if still {
                    return Ok(());
                }
                let (w, h) = (area.w * eased(i, PULL), area.h * eased(i, PULL));
                curtain.show(Some((rect(area.x, area.y, w.round().max(1.0), h.round().max(1.0)), Frame::Area)), false, &cx.motion)?;
                self.hand.go((area.x + w, area.y + h), Duration::ZERO)
            }
            (Cast::Shot { curtain, loose, sharp, .. }, Beat::Taken) => {
                curtain.dim(0.0, &cx.motion)?;
                curtain.show(None, false, &cx.motion)?;
                d.st.guise = None;
                self.strip.refresh(cx, d, topic::VIEW, room)?;
                loose.seen(true)?;
                let (w, h) = (sharp.1 .0 as f32, sharp.1 .1 as f32);
                let mid = d.whole().0.round() - loose.beside() - loose.row().max(w) / 2.0;
                let to = rect((mid - w / 2.0).round(), (self.strip.dock.y * k - loose.below() - h).round(), w, h);
                let home = cx.motion.homing().0;
                loose.goes(to, home)?;
                loose.offers(false, cx.motion.glimpse(), home.mul_f32(0.5))
            }
            (Cast::Shot { loose, sharp, curtain, .. }, Beat::Sharp) => {
                curtain.thaw()?;
                loose.show(&sharp.0, sharp.1)
            }
            (Cast::Shot { loose, .. }, Beat::Lit) => loose.lights(Some(Part::Edit)),

            (Cast::Sketch { desk, .. }, Beat::Take(p)) => {
                d.st.shoot.pen = p;
                d.st.shoot.paints = p != Pen::Blur;
                desk.look.pen = p;
                self.strip.refresh(cx, d, topic::VIEW, room)
            }
            (Cast::Sketch { desk, bare, covers, size, layer, at, z }, Beat::Draw(p, i)) => {
                let to = drawn(p, i, *at, *z);
                let on = |to: (f32, f32)| (to.0 - at.0, to.1 - at.1);
                let t = i as f32 * STEP as f32;
                if i == 1 {
                    desk.press(on(drawn(p, 0, *at, *z)), 0.0, false);
                }
                let none = |_: &str, _: f32, _: f32, _: usize| Default::default();
                desk.go(on(to), t, false, &none);
                if !still {
                    self.hand.go(to, Duration::ZERO)?;
                    layer.copy(*size, &marked(desk, bare, covers, *size, false), None)?;
                }
                Ok(())
            }
            (Cast::Sketch { desk, bare, covers, size, layer, at, z }, Beat::Done) => {
                let p = desk.look.pen;
                let end = drawn(p, DRAW, *at, *z);
                let none = |_: &str, _: f32, _: f32, _: usize| Default::default();
                desk.release((end.0 - at.0, end.1 - at.1), DRAW as f32 * STEP as f32, false, &none);
                desk.deselect();
                layer.copy(*size, &marked(desk, bare, covers, *size, still), None)?;
                d.st.shoot.undo = true;
                self.strip.refresh(cx, d, topic::VIEW, room)
            }

            (Cast::Pinned { loose, .. }, Beat::Stays) => loose.offers(true, Duration::ZERO, Duration::ZERO),
            (Cast::Pinned { loose, .. }, Beat::Grab) => {
                loose.rests(cx.motion.glimpse())?;
                loose.lifted(true, cx.motion.shine())
            }
            (Cast::Pinned { loose, .. }, Beat::Carry) => {
                // To the other screen, with room for its buttons.
                let whole = d.whole();
                let to = (whole.0 * 2.0 + APART * cx.scale - loose.beside() - (loose.row() + loose.at.w) / 2.0, whole.1 * 0.42);
                let by = ((to.0 - loose.at.x).round(), (to.1 - loose.at.y).round());
                let (from, to) = (self.hand.at, (self.hand.at.0 + by.0, self.hand.at.1 + by.1));
                let (x, y) = way(from, to);
                loose.carried(by, (&x, &y), time(CARRY))?;
                if !still {
                    loose.sway(3.0, time(CARRY))?;
                }
                self.hand.go(to, time(CARRY))
            }
            (Cast::Pinned { loose, .. }, Beat::Drop) => {
                loose.lifted(false, cx.motion.shine())?;
                loose.offers(true, cx.motion.glimpse(), Duration::ZERO)
            }
            (Cast::Pinned { loose, .. }, Beat::Leaves) => loose.rests(cx.motion.glimpse()),

            (Cast::Dictation { speech, .. }, Beat::Talk) => {
                if still {
                    return Ok(());
                }
                d.st.toolbox.open = None;
                d.st.guise = Some((main, Guise::Dictate(Face::Talk)));
                self.strip.refresh(cx, d, topic::VIEW, room)?;
                let Some(s) = &self.strip.guise else { return Ok(()) };
                let v = Speech::new(cx.gfx, &d.st, cx.motion, s.rect, k, cx.now)?;
                for v in [&v.wave.visual.cast::<Visual>()?, &v.words.visual.cast::<Visual>()?] {
                    s.glass.content.Children()?.InsertAtTop(v)?;
                }
                *speech = Some(Box::new(v));
                Ok(())
            }
            (Cast::Dictation { speech: Some(v), .. }, Beat::Say(i)) => {
                let (_, text, sure) = said()[i as usize];
                v.words.say(text, sure, Instant::now())?;
                v.words.tick(Instant::now()).map(|_| ())
            }
            (Cast::Dictation { speech: Some(v), .. }, Beat::Loud(i)) => {
                let (l, now) = (loud(i as u64 * HEARS), Instant::now());
                v.wave.loud(l, now)?;
                v.words.loud(l, l > 0.0, now)?;
                v.words.tick(now).map(|_| ())
            }
            (Cast::Dictation { speech: Some(v), .. }, Beat::Lifts) => v.words.lift(Instant::now()),
            (Cast::Dictation { speech, fields }, Beat::Lands) => {
                *speech = None;
                (d.st.guise, d.st.toolbox.open) = (None, None);
                // All of it at once.
                fade(&fields[1].visual, None, 1.0, time(90), Duration::ZERO)?;
                self.strip.refresh(cx, d, topic::VIEW, room)
            }
            _ => Ok(()),
        }
    }
}
/// The picture with all that is on it. The desk only names what covers something, for the program lays that over the picture itself.
fn marked(desk: &mut sketch::Desk, bare: &[u8], covers: &mut Vec<Arc<Squares>>, size: (u32, u32), still: bool) -> Vec<u8> {
    let news = desk.paint(bare, STEP as f32, &[], still);
    if !news.covers.is_empty() {
        *covers = news.covers;
    }
    let mut px = desk.pixels().to_vec();
    for c in covers.iter() {
        c.parts.iter().for_each(|p| c.tile.lay(&mut px, size.0 as i32, *p));
    }
    px
}
fn eased(i: u8, of: u8) -> f32 {
    let u = i as f32 / of as f32;
    u * u * (3.0 - 2.0 * u)
}
/// Where the hand is on its way over the picture, in pixels of the scene.
fn drawn(p: Pen, i: u8, at: (f32, f32), z: f32) -> (f32, f32) {
    let r = if p == Pen::Blur { code() } else { ARRIVES };
    let e = eased(i, DRAW);
    (at.0 + (r.x + r.w * e) * z, at.1 + (r.y + r.h * e) * z)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The hand lets go of what it holds, and what is said is said before it is written.
    #[test]
    fn a_script_makes_sense() {
        for s in [Sight::Shot, Sight::Sketch, Sight::Pinned, Sight::Dictation] {
            let mut all = script(s);
            all.sort_by_key(|b| b.0);
            let mut down = false;
            for (t, b) in &all {
                match b {
                    Beat::Down | Beat::Up => {
                        assert!(down != (*b == Beat::Down), "{s:?} at {t}");
                        down = !down;
                    }
                    _ => {}
                }
            }
            assert!(!down, "{s:?}");
            let at = |b: Beat| all.iter().find(|x| x.1 == b).map(|x| x.0);
            if s == Sight::Dictation {
                assert!(at(Beat::Say(FRENCH.len() as u8 - 1)) < at(Beat::Lifts) && at(Beat::Lifts) < at(Beat::Lands));
            }
        }
        // Both languages at the same moments, and a word that is sure stays.
        for (a, b) in FRENCH.iter().zip(&ENGLISH) {
            assert_eq!(a.0, b.0);
        }
        assert_eq!(loud(9000), 0.0);
    }
}
