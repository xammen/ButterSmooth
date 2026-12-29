// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The small picture in the guide to our extension: a browser, a camera above it, a pointer that shows what to do. What
//! happens when is in `core/peek.rs`. Every piece is painted once, large enough for the nearest look; after that only the
//! compositor works, and only while the picture plays.
use crate::fold::Gone;
use crate::logo;
use crate::surface::{px, Cx};
use crate::ui::{g, Ui};
use smooth_compose::glass::{fade, go, scale};
use smooth_compose::parts::Slide;
use smooth_compose::{Layer, Painter};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::i18n::tr;
use smooth_core::peek::{self, Beat, Camera, Scene, Shown, BLOCK, PAGE, TABS, TOP};
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How round the picture is.
pub const ROUND: f32 = 18.0;
/// The nearest the camera gets.
const NEAR: f32 = 0.86;
/// The room around the ring for its glow.
const HALO: f32 = 9.0;
const POINTER: (f32, f32) = (17.0, 23.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Play {
    /// `edge`: how the page looks there. The number is that of the moment.
    Scene(Scene, bool, usize),
    /// The hook that is drawn when the extension has come.
    Check,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peek {
    pub r: Rect,
    pub play: Play,
}

/// The colours of a browser, which has its own.
struct Inks {
    tabs: Color,
    bar: Color,
    field: Color,
    page: Color,
    card: Color,
    line: Color,
    text: Color,
    dim: Color,
    blue: Color,
    on_blue: Color,
}
fn inks(dark: bool, edge: bool) -> Inks {
    let c = rgb;
    match (dark, edge) {
        (true, false) => Inks {
            tabs: c(0x1f2023),
            bar: c(0x35363a),
            field: c(0x282a2d),
            page: c(0x1b1b1f),
            card: c(0x26272b),
            line: c(0xffffff).alpha(0.13),
            text: c(0xe3e3e3),
            dim: c(0xc4c7c5),
            blue: c(0xa8c7fa),
            on_blue: c(0x062e6f),
        },
        (true, true) => Inks {
            tabs: c(0x202020),
            bar: c(0x3b3b3b),
            field: c(0x2b2b2b),
            page: c(0x333333),
            card: c(0x3d3d3d),
            line: c(0xffffff).alpha(0.16),
            text: c(0xe3e3e3),
            dim: c(0xc4c7c5),
            blue: c(0xa8c7fa),
            on_blue: c(0x062e6f),
        },
        (false, false) => Inks {
            tabs: c(0xdfe3ea),
            bar: c(0xffffff),
            field: c(0xeef1f6),
            page: c(0xffffff),
            card: c(0xf3f6fb),
            line: c(0x000000).alpha(0.13),
            text: c(0x1f1f1f),
            dim: c(0x5c6064),
            blue: c(0x0b57d0),
            on_blue: c(0xffffff),
        },
        (false, true) => Inks {
            tabs: c(0xdfe3e8),
            bar: c(0xf9f9f9),
            field: c(0xffffff),
            page: c(0xf6f6f6),
            card: c(0xffffff),
            line: c(0x000000).alpha(0.14),
            text: c(0x1f1f1f),
            dim: c(0x5c6064),
            blue: c(0x0b57d0),
            on_blue: c(0xffffff),
        },
    }
}

/// What the browser is put together from. Each lies in the window at its own place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    /// The window with an empty tab, and the address in it.
    Blank,
    Typed,
    /// The window once more with the address, and the page of the extensions in it; what is under its head, which makes room; the
    /// line that says there are none.
    Head,
    Page,
    Side,
    None,
    /// What the developer mode adds, and its switch once it is on.
    Tools,
    On,
    /// The page is about to take the block; our extension.
    Ready,
    Added,
}
const PAINTED: [Piece; 10] = [Piece::Blank, Piece::Head, Piece::Page, Piece::Side, Piece::None, Piece::Tools, Piece::On, Piece::Added, Piece::Ready, Piece::Typed];
/// How far the page of Chrome moves down for its tools.
const ASIDE: f32 = 44.0;

impl Piece {
    fn at(self, edge: bool, text: f32) -> Rect {
        let page = rect(0.0, TOP, PAGE.0, PAGE.1 - TOP);
        let s = peek::switch(edge, text);
        match self {
            Piece::Blank => rect(0.0, 0.0, PAGE.0, PAGE.1),
            Piece::Head => rect(0.0, 0.0, PAGE.0, TOP),
            Piece::Typed => rect(100.0, TABS + 4.0, 560.0, 30.0),
            Piece::Side => rect(0.0, TOP + 52.0, 180.0, 80.0),
            Piece::None if edge => rect(258.0, TOP + 126.0, 500.0, 30.0),
            Piece::None => rect(180.0, TOP + 106.0, 640.0, 30.0),
            Piece::Tools if edge => rect(258.0, TOP + 60.0, 540.0, 40.0),
            Piece::Tools => rect(0.0, TOP + 46.0, PAGE.0, 46.0),
            Piece::On => rect(s.right() - 34.0, s.cy() - 10.0, 34.0, 20.0),
            Piece::Page | Piece::Ready => page,
            Piece::Added if edge => rect(258.0, TOP + 112.0, 540.0, 130.0),
            Piece::Added => rect(222.0, TOP + 52.0 + ASIDE + 4.0, 330.0, 148.0),
        }
    }
    fn there(self, b: &Beat, edge: bool) -> bool {
        let page = b.shown == Shown::Page;
        match self {
            // The page lies on top of it.
            Piece::Blank => true,
            Piece::Typed => b.shown == Shown::Typed,
            Piece::Head | Piece::Page => page,
            Piece::Side => page && !edge,
            Piece::None => page && !b.added,
            Piece::Tools | Piece::On => page && b.on,
            Piece::Ready => b.ready,
            Piece::Added => b.added,
        }
    }
    /// How much further down it is once there are tools.
    fn down(self, b: &Beat, edge: bool) -> f32 {
        if !edge && b.on && matches!(self, Piece::Side | Piece::None) {
            ASIDE
        } else {
            0.0
        }
    }
}
fn mode() -> &'static str {
    tr("Developer mode")
}
fn mode_wide(p: &Painter) -> f32 {
    p.measure(mode(), 12.0, 400).ceil()
}
fn knob(p: &Painter, r: Rect, on: bool, k: &Inks) {
    if on {
        p.fill(r, r.h / 2.0, k.blue);
        p.circle(r.right() - 8.0, r.cy(), 6.0, k.on_blue);
    } else {
        p.stroke(r, r.h / 2.0, 1.5, k.dim);
        p.circle(r.x + 8.0, r.cy(), 4.0, k.dim);
    }
}
fn puzzle(p: &Painter, r: Rect, col: Color) {
    p.icon(g::PUZZLE, r, r.h, col);
}
/// The window with its tabs and its address.
fn window(ui: &Ui, k: &Inks, title: &str, address: &str) {
    let p = &*ui.p;
    let all = p.area();
    p.fill(all, 0.0, k.tabs);
    let tab = |x: f32, name: &str, here: bool| {
        let r = rect(x, 7.0, 206.0, 31.0);
        if here {
            p.fill(rect(r.x, r.y, r.w, r.h + 9.0), 9.0, k.bar);
        }
        ui.text(name, rect(r.x + 34.0, r.y, 140.0, r.h), 12.0, 400, if here { k.text } else { k.dim });
        p.icon(g::CLOSE, rect(r.right() - 24.0, r.y, 12.0, r.h), 8.0, k.dim);
        rect(r.x + 11.0, r.y + 8.0, 15.0, 15.0)
    };
    let sign = tab(8.0, smooth_core::sites::TUBE, false);
    crate::services::draw(ui, crate::services::Mark::YoutubeMusic, sign);
    puzzle(p, tab(214.0, title, true), k.blue);
    for (i, s) in [g::CLOSE, g::SQUARE, g::LINE].into_iter().enumerate() {
        p.icon(s, rect(PAGE.0 - 30.0 - i as f32 * 36.0, 10.0, 16.0, 16.0), 9.0, k.dim);
    }
    p.fill(rect(0.0, TABS, PAGE.0, TOP - TABS), 0.0, k.bar);
    for (i, s) in [g::LEFT, g::RIGHT, g::REFRESH].into_iter().enumerate() {
        p.icon(s, rect(13.0 + i as f32 * 27.0, TABS + 11.0, 16.0, 16.0), 12.0, k.dim);
    }
    p.icon(g::MORE, rect(PAGE.0 - 29.0, TABS + 11.0, 16.0, 16.0), 12.0, k.dim);
    let field = rect(94.0, TABS + 5.5, 680.0, 27.0);
    p.fill(field, 13.5, k.field);
    if address.is_empty() {
        p.stroke(field, 13.5, 2.0, k.blue);
        p.fill(rect(field.x + 13.0, field.cy() - 7.5, 1.4, 15.0), 0.0, k.text);
    } else {
        ui.text(address, field.inset(13.0, 0.0), 12.5, 400, k.text);
    }
}
fn address(edge: bool) -> &'static str {
    if edge {
        "edge://extensions"
    } else {
        "chrome://extensions"
    }
}
fn paint(ui: &Ui, piece: Piece, edge: bool) {
    let (p, k) = (&*ui.p, inks(ui.c.dark, edge));
    let a = p.area();
    let wide = mode_wide(p);
    match piece {
        Piece::Blank => {
            window(ui, &k, tr("New tab"), "");
            p.fill(rect(0.0, TOP, PAGE.0, PAGE.1 - TOP), 0.0, k.page);
            p.fill(rect(200.0, TOP + 170.0, 420.0, 42.0), 21.0, k.bar);
            p.stroke(rect(200.0, TOP + 170.0, 420.0, 42.0), 21.0, 1.0, k.line);
            (0..4).for_each(|i| p.circle(262.0 + 88.0 * i as f32, TOP + 272.0, 22.0, k.line));
        }
        Piece::Typed => {
            p.fill(rect(4.0, 4.0, a.w - 8.0, 22.0), 0.0, k.field);
            ui.text(address(edge), rect(7.0, 1.5, a.w - 14.0, 27.0), 12.5, 400, k.text);
        }
        Piece::Head => window(ui, &k, tr("Extensions"), address(edge)),
        Piece::Page => {
            p.fill(a, 0.0, k.page);
            let s = peek::switch(edge, wide).offset(0.0, -TOP);
            if edge {
                p.fill(rect(229.0, 0.0, 1.0, a.h), 0.0, k.line);
                ui.text(tr("Extensions"), rect(28.0, 24.0, 190.0, 30.0), 20.0, 600, k.text);
                p.fill(rect(28.0, 68.0, 174.0, 30.0), 6.0, k.field);
                p.stroke(rect(28.0, 68.0, 174.0, 30.0), 6.0, 1.0, k.line);
                p.fill(rect(28.0, 108.0, 174.0, 30.0), 6.0, k.line);
                p.fill(rect(40.0, 120.0, 96.0, 6.0), 3.0, k.dim);
                p.fill(rect(40.0, 152.0, 118.0, 6.0), 3.0, k.line);
                p.fill(rect(258.0, 32.0, 150.0, 8.0), 4.0, k.dim);
                ui.text(mode(), rect(s.x + 6.0, s.y, 140.0, s.h), 12.5, 400, k.text);
            } else {
                puzzle(p, rect(20.0, 13.0, 20.0, 20.0), k.text);
                ui.text(tr("Extensions"), rect(53.0, 11.0, 130.0, 24.0), 17.0, 400, k.text);
                p.fill(rect(190.0, 8.0, 380.0, 30.0), 15.0, k.field);
                ui.text(mode(), rect(s.x + 4.0, s.y, wide + 4.0, s.h), 12.0, 400, k.text);
            }
            let x = s.right() - if edge { 6.0 } else { 4.0 };
            knob(p, rect(x - 27.0, s.cy() - 8.0, 27.0, 16.0), false, &k);
        }
        Piece::On => {
            let x = a.right() - if edge { 6.0 } else { 4.0 };
            let r = rect(x - 27.0, a.cy() - 8.0, 27.0, 16.0);
            p.fill(r.inset(-1.0, -1.0), 0.0, k.page);
            knob(p, r, true, &k);
        }
        Piece::Side => {
            p.fill(rect(-20.0, 0.0, 194.0, 36.0), 18.0, k.line);
            p.fill(rect(44.0, 15.0, 92.0, 6.0), 3.0, k.blue);
            p.fill(rect(44.0, 51.0, 110.0, 6.0), 3.0, k.dim);
        }
        Piece::None => {
            let r = if edge { rect(0.0, 11.0, 220.0, 7.0) } else { a.center(300.0, 7.0) };
            p.fill(r, 3.5, k.line);
        }
        Piece::Tools => {
            let one = |x: f32, w: f32, q: f32| {
                let r = rect(x, a.cy() - 15.0, w, 29.0);
                p.stroke(r, q, 1.0, k.blue.alpha(0.6));
                p.fill(r.center(w - 34.0, 6.0), 3.0, if edge { k.dim } else { k.blue });
            };
            if edge {
                p.fill(rect(0.0, a.cy() - 4.0, 150.0, 7.0), 3.5, k.dim);
                one(270.0, 160.0, 6.0);
                one(438.0, 102.0, 6.0);
            } else {
                one(20.0, 210.0, 14.5);
                one(242.0, 150.0, 14.5);
                one(404.0, 104.0, 14.5);
                p.fill(rect(0.0, a.bottom() - 1.0, a.w, 1.0), 0.0, k.line);
            }
        }
        Piece::Ready => {
            p.fill(a, 0.0, k.page.alpha(0.88));
            p.stroke(a.inset(12.0, 12.0), 12.0, 3.0, k.blue.alpha(0.6));
            ui.center(tr("Drop to install"), a.offset(0.0, 34.0), 24.0, 400, k.text);
        }
        Piece::Added => {
            p.fill(a, 10.0, k.card);
            p.stroke(a, 10.0, 1.0, k.line);
            logo::icon(p, rect(20.0, 16.0, 38.0, 38.0));
            ui.text(tr("ButterSmooth for YouTube Music"), rect(74.0, 14.0, a.w - 90.0, 20.0), 13.0, 600, k.text);
            p.fill(rect(74.0, 46.0, a.w - 110.0, 6.0), 3.0, k.line);
            p.fill(rect(74.0, 62.0, a.w - 170.0, 6.0), 3.0, k.line);
            let y = if edge { 18.0 } else { a.h - 34.0 };
            knob(p, rect(a.w - 45.0, y, 27.0, 16.0), true, &k);
        }
    }
}
fn pointer(p: &Painter) {
    let s = 0.75;
    let v = [(1.5, 1.5), (1.5, 21.5), (6.3, 16.9), (9.5, 24.5), (13.1, 23.0), (9.9, 15.6), (16.5, 15.6)].map(|(x, y)| (x * s + 1.0, y * s + 1.0));
    p.area_of(&v, Color::WHITE);
    let mut round = v.to_vec();
    round.extend([v[0], v[1]]);
    p.trace(&round, 1.1, true, Color::BLACK);
}
fn ring(p: &Painter, r: Rect, c: Color) {
    let r = r.inset(-3.0, -3.0);
    p.stroke(r.inset(-4.5, -4.5), r.h, 4.5, c.alpha(0.22));
    p.stroke(r.inset(-2.0, -2.0), r.h, 2.5, c);
}
fn hook(p: &Painter, c: Color) {
    p.trace(&[(14.5, 22.5), (19.8, 27.8), (29.8, 16.8)], 2.6, true, c);
}
/// The switch as the camera sees it.
fn aim(p: &Painter, c: &Camera, edge: bool) -> Rect {
    c.see(peek::switch(edge, mode_wide(p)))
}

