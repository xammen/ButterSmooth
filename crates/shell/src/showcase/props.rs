// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the scenes need besides real panels: a bar, a pointer with a hand on it, the wheel of its mouse, and windows that nobody has open.
use super::*;
use crate::layout;
use crate::ui::g;
use smooth_compose::glass::{go, put};
use smooth_compose::painter::{Bitmap, Painter};
use smooth_compose::table::run;
use smooth_compose::{Gfx, Glass};
use smooth_core::color::{rgb, Color};
use std::rc::Rc;

/// A small screen of its own, on which panels and a bar lie as they do on a real one.
pub struct Desk {
    pub st: Box<State>,
    pub ctx: Ctx,
    /// Pixels of a unit on it.
    pub scale: f32,
    pub root: ContainerVisual,
    solid: GlassStyle,
    bare: GlassStyle,
    slab: GlassStyle,
}
impl Desk {
    pub fn new(cx: &Cx, st: Box<State>, (w, h): (f32, f32), k: f32) -> Result<Desk> {
        let scale = cx.scale * k;
        let style = |b, s| GlassStyle::new(cx.gfx, b, scale, s);
        let ctx = Ctx { docked: false, monitor: st.main, w, h, ..cx.ctx };
        Ok(Desk {
            ctx,
            scale,
            root: cx.gfx.compositor.CreateContainerVisual()?,
            solid: style(Backdrop::Solid, 0.6 * st.pal.shade)?,
            bare: style(Backdrop::Bare, 0.0)?,
            slab: style(Backdrop::Slab, 0.6 * st.pal.shade)?,
            st,
        })
    }
    pub fn cx<'a>(&'a self, cx: &'a Cx) -> Cx<'a> {
        inside(cx, &self.st, self.ctx, self.scale)
    }
    pub fn whole(&self) -> (f32, f32) {
        (self.ctx.w * self.scale, self.ctx.h * self.scale)
    }
    /// A panel on it. `at`: the point it grows from, if it does.
    pub fn panel(&self, cx: &Cx, what: &What, r: Rect, at: (f32, f32)) -> Result<Box<Surface>> {
        let s = Surface::new(&self.cx(cx), &self.solid, self.whole(), what, r, at)?;
        s.glass.show()?;
        self.root.Children()?.InsertAtTop(&s.glass.root)?;
        Ok(s)
    }
    pub fn size(&self, cx: &Cx, what: &What) -> (f32, f32) {
        views::size(&self.st, &cx.gfx.shared, self.ctx, what)
    }
}

/// The bar at the foot of it.
pub struct Strip {
    block: Glass,
    pub dock: Rect,
    pub bar: Vec<(Island, Box<Surface>)>,
    /// What it is instead for a while, seen only as far as its ground reaches; and those on their way out.
    pub guise: Option<Box<Surface>>,
    /// The tools of a picture, which lie below that.
    pub below: Option<Box<Surface>>,
    front: ContainerVisual,
    gone: Vec<(Box<Surface>, Instant)>,
}
impl Strip {
    pub fn new(cx: &Cx, d: &mut Desk) -> Result<Strip> {
        let block = Glass::new(cx.gfx, d.whole())?;
        block.style(&d.slab, &d.st.pal, Duration::ZERO)?;
        block.set_anchor(0.5, 1.0)?;
        d.root.Children()?.InsertAtTop(&block.root)?;
        let front = cx.gfx.compositor.CreateContainerVisual()?;
        front.SetSize(Vector2 { X: d.whole().0, Y: d.whole().1 })?;
        front.SetClip(&block.hem()?)?;
        let mut s = Strip { block, dock: Rect::default(), bar: vec![], guise: None, below: None, front, gone: vec![] };
        s.refresh(cx, d, topic::ALL, None)?;
        d.root.Children()?.InsertAtTop(&s.front)?;
        s.block.show()?;
        Ok(s)
    }
    /// As `Overlay::refresh` does it for a row of widgets of which none is open.
    pub fn refresh(&mut self, cx: &Cx, d: &mut Desk, dirty: u32, on: Option<Spring>) -> Result<()> {
        let mut row = layout::islands(&d.st, &cx.gfx.shared, &mut d.ctx, None);
        row.iter_mut().for_each(|p| p.1.x = (p.1.x * d.scale).round() / d.scale);
        let inner = d.cx(cx);
        let turned = d.st.turned(d.ctx.monitor).map(|g| {
            let what = What::Guise(g);
            let mut r = layout::guise(&d.st, d.ctx, &row, d.size(cx, &what));
            r.x = (r.x * d.scale).round() / d.scale;
            (what, r)
        });
        let ground = match &turned {
            Some((_, r)) => Some((layout::under(&d.st, d.ctx, *r), layout::DOCK_ROUND)),
            None => layout::dock(&d.st, d.ctx, &row),
        };
        if let Some((r, round)) = ground {
            self.dock = r;
            self.block.move_at(smooth_compose::glass::Shape { rect: px(r, d.scale), radius: round * d.scale }, on, inner.now)?;
        }
        for (i, r) in row {
            let what = What::Island(i);
            match self.bar.iter_mut().find(|b| b.0 == i) {
                Some((_, s)) => full(s, &inner, &what, r, dirty, on)?,
                None => {
                    let s = Surface::new(&inner, &d.bare, d.whole(), &what, r, (0.5, 1.0))?;
                    s.glass.show()?;
                    d.root.Children()?.InsertAtTop(&s.glass.root)?;
                    self.bar.push((i, s));
                }
            }
        }
        self.turn(&inner, d, turned, dirty, on)?;
        self.lay_below(cx, d, dirty, on)
    }
    fn lay_below(&mut self, cx: &Cx, d: &Desk, dirty: u32, on: Option<Spring>) -> Result<()> {
        let Some((g, pic)) = d.st.guise_on(d.ctx.monitor).filter(|g| g.is_below()).zip(d.st.shoot.lies) else { return Ok(()) };
        let what = What::Guise(g);
        let r = layout::below(&d.st, d.ctx, pic, d.size(cx, &what));
        let whole = |v: f32| (v * d.scale).round() / d.scale;
        let r = Rect { x: whole(r.x), y: whole(r.y), ..r };
        let inner = Cx { ctx: Ctx { night: true, ..d.ctx }, ..d.cx(cx) };
        if let Some(s) = &mut self.below {
            return full(s, &inner, &what, r, dirty, on);
        }
        let s = Surface::new(&inner, &d.slab, d.whole(), &what, r, (0.5, 0.0))?;
        s.glass.show()?;
        d.root.Children()?.InsertAtTop(&s.glass.root)?;
        self.below = Some(s);
        Ok(())
    }
    /// As `Overlay::set_guise` does it.
    fn turn(&mut self, inner: &Cx, d: &Desk, want: Option<(What, Rect)>, dirty: u32, on: Option<Spring>) -> Result<()> {
        if let (Some(s), Some((what, r))) = (&mut self.guise, &want) {
            if s.what == *what {
                return full(s, inner, what, *r, dirty, on);
            }
        }
        let ((first, after), out) = (inner.motion.turning_in(), inner.motion.turning_out());
        let time = |t: Duration| if on.is_none() { Duration::ZERO } else { t };
        if want.is_some() != self.guise.is_some() {
            let (to, time, late) = if want.is_none() { (1.0, time(first), time(after)) } else { (0.0, time(out), Duration::ZERO) };
            self.bar.iter().try_for_each(|b| fade(&b.1.glass.root, None, to, time, late))?;
        }
        if let Some(s) = self.guise.take() {
            fade(&s.glass.root, None, 0.0, time(out), Duration::ZERO)?;
            self.gone.push((s, inner.now + time(out) + LATE));
        }
        let Some((what, r)) = want else { return Ok(()) };
        let s = Surface::new(inner, &d.bare, d.whole(), &what, r, (0.5, 1.0))?;
        self.front.Children()?.InsertAtTop(&s.glass.root)?;
        s.glass.show()?;
        if on.is_some() {
            fade(&s.glass.root, Some(0.0), 1.0, first, after)?;
        }
        self.guise = Some(s);
        Ok(())
    }
    pub fn of(&mut self, i: Island) -> Option<&mut Surface> {
        self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut *b.1)
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let glass = self.block.tick(now).ok().flatten();
        self.gone.retain(|(s, t)| {
            if now >= *t {
                let _ = self.front.Children().and_then(|c| c.Remove(&s.glass.root));
            }
            now < *t
        });
        let guise = [&mut self.guise, &mut self.below].into_iter().flatten().filter_map(|s| s.tick(now)).min();
        self.bar.iter_mut().filter_map(|b| b.1.tick(now)).chain(glass).chain(guise).chain(self.gone.iter().map(|g| g.1)).min()
    }
}