/// As it stands in a picture.
pub fn still(ui: &mut Ui, now: Peek) {
    let (st, ctx, c) = (ui.st, ui.ctx, ui.c);
    let Play::Scene(scene, edge, n) = now.play else {
        return ui.p.inner(now.r, |p| hook(p, c.good));
    };
    let b = peek::beats(scene, edge)[n];
    let wide = mode_wide(ui.p);
    ui.p.within(now.r, ROUND);
    ui.p.inner(now.r, |p| {
        let z = b.camera.zoom;
        for piece in PAINTED {
            if piece.there(&b, edge) {
                let r = b.camera.see(piece.at(edge, wide).offset(0.0, piece.down(&b, edge)));
                p.small(r, z, |p| paint(&Ui::new(p, st, ctx), piece, edge));
            }
        }
        if b.ring {
            ring(p, aim(p, &b.camera, edge), c.accent);
        }
        if b.held {
            logo::icon(p, rect(b.block.0, b.block.1, BLOCK, BLOCK));
        }
        if let Some((x, y)) = b.pointer {
            p.inner(rect(x, y, POINTER.0, POINTER.1), |p| pointer(p));
        }
    });
    ui.p.out();
    ui.p.stroke(now.r, ROUND, 1.0, c.line);
}

/// One piece of the browser. It is painted when it is first seen, and moves only down.
struct Part {
    piece: Piece,
    slide: Slide,
    face: Layer,
}
struct Stage {
    slide: Slide,
    parts: Vec<Part>,
    /// All of the browser, moved and scaled as one.
    world: Slide,
    ring: Layer,
    pointer: (Slide, Layer),
    block: (Slide, Layer),
    beat: Beat,
}
enum Kind {
    Stage(Box<Stage>),
    Check(Slide),
}
struct Live {
    is: Peek,
    pal: Palette,
    scale: f32,
    kind: Kind,
}
impl Live {
    fn slide(&self) -> &Slide {
        match &self.kind {
            Kind::Stage(s) => &s.slide,
            Kind::Check(s) => s,
        }
    }
}
#[derive(Default)]
pub struct Peeks(Option<Live>);

const LIGHT: Duration = Duration::from_millis(180);

fn view(cx: &Cx, r: Rect, round: f32) -> Result<Slide> {
    let (c, k) = (&cx.gfx.compositor, cx.scale);
    let slide = Slide::new(cx.gfx)?;
    slide.visual.SetSize(Vector2 { X: r.w * k, Y: r.h * k })?;
    let shape = c.CreateRoundedRectangleGeometry()?;
    shape.SetSize(Vector2 { X: r.w * k, Y: r.h * k })?;
    shape.SetCornerRadius(Vector2 { X: round * k, Y: round * k })?;
    slide.visual.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
    Ok(slide)
}
impl Stage {
    fn new(cx: &Cx, r: Rect, b: Beat) -> Result<Stage> {
        let slide = view(cx, r, ROUND)?;
        let world = Slide::new(cx.gfx)?;
        let kids = slide.visual.Children()?;
        kids.InsertAtTop(&world.visual)?;
        let (ring, k) = (cx.gfx.layer()?, cx.scale);
        ring.visual.SetOpacity(0.0)?;
        kids.InsertAtTop(&ring.visual)?;
        let held = |w: f32, h: f32, f: &dyn Fn(&mut Painter)| -> Result<(Slide, Layer)> {
            let (s, l) = (Slide::new(cx.gfx)?, cx.gfx.layer()?);
            l.paint(w, h, k, |p| f(p))?;
            s.visual.Children()?.InsertAtTop(&l.visual)?;
            s.visual.SetOpacity(0.0)?;
            kids.InsertAtTop(&s.visual)?;
            Ok((s, l))
        };
        let block = held(BLOCK, BLOCK, &|p| logo::icon(p, p.area()))?;
        let pointer = held(POINTER.0, POINTER.1, &|p| pointer(p))?;
        let edge = cx.gfx.layer()?;
        edge.paint(r.w, r.h, k, |p| p.stroke(p.area(), ROUND, 1.0, cx.st.pal.line))?;
        kids.InsertAtTop(&edge.visual)?;
        Ok(Stage { slide, parts: vec![], world, ring, pointer, block, beat: b })
    }
    /// Paint a piece. Nobody sees it yet.
    fn make(&mut self, cx: &Cx, piece: Piece, edge: bool, r: Rect, down: f32, now: Instant) -> Result<usize> {
        let k = cx.scale;
        let p = Part { piece, slide: Slide::new(cx.gfx)?, face: cx.gfx.layer()? };
        p.face.paint(r.w, r.h, k * NEAR, |p| paint(&Ui::new(p, cx.st, cx.ctx), piece, edge))?;
        p.slide.visual.Children()?.InsertAtTop(&p.face.visual)?;
        p.slide.visual.SetOpacity(0.0)?;
        p.slide.go(r.x * k * NEAR, (r.y + down) * k * NEAR, None, now)?;
        // In the order they lie on each other, whichever came first.
        let place = |p: Piece| PAINTED.iter().position(|o| *o == p);
        let i = self.parts.iter().take_while(|o| place(o.piece) < place(piece)).count();
        let kids = self.world.visual.Children()?;
        match i.checked_sub(1).and_then(|i| self.parts.get(i)) {
            Some(under) => kids.InsertAbove(&p.slide.visual, &under.slide.visual)?,
            None => kids.InsertAtBottom(&p.slide.visual)?,
        }
        self.parts.insert(i, p);
        Ok(i)
    }
    /// One piece that is seen only later is painted while there is little to do, so that no moment has to paint many at once.
    fn ahead(&mut self, cx: &Cx, later: &[Beat], edge: bool, now: Instant) -> Result<()> {
        let missing = |p: &&Piece| self.parts.iter().all(|o| o.piece != **p) && later.iter().any(|b| p.there(b, edge));
        let Some(&piece) = PAINTED.iter().find(missing) else { return Ok(()) };
        let wide = cx.gfx.shared.measure(mode(), 12.0, 400, None).0.ceil();
        self.make(cx, piece, edge, piece.at(edge, wide), piece.down(&self.beat, edge), now).map(drop)
    }
    /// Go to that moment. `on`: how what moves gets there; without it all of it is there at once.
    fn go(&mut self, cx: &Cx, b: Beat, edge: bool, fresh: bool, now: Instant) -> Result<()> {
        let k = cx.scale;
        let on = cx.motion.travel().filter(|_| !fresh);
        let time = if on.is_some() { LIGHT } else { Duration::ZERO };
        let was = std::mem::replace(&mut self.beat, b);
        let wide = cx.gfx.shared.measure(mode(), 12.0, 400, None).0.ceil();
        for piece in PAINTED {
            let there = piece.there(&b, edge);
            let old = self.parts.iter().position(|p| p.piece == piece);
            if !there && old.is_none() {
                continue;
            }
            let r = piece.at(edge, wide);
            let i = match old {
                Some(i) => i,
                None => self.make(cx, piece, edge, r, piece.down(&was, edge), now)?,
            };
            let p = &self.parts[i];
            p.slide.go(r.x * k * NEAR, (r.y + piece.down(&b, edge)) * k * NEAR, on, now)?;
            if old.is_none() || piece.there(&was, edge) != there {
                fade(&p.slide.visual, None, there as u8 as f32, time, Duration::ZERO)?;
            }
        }
        let c = b.camera;
        if fresh || was.camera != c {
            self.world.go(-c.x * c.zoom * k, -c.y * c.zoom * k, on, now)?;
            scale(&self.world.visual, None, c.zoom / NEAR, on, Duration::ZERO)?;
        }
        if b.ring != was.ring || fresh {
            if b.ring {
                let r = c.see(peek::switch(edge, wide));
                let all = r.inset(-HALO, -HALO);
                self.ring.paint(all.w, all.h, k, |p| ring(p, p.area().inset(HALO, HALO), cx.st.pal.accent))?;
                self.ring.visual.SetOffset(Vector3 { X: all.x * k, Y: all.y * k, Z: 0.0 })?;
            }
            fade(&self.ring.visual, None, b.ring as u8 as f32, time, Duration::ZERO)?;
        }
        let hold = |s: &Slide, at: (f32, f32), there: bool, had: bool| -> Result<()> {
            // What cannot be seen does not have to travel.
            s.go(at.0 * k, at.1 * k, on.filter(|_| had), now)?;
            if fresh || had != there {
                fade(&s.visual, None, there as u8 as f32, time, Duration::ZERO)?;
            }
            Ok(())
        };
        hold(&self.block.0, b.block, b.held, was.held && !fresh)?;
        let at = b.pointer.or(was.pointer).unwrap_or_default();
        hold(&self.pointer.0, at, b.pointer.is_some(), was.pointer.is_some() && !fresh)
    }
}