/// Paint a surface to the end, as nobody waits for a finger here.
pub fn full(s: &mut Surface, cx: &Cx, what: &What, r: Rect, news: u32, on: Option<Spring>) -> Result<()> {
    s.update(cx, what, r, news, on)?;
    while s.is_behind() {
        s.fill_in(cx)?;
    }
    Ok(())
}

/// What is wider than its place fades out at both ends, whatever lies under it.
pub fn softened(gfx: &Rc<Gfx>, what: &ContainerVisual, (w, h): (f32, f32), soft: f32) -> Result<(SpriteVisual, Layer)> {
    let c = &gfx.compositor;
    let size = Vector2 { X: w, Y: h };
    let surface = c.CreateVisualSurface()?;
    surface.SetSourceVisual(what)?;
    surface.SetSourceSize(size)?;
    let picture = c.CreateSurfaceBrushWithSurface(&surface)?;
    picture.SetStretch(CompositionStretch::None)?;
    picture.SetHorizontalAlignmentRatio(0.0)?;
    picture.SetVerticalAlignmentRatio(0.0)?;
    let veil = gfx.layer()?;
    let (on, off, s) = (Color::WHITE, Color::WHITE.alpha(0.0), soft / w);
    veil.paint(w, h, 1.0, |p| p.fill_gradient(p.area(), 0.0, &[(0.0, off), (s, on), (1.0 - s, on), (1.0, off)], true))?;
    let brush = c.CreateMaskBrush()?;
    brush.SetSource(&picture)?;
    brush.SetMask(veil.brush())?;
    let v = c.CreateSpriteVisual()?;
    v.SetSize(size)?;
    v.SetBrush(&brush)?;
    Ok((v, veil))
}

/// The way of a hand from one point to another, across and down.
pub fn way(from: (f32, f32), to: (f32, f32)) -> (Vec<f32>, Vec<f32>) {
    let far = (to.0 - from.0).hypot(to.1 - from.1);
    let points = |a: f32, b: f32, bow: f32| -> Vec<f32> {
        (0..=24).map(|i| i as f32 / 24.0).map(|u| (u, u * u * (3.0 - 2.0 * u) * 0.35 + (1.0 - (1.0 - u).powi(3)) * 0.65)).map(|(u, e)| a + (b - a) * e + bow * 4.0 * u * (1.0 - u)).collect()
    };
    (points(from.0, to.0, 0.0), points(from.1, to.1, -far * 0.04))
}

/// Something small that is moved about, in pixels of the scene.
pub struct Thing {
    pub layer: Layer,
    pub at: (f32, f32),
}
impl Thing {
    pub fn new(cx: &Cx, host: &ContainerVisual, (w, h): (f32, f32), at: (f32, f32), draw: impl FnOnce(&mut Painter)) -> Result<Thing> {
        let layer = cx.gfx.layer()?;
        layer.paint(w, h, cx.scale, draw)?;
        layer.visual.SetOpacity(0.0)?;
        layer.visual.SetOffset(Vector3 { X: at.0.round(), Y: at.1.round(), Z: 0.0 })?;
        host.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Thing { layer, at })
    }
    pub fn seen(&self, on: bool, time: Duration) -> Result<()> {
        fade(&self.layer.visual, None, on as u8 as f32, time, Duration::ZERO)
    }
    /// As a hand moves: quickly away, slowly there, and never quite straight.
    pub fn go(&mut self, to: (f32, f32), time: Duration) -> Result<()> {
        let from = std::mem::replace(&mut self.at, to);
        let (x, y) = way(from, to);
        run(&self.layer.visual, h!("Offset.X"), &x, time, Duration::ZERO)?;
        run(&self.layer.visual, h!("Offset.Y"), &y, time, Duration::ZERO)
    }
}

/// The arrow of Windows. Its tip is where it is.
pub fn pointer(cx: &Cx, host: &ContainerVisual, at: (f32, f32)) -> Result<Thing> {
    const SHAPE: [(f32, f32); 8] = [(1.2, 1.2), (1.2, 18.6), (5.4, 14.7), (8.2, 21.4), (11.3, 20.1), (8.5, 13.6), (14.2, 13.6), (1.2, 1.2)];
    Thing::new(cx, host, (17.0, 24.0), at, |p| {
        p.area_of(&SHAPE, Color::WHITE); // typed: the pointer of Windows
        let round: Vec<_> = SHAPE.iter().chain(&SHAPE[1..2]).copied().collect();
        p.trace(&round, 1.1, true, rgb(0x111111));
    })
}
/// It is pressed: a hand gives way a little.
pub fn press(t: &Thing, down: bool, on: Option<Spring>) -> Result<()> {
    smooth_compose::glass::scale(&t.layer.visual, None, if down { 0.86 } else { 1.0 }, on, Duration::ZERO)
}

/// The mouse beside the pointer, whose wheel turns.
pub struct Mouse {
    pub body: Thing,
    wheel: Layer,
    y: f32,
}
impl Mouse {
    pub fn new(cx: &Cx, host: &ContainerVisual, at: (f32, f32)) -> Result<Mouse> {
        let ink = cx.st.pal.text;
        let body = Thing::new(cx, host, (30.0, 44.0), at, |p| p.stroke(rect(3.0, 3.0, 24.0, 38.0), 12.0, 1.6, ink.alpha(ink.a * 0.8)))?;
        let wheel = cx.gfx.layer()?;
        wheel.paint(4.0, 8.0, cx.scale, |p| p.line((2.0, 1.0), (2.0, 7.0), 1.8, ink))?;
        let y = (10.0 * cx.scale).round();
        wheel.visual.SetOffset(Vector3 { X: (13.0 * cx.scale).round(), Y: y, Z: 0.0 })?;
        body.layer.visual.Children()?.InsertAtTop(&wheel.visual)?;
        Ok(Mouse { body, wheel, y })
    }
    pub fn turns(&self, up: bool, k: f32, time: Duration) -> Result<()> {
        let far = if up { -4.0 } else { 4.0 } * k;
        let points: Vec<f32> = (0..=8).map(|i| self.y + far * (i as f32 / 8.0 * std::f32::consts::PI).sin()).collect();
        run(&self.wheel.visual, h!("Offset.Y"), &points, time, Duration::ZERO)
    }
}