impl Peeks {
    /// Bring it to what the page says now; see `Fans::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, is: Option<Peek>, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        // From one step to the next it is the same browser, which goes along with the panel.
        let kind = |p: &Peek| match p.play {
            Play::Scene(_, edge, _) => Some(edge),
            Play::Check => None,
        };
        let stays = |l: &Live| is.is_some_and(|i| kind(&i) == kind(&l.is)) && l.pal == cx.st.pal && l.scale == cx.scale;
        if let Some(l) = self.0.take_if(|l| !stays(l)) {
            let (v, at) = (l.slide(), l.slide().target());
            let time = cx.motion.content_out();
            v.ride((at.0 + by.0, at.1 + by.1), by, on, now)?;
            fade(&v.visual, None, 0.0, time, Duration::ZERO)?;
            gone.push((host.clone(), v.visual.cast()?, now + time + LIGHT));
        }
        let Some(is) = is else { return Ok(()) };
        let r = px(is.r, cx.scale);
        if let Some(l) = &mut self.0 {
            l.slide().ride((r.x, r.y), by, on, now)?;
            if let (Kind::Stage(s), Play::Scene(scene, edge, n), true) = (&mut l.kind, is.play, l.is.play != is.play) {
                let all = peek::beats(scene, edge);
                let made = s.parts.len();
                s.go(cx, all[n], edge, false, now)?;
                if n > 0 && s.parts.len() == made && cx.motion.travel().is_some() {
                    s.ahead(cx, &all[n + 1..], edge, now)?;
                }
            }
            l.is = is;
            return Ok(());
        }
        let time = cx.motion.content_in();
        let kind = match is.play {
            Play::Scene(scene, edge, n) => {
                let b = peek::beats(scene, edge)[n];
                let mut s = Stage::new(cx, is.r, b)?;
                s.go(cx, b, edge, true, now)?;
                Kind::Stage(Box::new(s))
            }
            Play::Check => {
                let (s, l) = (Slide::new(cx.gfx)?, cx.gfx.layer()?);
                l.paint(is.r.w, is.r.h, cx.scale, |p| hook(p, cx.st.pal.good))?;
                s.visual.Children()?.InsertAtTop(&l.visual)?;
                // It is drawn from left to right.
                let clip = cx.gfx.compositor.CreateInsetClip()?;
                s.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                s.visual.SetClip(&clip)?;
                let far = cx.motion.travel().map(|_| r.w * 0.7);
                go(&clip, h!("RightInset"), far, 0.0, cx.motion.morph(), Duration::from_millis(160))?;
                Kind::Check(s)
            }
        };
        let l = Live { is, pal: cx.st.pal, scale: cx.scale, kind };
        let v = l.slide();
        host.Children()?.InsertAtTop(&v.visual)?;
        v.go(r.x, r.y, None, now)?;
        if !time.is_zero() {
            fade(&v.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
        }
        self.0 = Some(l);
        Ok(())
    }
}