/// From one place to another in a bow, and smaller there. Both are the middles, in pixels.
pub fn flies(v: &Visual, size: f32, from: (f32, f32), to: (f32, f32), small: f32, bow: f32, time: Duration) -> Result<()> {
    let at = |f: &dyn Fn(f32, f32) -> f32| -> Vec<f32> { (0..=24).map(|i| i as f32 / 24.0).map(|u| f(u, u * u * (3.0 - 2.0 * u))).collect() };
    let big = move |e: f32| 1.0 + (small - 1.0) * e;
    run(v, h!("Offset.X"), &at(&|_, e| from.0 + (to.0 - from.0) * e + (e * std::f32::consts::PI).sin() * bow - size / 2.0 * big(e)), time, Duration::ZERO)?;
    run(v, h!("Offset.Y"), &at(&|u, e| from.1 + (to.1 - from.1) * (u * u * 0.45 + e * 0.55) - size / 2.0 * big(e)), time, Duration::ZERO)?;
    [h!("Scale.X"), h!("Scale.Y")].iter().try_for_each(|n| run(v, n, &at(&|_, e| big(e)), time, Duration::ZERO))?;
    run(v, h!("Opacity"), &at(&|u, _| ((1.0 - u) * 6.0).min(1.0)), time, Duration::ZERO)
}

/// The windows of the scene with Alt+Tab. None of them is anybody's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Code,
    Team,
    Song,
    Trip,
    Shell,
    Paths,
}
impl Pane {
    pub const ALL: [Pane; 6] = [Pane::Code, Pane::Team, Pane::Song, Pane::Trip, Pane::Shell, Pane::Paths];
    pub fn size(self) -> (f32, f32) {
        match self {
            Pane::Code => (900.0, 490.0),
            Pane::Team => (700.0, 480.0),
            Pane::Song => (680.0, 400.0),
            Pane::Trip => (720.0, 400.0),
            Pane::Shell => (660.0, 400.0),
            Pane::Paths => (400.0, 510.0),
        }
    }
    pub fn title(self, fr: bool) -> &'static str {
        match (self, fr) {
            (Pane::Code, true) => "panneau.rs - lisière",
            (Pane::Code, _) => "panel.rs - harbour",
            (Pane::Team, true) => "Équipe produit",
            (Pane::Team, _) => "Product team",
            (Pane::Song, true) => "Nuit blanche",
            (Pane::Song, _) => "Sleepless",
            (Pane::Trip, true) => "Week-end à Annecy",
            (Pane::Trip, _) => "A weekend in Annecy",
            (Pane::Shell, true) => "~/projets/lisière",
            (Pane::Shell, _) => "~/projects/harbour",
            (Pane::Paths, true) => "Guide des sentiers.pdf",
            (Pane::Paths, _) => "Trail guide.pdf",
        }
    }
    /// The sign of its program: a colour and a sign, so that nobody takes it for one of theirs.
    pub fn sign(self, gfx: &Gfx) -> Option<Rc<Bitmap>> {
        let (glyph, col) = match self {
            Pane::Code => (g::CODE, 0x2f8fce),
            Pane::Team => (g::CHAT, 0xe09a2f),
            Pane::Song => (g::HEADPHONES, 0xb4472f),
            Pane::Trip => (g::LEAF, 0x3f9a62),
            Pane::Shell => (g::WINDOW, 0x3a3f4c),
            Pane::Paths => (g::PICTURE, 0xc94f86),
        };
        let px = gfx
            .offscreen(64, 64, 1.0, |p| {
                p.fill(rect(2.0, 2.0, 60.0, 60.0), 14.0, rgb(col));
                p.icon(glyph, rect(0.0, 0.0, 64.0, 64.0), 32.0, Color::WHITE); // typed: on the colour of the sign
            })
            .ok()?;
        Some(Bitmap::new(64, 64, px))
    }
    /// All of the window at its own size.
    pub fn draw(self, p: &mut Painter, fr: bool, sign: Option<&Bitmap>) {
        let a = p.area();
        let (white, dim) = (rgb(0xf0f0f2), rgb(0x9a9aa4));
        let say = |f: &'static str, e: &'static str| if fr { f } else { e };
        let put = |p: &Painter, s: &str, x: f32, y: f32, size: f32, weight: u16, c: Color| p.text(s, rect(x, y, a.w - x - 12.0, size * 1.5), Ui::style(size, weight, c, Align::Left));
        p.fill(a, 0.0, rgb(0x18181c));
        let mut body = a;
        let top = body.cut_top(30.0);
        p.fill(top, 0.0, rgb(0x212126));
        if let Some(b) = sign {
            p.image(b, rect(10.0, 7.0, 16.0, 16.0), 0.0, 1.0);
        }
        put(p, self.title(fr), 34.0, 6.0, 12.5, 400, white);
        for (i, gl) in [g::MINIMIZE, g::WINDOW, g::CLOSE].into_iter().enumerate() {
            p.icon(gl, rect(a.w - 118.0 + i as f32 * 38.0, 0.0, 34.0, 30.0), 9.0, dim);
        }
        let side = |p: &mut Painter, w: f32, all: &[&str], on: usize, step: f32| {
            p.fill(rect(0.0, 30.0, w, a.h - 30.0), 0.0, rgb(0x121215));
            for (i, s) in all.iter().enumerate() {
                put(p, s, 14.0, 42.0 + i as f32 * step, 13.5, 400, if i == on { white } else { dim });
            }
        };
        match self {
            Pane::Code => {
                side(p, 130.0, &["src", say("panneau.rs", "panel.rs"), say("barre.rs", "bar.rs"), "main.rs", "tests"], 1, 26.0);
                let (key, name, note) = (rgb(0xff8a6b), rgb(0x8ab8ff), rgb(0x7d7d86));
                let lines: [&[(&str, Color)]; 15] = [
                    &[(say("// La dernière fenêtre utilisée vient en premier.", "// The window used last comes first."), note)],
                    &[("pub fn ", key), (say("ordre", "order"), name), ("(&mut self, open: &[Window]) {", white)],
                    &[("    self.seen.retain(|w| open.contains(w));", white)],
                    &[("    let ", key), ("new = open.iter().filter(|w| !self.seen.contains(w));", white)],
                    &[("    self.seen.splice(0..0, new);", white)],
                    &[("}", white)],
                    &[],
                    &[("pub fn ", key), (say("pas", "step"), name), ("(n: usize, now: usize, by: isize) -> usize {", white)],
                    &[("    if ", key), ("n == 0 { return 0; }", white)],
                    &[("    (now as isize + by).rem_euclid(n as isize) as usize", white)],
                    &[("}", white)],
                    &[],
                    &[(say("// Une fenêtre fermée laisse sa place à la suivante.", "// A closed window leaves its place to the next one."), note)],
                    &[("pub fn ", key), (say("garde", "keep"), name), ("(all: &mut Vec<Window>) {", white)],
                    &[("    all.retain(|w| w.exists());", white)],
                ];
                for (i, l) in lines.iter().enumerate() {
                    let mut x = 152.0;
                    for (s, c) in *l {
                        // What a text ends with is not measured, and what it begins with is.
                        x += (s.len() - s.trim_start().len()) as f32 * 7.4;
                        put(p, s.trim(), x, 44.0 + i as f32 * 27.0, 14.0, 400, *c);
                        x += p.measure(s.trim(), 14.0, 400) + if s.ends_with(' ') { 5.0 } else { 0.0 };
                    }
                }
            }
            Pane::Team => {
                side(p, 140.0, &[say("général", "general"), say("Équipe produit", "Product team"), say("annonces", "news"), say("voyages", "travel")], 1, 30.0);
                let all = [
                    ("Camille", 0xe09a52, say("La maquette est en ligne, vous pouvez commenter.", "The draft is online, you can comment.")),
                    ("Idriss", 0x6fa8d8, say("Je regarde ça après le déjeuner.", "I will have a look after lunch.")),
                    ("Noémie", 0x9ec46a, say("D’accord avec Idriss. Sinon, très bien !", "I agree with Idriss. Other than that, great!")),
                    ("Camille", 0xe09a52, say("Je raccourcis le titre tout de suite.", "I will shorten the title right away.")),
                ];
                for (i, (who, col, what)) in all.into_iter().enumerate() {
                    let y = 48.0 + i as f32 * 62.0;
                    p.circle(177.0, y + 18.0, 16.0, rgb(col));
                    p.text(&who[..1], rect(161.0, y + 2.0, 32.0, 32.0), Ui::style(15.0, 600, rgb(0x111111), Align::Center));
                    put(p, who, 206.0, y - 2.0, 15.0, 600, white);
                    put(p, what, 206.0, y + 19.0, 15.0, 400, white);
                }
            }
            Pane::Song => {
                p.fill_gradient(body, 0.0, &[(0.0, rgb(0x5b1a27)), (0.8, rgb(0x1b1013)), (1.0, rgb(0x1b1013))], false);
                p.fill(rect(24.0, 50.0, 120.0, 120.0), 4.0, rgb(0xb4472f));
                p.circle(98.0, 96.0, 26.0, rgb(0xf0c987));
                put(p, self.title(fr), 168.0, 84.0, 32.0, 600, white);
                let songs = if fr { ["Nuit blanche", "Le quai", "Dernier tram", "Avril"] } else { ["Sleepless", "The quay", "Last tram", "April"] };
                for (i, s) in songs.iter().enumerate() {
                    put(p, &(i + 1).to_string(), 26.0, 192.0 + i as f32 * 32.0, 15.0, 400, dim);
                    put(p, s, 60.0, 192.0 + i as f32 * 32.0, 15.0, 400, white.alpha(0.8));
                }
            }
            Pane::Trip => {
                let sky = body.cut_top(170.0);
                p.clip(sky);
                p.fill(sky, 0.0, rgb(0x14309a));
                p.circle(a.w * 0.74, sky.y + 58.0, 88.0, rgb(0xd9392b));
                p.area_of(&[(0.0, 178.0), (a.w * 0.2, 160.0), (a.w * 0.42, 154.0), (a.w * 0.7, 164.0), (a.w, 184.0), (a.w, 202.0), (0.0, 202.0)], rgb(0x070b22));
                p.unclip();
                p.fill(body, 0.0, rgb(0xf3f3f0));
                put(p, say("Week-end à Annecy : que faire en deux jours", "A weekend in Annecy: what to do in two days"), 24.0, 222.0, 22.0, 600, rgb(0x1b1b1f));
                put(p, say("Le tour du lac, le vieux marché et une nuit au bord de l’eau.", "Around the lake, the old market and a night by the water."), 24.0, 262.0, 15.0, 400, rgb(0x5c5c62));
            }
            Pane::Shell => {
                p.fill(body, 0.0, rgb(0x0c0c10));
                let good = rgb(0x7fd18b);
                let ok = |s: &'static str| (s, " ... ok", white);
                let lines = [
                    (self.title(fr), "", dim),
                    ("$ cargo test", "", white),
                    ("running 48 tests", "", dim),
                    ok(say("test panneau::ordre", "test panel::order")),
                    ok(say("test panneau::pas", "test panel::step")),
                    ok(say("test barre::largeur", "test bar::width")),
                    ("", "", dim),
                    ("test result: ok. 48 passed; 0 failed", "", good),
                ];
                for (i, (s, more, c)) in lines.into_iter().enumerate() {
                    let y = 48.0 + i as f32 * 29.0;
                    put(p, s, 20.0, y, 15.5, 400, c);
                    put(p, more, 24.0 + p.measure(s, 15.5, 400), y, 15.5, 400, good);
                }
            }
            Pane::Paths => {
                p.fill(body, 0.0, rgb(0xfbfbf8));
                put(p, say("Sentiers du lac", "Paths around the lake"), 34.0, 52.0, 20.0, 600, rgb(0x1b1b1f));
                let lake = rect(34.0, 92.0, a.w - 68.0, 150.0);
                p.clip(lake);
                p.fill(lake, 0.0, rgb(0x0b1550));
                p.circle(lake.right() - 20.0, lake.y + 10.0, 96.0, rgb(0x2f55e6));
                p.area_of(&[(34.0, 210.0), (150.0, 196.0), (280.0, 200.0), (366.0, 208.0), (366.0, 242.0), (34.0, 242.0)], rgb(0x070b22));
                p.unclip();
                let long = say(
                    "Boucle de 9 km, 310 m de montée. Partez du port et longez la rive jusqu’à la chapelle. Comptez trois heures avec les pauses.",
                    "A loop of 9 km, 310 m up. Set out from the port and follow the shore to the chapel. Allow three hours with breaks.",
                );
                p.text(long, rect(34.0, 260.0, a.w - 68.0, 140.0), smooth_compose::TextStyle { size: 15.0, weight: 400, align: Align::Left, color: rgb(0x3b3b42), wrap: true });
            }
        }
    }
}

/// One picture of a window on the panel of Alt+Tab, as `compose::thumbs::wall` shows the live ones.
pub struct Pic {
    pub source: isize,
    pub at: Rect,
    pub root: ContainerVisual,
    picture: Layer,
    /// Black over all of it, as strong as it is dark.
    lid: Layer,
    /// The sign of its program lies over that and stays bright.
    badge: Layer,
}
impl Pic {
    pub fn new(cx: &Cx, host: &ContainerVisual, source: isize) -> Result<Pic> {
        let root = cx.gfx.compositor.CreateContainerVisual()?;
        let (picture, lid, badge) = (cx.gfx.layer()?, cx.gfx.layer()?, cx.gfx.layer()?);
        for l in [&picture, &lid, &badge] {
            root.Children()?.InsertAtTop(&l.visual)?;
        }
        host.Children()?.InsertAtTop(&root)?;
        Ok(Pic { source, at: Rect::default(), root, picture, lid, badge })
    }
    /// It is as large as it will be from now on, and glides there from where it is.
    pub fn place(&mut self, at: Rect, radius: f32, badge: Option<(&Bitmap, Rect)>, on: Option<Spring>, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let was = std::mem::replace(&mut self.at, at);
        if (was.w, was.h) != (at.w, at.h) {
            self.picture.paint(at.w, at.h, 1.0, |p| {
                let a = p.area();
                p.within(a, radius);
                draw(p);
                p.out();
            })?;
            self.lid.paint(at.w, at.h, 1.0, |p| p.fill(p.area(), radius, Color::BLACK))?;
            self.badge.visual.SetIsVisible(badge.is_some())?;
            if let Some((b, r)) = badge {
                self.badge.paint(r.w, r.h, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                self.badge.visual.SetOffset(Vector3 { X: r.x - at.x, Y: r.y - at.y, Z: 0.0 })?;
            }
        }
        let on = on.filter(|_| was.w > 0.0);
        for (name, from, to) in [(h!("Offset.X"), was.x, at.x), (h!("Offset.Y"), was.y, at.y), (h!("Scale.X"), was.w / at.w, 1.0), (h!("Scale.Y"), was.h / at.h, 1.0)] {
            match on {
                Some(_) => go(&self.root, name, Some(from), to, on, Duration::ZERO)?,
                None => put(&self.root, name, to)?,
            }
        }
        Ok(())
    }
    pub fn dims(&self, by: f32, time: Duration) -> Result<()> {
        fade(&self.lid.visual, None, by, time, Duration::ZERO)
    }
    /// As the wall lets go of one: a little smaller, and gone.
    pub fn leaves(&self, time: Duration) -> Result<()> {
        const LESS: f32 = 0.88;
        self.root.SetCenterPoint(Vector3 { X: self.at.w / 2.0, Y: self.at.h / 2.0, Z: 0.0 })?;
        smooth_compose::glass::zoom(&self.root, None, LESS, time)?;
        fade(&self.root, None, 0.0, time, Duration::ZERO)
    }
}
