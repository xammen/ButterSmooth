// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture or a film behind what is painted: what somebody has put over Start, there, and in the settings while they cut it.
//!
//! It ends in the ground of the panel, and behind the words lies something soft. All of that is painted once. What moves is
//! four numbers, how large and where, in the compositor: the still picture, the film over it and what is seen of it beyond
//! the frame all hang on them, so none of them can be late.
use crate::surface::{px, Cx};
use crate::ui::PANEL;
use smooth_compose::glass::{fade, put, steer, LATE};
use smooth_compose::pace::lasting;
use smooth_compose::{Bitmap, Layer, Painter};
use smooth_core::backdrop::{Cut, Part, Veil, W};
use smooth_core::color::Color;
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Spring};
use smooth_platform::footage::fit;
use smooth_platform::image::Pixels;
use smooth_platform::projector::Showing;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorInterop;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// A film that is being shown somewhere. It ends when nobody has it any more.
pub struct Reel {
    pub showing: Showing,
    pub id: u64,
    /// There is a picture on its surface.
    pub seen: Cell<bool>,
}

/// Where somebody is cutting it.
#[derive(Clone, Copy, PartialEq)]
pub struct Bench {
    /// As far as this the rest of the picture shows.
    pub room: Rect,
    /// The band and what belongs to it below, in one piece, and its ground.
    pub panel: Rect,
    pub solid: Color,
}
#[derive(Clone)]
pub struct Show {
    /// The band, and where in it the picture ends.
    pub r: Rect,
    pub end: (f32, f32),
    /// What is there before the film is, if nothing else on the page is that.
    pub still: Option<Rc<Bitmap>>,
    pub film: Option<Rc<Reel>>,
    pub veil: Veil,
    /// What is seen of a picture of this shape.
    pub cut: Cut,
    pub size: (f32, f32),
    pub bench: Option<Bench>,
    /// How long it goes round, and the line along which that is shown.
    pub round: Option<(Rect, Part)>,
}
impl PartialEq for Show {
    fn eq(&self, o: &Show) -> bool {
        let same = |a: &Option<Rc<Bitmap>>, b: &Option<Rc<Bitmap>>| a.as_ref().map(Rc::as_ptr) == b.as_ref().map(Rc::as_ptr);
        let film = |a: &Option<Rc<Reel>>| a.as_ref().map(|r| (r.id, r.seen.get()));
        same(&self.still, &o.still)
            && film(&self.film) == film(&o.film)
            && (self.r, self.end, self.veil, self.cut, self.size, self.bench, self.round) == (o.r, o.end, o.veil, o.cut, o.size, o.bench, o.round)
    }
}

impl Show {
    /// All of it at once, where nothing moves.
    pub fn paint(&self, p: &Painter) {
        let radius = PANEL * self.r.w / W;
        if let Some(b) = self.bench {
            let c = self.cut.rect(self.size);
            let (w, h) = (self.r.w / c.w, self.r.h / c.h);
            if let Some(s) = &self.still {
                p.image(s, rect(self.r.x - c.x * w, self.r.y - c.y * h, w, h), 0.0, REST);
            }
            p.fill(b.panel, radius, b.solid);
        }
        if let Some(b) = &self.still {
            let part = self.cut.pixels(b.w, b.h);
            let q = fit(&Pixels { w: b.w, h: b.h, bgra: b.bgra.clone() }, part, 1440, 464);
            p.image_ending(&Bitmap::new(q.w, q.h, q.bgra), self.r, radius, 1.0, self.end);
        }
        let (w, h, px) = self.veil.picture();
        p.image_ending(&Bitmap::new(w, h, px), self.r, radius, 1.0, self.end);
        if let Some((r, _)) = self.round {
            p.fill(rect(r.x + r.w * 0.3, r.y, 2.0, r.h), 1.0, Color::WHITE);
        }
    }
}
/// How much of the rest is seen, in a room of this size: less and less towards its edges, `over` so many units, and nothing
/// where the title is. One pixel for so many units is enough: it is all soft.
const COARSE: f32 = 4.0;
const SOON: f32 = 84.0;
const SLOWLY: f32 = 190.0;
fn edges(w: f32, h: f32, over: f32) -> Rc<Bitmap> {
    let soft = |v: f32| {
        let t = v.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (cols, rows) = ((w / COARSE).ceil().max(1.0) as u32, (h / COARSE).ceil().max(1.0) as u32);
    let at = |i: u32| (i as f32 + 0.5) * COARSE;
    let px = (0..rows).flat_map(|j| (0..cols).map(move |i| (at(i), at(j)))).flat_map(|(x, y)| {
        let side = soft((x.min(w - x) + 10.0) / over);
        [(side * soft((y - 38.0) / over) * soft((h - y + 6.0) / over) * 255.0 + 0.5) as u8; 4]
    });
    Bitmap::new(cols, rows, px.collect())
}

/// The colours of a picture, so soft that nothing of it can be made out, for a room of this size. Where the picture has
/// ended there is still something of it. On a light ground a dark one would only be dirt: there it is as light as it can be
/// and keeps its hue.
fn glow(b: &Bitmap, w: f32, h: f32, light: bool) -> Rc<Bitmap> {
    const COLS: usize = 6;
    const ROWS: usize = 5;
    const LOOKS: usize = 12;
    let mut cells = [[[0.0f32; 3]; COLS]; ROWS];
    for (j, row) in cells.iter_mut().enumerate() {
        for (i, c) in row.iter_mut().enumerate() {
            for n in 0..LOOKS * LOOKS {
                let at = |cell: usize, of: usize, n: usize, all: u32| ((cell * LOOKS + n) * all as usize / (of * LOOKS)).min(all as usize - 1);
                let p = (at(j, ROWS, n / LOOKS, b.h) * b.w as usize + at(i, COLS, n % LOOKS, b.w)) * 4;
                c.iter_mut().zip(&b.bgra[p..p + 3]).for_each(|(c, v)| *c += *v as f32 / (LOOKS * LOOKS) as f32);
            }
        }
    }
    if light {
        for c in cells.iter_mut().flatten() {
            let up = 255.0 - c.iter().copied().fold(0.0, f32::max);
            c.iter_mut().for_each(|v| *v += up);
        }
    }
    // Between them it goes over as softly as it can: a spline that does not have to touch any of them.
    let four = |v: f32, n: usize| {
        let v = v * n as f32 - 0.5;
        let (i, t) = (v.floor(), v - v.floor());
        let k = [(1.0 - t).powi(3), 3.0 * t.powi(3) - 6.0 * t * t + 4.0, -3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0, t.powi(3)];
        std::array::from_fn::<_, 4, _>(|j| ((i as i32 + j as i32 - 1).clamp(0, n as i32 - 1) as usize, k[j] / 6.0))
    };
    let mask = edges(w, h, SLOWLY);
    let px = mask.bgra.as_chunks::<4>().0.iter().enumerate().flat_map(|(n, m)| {
        let (x, y) = ((n as u32 % mask.w) as f32 + 0.5, (n as u32 / mask.w) as f32 + 0.5);
        let (xs, ys) = (four(x / mask.w as f32, COLS), four(y / mask.h as f32, ROWS));
        let mut c = [0.0f32; 3];
        for (j, ky) in ys {
            for (i, kx) in xs {
                c.iter_mut().zip(cells[j][i]).for_each(|(c, v)| *c += v * kx * ky);
            }
        }
        let a = m[3] as f32 / 255.0;
        [c[0], c[1], c[2], 255.0].map(|v| (v * a + 0.5) as u8)
    });
    Bitmap::new(mask.w, mask.h, px.collect())
}

/// One picture, or one film, behind the frame.
struct Sheet {
    /// Whose it is.
    key: u64,
    sprite: SpriteVisual,
    /// The same, all of it.
    whole: SpriteVisual,
    seen: bool,
    _layer: Option<Layer>,
    _film: Option<Rc<Reel>>,
}
pub struct Canvas {
    pub visual: ContainerVisual,
    /// The panel under the band, and the part of it with the controls: it steps back while a hand is on the picture.
    ground: Layer,
    under: Layer,
    /// What lies beyond the frame.
    beyond: ContainerVisual,
    edges: Layer,
    /// The colours of the picture, behind all of it.
    glow: Layer,
    glows: Option<u64>,
    mask: Layer,
    sheets: Vec<Sheet>,
    veil: Option<(Veil, Layer)>,
    at: CompositionPropertySet,
    place: [Animated; 4],
    held: bool,
    head: SpriteVisual,
    show: Option<(Show, f32)>,
    gone: Vec<(Visual, ContainerVisual, Instant)>,
}
const NAMES: [&HSTRING; 4] = [h!("sx"), h!("sy"), h!("x"), h!("y")];
/// The same in the room around the frame: how large that is beside it, and where it begins.
const ROOM: [&HSTRING; 4] = [h!("kx"), h!("ky"), h!("ox"), h!("oy")];
/// How much is seen of what is cut away, and while a hand is on it.
const REST: f32 = 0.4;
const HELD: f32 = 0.7;
/// How solid the panel is under the controls, and then.
const PANE: f32 = 1.0;
const THIN: f32 = 0.5;
/// So far below the band it still is, whatever is done with it.
const LAST: f32 = 30.0;
/// How much there is of the glow.
const GLOW: f32 = 0.3;

/// How large all of the picture is, and where, for this part of it to fill a frame of `w` by `h`.
fn numbers(cut: &Cut, size: (f32, f32), w: f32, h: f32) -> [f32; 4] {
    let r = cut.rect(size);
    [1.0 / r.w, 1.0 / r.h, -r.x / r.w * w, -r.y / r.h * h]
}
fn key_of(b: &Rc<Bitmap>) -> u64 {
    Rc::as_ptr(b) as u64
}

impl Canvas {
    /// `alone`: nothing else on the page shows the picture until the film comes.
    pub fn new(cx: &Cx, alone: bool) -> Result<Canvas> {
        let c = &cx.gfx.compositor;
        let (visual, beyond) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let (ground, under, glow) = (cx.gfx.layer()?, cx.gfx.layer()?, cx.gfx.layer()?);
        glow.visual.SetOpacity(0.0)?;
        visual.Children()?.InsertAtTop(&glow.visual)?;
        beyond.SetOpacity(REST)?;
        under.visual.SetOpacity(PANE)?;
        if !alone {
            visual.SetOpacity(0.0)?;
        }
        visual.Children()?.InsertAtTop(&beyond)?;
        visual.Children()?.InsertAtTop(&under.visual)?;
        visual.Children()?.InsertAtTop(&ground.visual)?;
        let at = c.CreatePropertySet()?;
        for (n, v) in NAMES.iter().zip([1.0, 1.0, 0.0, 0.0]) {
            at.InsertScalar(n, v)?;
        }
        for (n, v) in ROOM.iter().zip([1.0, 1.0, 0.0, 0.0]) {
            at.InsertScalar(n, v)?;
        }
        let head = c.CreateSpriteVisual()?;
        head.SetBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(Color::WHITE))?)?;
        head.SetOpacity(0.0)?;
        Ok(Canvas {
            visual,
            ground,
            under,
            beyond,
            edges: cx.gfx.layer()?,
            glow,
            glows: None,
            mask: cx.gfx.layer()?,
            sheets: vec![],
            veil: None,
            at,
            place: [1.0, 1.0, 0.0, 0.0].map(Animated::new),
            held: false,
            head,
            show: None,
            gone: vec![],
        })
    }
    /// The line that goes along the pictures of the film. It lies over the page.
    pub fn head(&self) -> &SpriteVisual {
        &self.head
    }
    /// Bring it to what the page says. Returns whether the film is over what was there before.
    pub fn update(&mut self, cx: &Cx, s: &Show, first: bool) -> Result<bool> {
        let (k, now) = (cx.scale, Instant::now());
        self.gone.retain(|(v, host, until)| {
            let over = now >= *until;
            if over {
                let _ = host.Children().and_then(|c| c.Remove(v));
            }
            !over
        });
        let r = px(s.r, k);
        let was = self.show.replace((s.clone(), k));
        let same = |f: fn(&Show, &Show) -> bool| was.as_ref().is_some_and(|(o, ok)| *ok == k && f(o, s));
        if !same(|a, b| (a.r, a.end, a.bench) == (b.r, b.end, b.bench)) || self.mask.stale() {
            self.visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
            self.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
            let white = Bitmap::new(1, 1, vec![255; 4]);
            self.mask.paint(s.r.w, s.r.h, k, |p| p.image_ending(&white, p.area(), PANEL * s.r.w / W, 1.0, s.end))?;
            for x in &self.sheets {
                x.sprite.SetSize(Vector2 { X: r.w, Y: r.h })?;
            }
            if let Some(old) = self.veil.take() {
                self.visual.Children()?.Remove(&old.1.visual)?;
            }
            if let Some(b) = s.bench {
                let q = px(b.room, k);
                let size = Vector2 { X: q.w, Y: q.h };
                self.beyond.SetOffset(Vector3 { X: q.x - r.x, Y: q.y - r.y, Z: 0.0 })?;
                self.beyond.SetSize(size)?;
                self.sheets.iter().try_for_each(|x| x.whole.SetSize(size))?;
                for (n, v) in ROOM.iter().zip([r.w / q.w, r.h / q.h, r.x - q.x, r.y - q.y]) {
                    self.at.InsertScalar(n, v)?;
                }
                let soft = edges(b.room.w, b.room.h, SOON);
                self.edges.paint(b.room.w, b.room.h, k, |p| p.image(&soft, p.area(), 0.0, 1.0))?;
                // One panel, in two parts that meet at the end of the band.
                let (radius, end) = (PANEL * s.r.w / W, (s.r.h * k).round() / k);
                let part = |p: &mut Painter, part: Rect| {
                    p.clip(part);
                    p.fill(p.area(), radius, b.solid);
                    p.unclip();
                };
                self.glows = None;
                self.glow.visual.SetOffset(Vector3 { X: q.x - r.x, Y: q.y - r.y, Z: 0.0 })?;
                self.ground.paint(b.panel.w, b.panel.h, k, |p| {
                    part(p, rect(0.0, 0.0, b.panel.w, end));
                    p.fill_gradient(rect(0.0, end, b.panel.w, LAST), 0.0, &[(0.0, b.solid), (1.0, b.solid.alpha(0.0))], false);
                })?;
                self.under.paint(b.panel.w, b.panel.h, k, |p| part(p, rect(0.0, end, b.panel.w, b.panel.h - end)))?;
            }
            let to = numbers(&s.cut, s.size, r.w, r.h);
            self.place = to.map(Animated::new);
            for (n, v) in NAMES.iter().zip(to) {
                self.at.InsertScalar(n, v)?;
                put(&self.at, n, v)?;
            }
        }
        if let (Some(b), Some(m)) = (s.bench, s.still.as_ref().filter(|m| self.glows != Some(key_of(m)))) {
            let soft = glow(m, b.room.w, b.room.h, b.solid.luminance() > 0.4);
            self.glow.paint(b.room.w, b.room.h, k, |p| p.image(&soft, p.area(), 0.0, 1.0))?;
            fade(&self.glow.visual, None, GLOW, cx.motion.content_in() * 2, Duration::ZERO)?;
            self.glows = Some(key_of(m));
        }
        // Another picture comes over the one before, and the film over its still.
        let want: Vec<u64> = s.still.iter().map(key_of).chain(s.film.iter().map(|f| f.id)).collect();
        let time = cx.motion.content_in();
        for x in self.sheets.extract_if(.., |x| !want.contains(&x.key)).collect::<Vec<_>>() {
            for (v, host) in [(x.sprite, &self.visual), (x.whole, &self.beyond)] {
                fade(&v, None, 0.0, time, time / 2)?;
                self.gone.push((v.cast()?, host.clone(), now + time * 2 + LATE));
            }
        }
        if let Some(b) = s.still.as_ref().filter(|b| self.sheets.iter().all(|x| x.key != key_of(b))) {
            let l = cx.gfx.layer()?;
            l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
            l.brush().SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear)?;
            let brush = cx.gfx.compositor.CreateSurfaceBrushWithSurface(&l.picture().ok_or(Error::empty())?)?;
            self.add(cx, key_of(b), &brush, r, Some(l), None, !first)?;
        }
        if let Some(f) = s.film.as_ref().filter(|f| self.sheets.iter().all(|x| x.key != f.id)) {
            let i: ICompositorInterop = cx.gfx.compositor.cast()?;
            // Safety: the handle lives as long as the film, which is kept with the sheet.
            let surface = unsafe { i.CreateCompositionSurfaceForHandle(f.showing.surface())? };
            let brush = cx.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
            self.add(cx, f.id, &brush, r, None, Some(f.clone()), false)?;
        }
        let shown = s.film.as_ref().is_some_and(|f| f.seen.get());
        if let Some(x) = self.sheets.iter_mut().find(|x| x._film.is_some() && !x.seen && shown) {
            x.seen = true;
            // From its first picture on, which is the one that is there: nobody sees when that is.
            if s.bench.is_some() {
                fade(&x.sprite, Some(0.0), 1.0, time, Duration::ZERO)?;
                fade(&x.whole, Some(0.0), 1.0, time, Duration::ZERO)?;
            } else {
                // With what is behind the words, which the still picture has already.
                x.sprite.SetOpacity(1.0)?;
                fade(&self.visual, Some(0.0), 1.0, time * 2, Duration::ZERO)?;
            }
        }
        self.shade(cx, s)?;
        if !self.held {
            self.go(cx, &s.cut, cx.motion.room())?;
        }
        if !same(|a, b| a.round == b.round) {
            self.run(cx, s.round.filter(|_| shown))?;
        }
        Ok(shown)
    }
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, cx: &Cx, key: u64, brush: &CompositionSurfaceBrush, r: Rect, layer: Option<Layer>, film: Option<Rc<Reel>>, comes: bool) -> Result<()> {
        let c = &cx.gfx.compositor;
        brush.SetStretch(CompositionStretch::Fill)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear)?;
        let follow = |o: &CompositionObject, name: &HSTRING, e: &HSTRING| {
            let e = c.CreateExpressionAnimationWithExpression(e)?;
            e.SetReferenceParameter(h!("p"), &self.at)?;
            o.StartAnimation(name, &e)
        };
        let whole = c.CreateSpriteVisual()?;
        let all = c.CreateSurfaceBrushWithSurface(&brush.Surface()?)?;
        all.SetStretch(CompositionStretch::Fill)?;
        all.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear)?;
        let soft = c.CreateMaskBrush()?;
        soft.SetSource(&all)?;
        soft.SetMask(self.edges.brush())?;
        whole.SetBrush(&soft)?;
        let inner = brush.cast::<CompositionObject>()?;
        follow(&inner, h!("Scale"), h!("Vector2(p.sx, p.sy)"))?;
        follow(&inner, h!("Offset"), h!("Vector2(p.x, p.y)"))?;
        let outer = all.cast::<CompositionObject>()?;
        follow(&outer, h!("Scale"), h!("Vector2(p.sx * p.kx, p.sy * p.ky)"))?;
        follow(&outer, h!("Offset"), h!("Vector2(p.x + p.ox, p.y + p.oy)"))?;
        let masked = c.CreateMaskBrush()?;
        masked.SetSource(brush)?;
        masked.SetMask(self.mask.brush())?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&masked)?;
        sprite.SetSize(Vector2 { X: r.w, Y: r.h })?;
        whole.SetSize(self.beyond.Size()?)?;
        let hidden = film.is_some();
        if hidden {
            sprite.SetOpacity(0.0)?;
            whole.SetOpacity(0.0)?;
        } else if comes {
            fade(&sprite, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
            fade(&whole, Some(0.0), 1.0, cx.motion.content_in() * 2, Duration::ZERO)?;
        }
        // Under the soft thing behind the words, over what was there.
        match &self.veil {
            Some((_, v)) => self.visual.Children()?.InsertBelow(&sprite, &v.visual)?,
            None => self.visual.Children()?.InsertAtTop(&sprite)?,
        }
        self.beyond.Children()?.InsertAtTop(&whole)?;
        self.sheets.push(Sheet { key, sprite, whole, seen: !hidden, _layer: layer, _film: film });
        Ok(())
    }
    /// Another one behind the words, and nothing else.
    pub fn veil(&mut self, cx: &Cx, veil: Veil) -> Result<()> {
        let Some((mut s, _)) = self.show.clone() else { return Ok(()) };
        s.veil = veil;
        self.shade(cx, &s)
    }
    fn shade(&mut self, cx: &Cx, s: &Show) -> Result<()> {
        if self.veil.as_ref().is_some_and(|(v, _)| *v == s.veil) {
            return Ok(());
        }
        let l = cx.gfx.layer()?;
        let (w, h, px) = s.veil.picture();
        let b = Bitmap::new(w, h, px);
        l.paint(s.r.w, s.r.h, cx.scale, |p| p.image_ending(&b, p.area(), PANEL * s.r.w / W, 1.0, s.end))?;
        self.visual.Children()?.InsertAtTop(&l.visual)?;
        let time = cx.motion.content_in();
        if let Some((_, old)) = self.veil.take() {
            fade(&l.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
            fade(&old.visual, None, 0.0, time, time / 3)?;
            self.gone.push((old.visual.cast()?, self.visual.clone(), Instant::now() + time * 2 + LATE));
        }
        self.veil = Some((s.veil, l));
        Ok(())
    }
    /// Where somebody holds it, or where it comes to rest: on a spring all four numbers take the same way, so what does not
    /// move under the pointer does not move on the way either.
    pub fn go(&mut self, cx: &Cx, cut: &Cut, on: Option<Spring>) -> Result<()> {
        let Some((s, k)) = &self.show else { return Ok(()) };
        let (r, now) = (px(s.r, *k), Instant::now());
        let to = numbers(cut, s.size, r.w, r.h);
        if on.is_some() && self.place.iter().zip(to).all(|(a, t)| (a.target() - t).abs() < 1e-3) {
            return Ok(());
        }
        let on = on.filter(|_| !cx.motion.reduced);
        for ((a, n), t) in self.place.iter_mut().zip(NAMES).zip(to) {
            match on {
                Some(_) => {
                    let (at, _) = a.at(now);
                    *a = Animated::launch(now, at, 0.0, t, on);
                }
                None => a.set(t),
            }
            steer(&self.at, n, a, now)?;
        }
        Ok(())
    }
    /// A hand is on it, or has let it go.
    pub fn hold(&mut self, cx: &Cx, on: bool) -> Result<()> {
        if std::mem::replace(&mut self.held, on) != on {
            let (rest, pane) = if on { (HELD, THIN) } else { (REST, PANE) };
            fade(&self.beyond, None, rest, cx.motion.content_in(), Duration::ZERO)?;
            fade(&self.under.visual, None, pane, cx.motion.content_in(), Duration::ZERO)?;
        }
        Ok(())
    }
    /// The line runs along the part that goes round, from its beginning, again and again.
    pub fn run(&self, cx: &Cx, round: Option<(Rect, Part)>) -> Result<()> {
        let Some((r, part)) = round.filter(|r| r.1.secs() > 0.0) else { return fade(&self.head, None, 0.0, cx.motion.content_in() / 2, Duration::ZERO) };
        let r = px(r, cx.scale);
        let w = (2.0 * cx.scale).round();
        self.head.SetSize(Vector2 { X: w, Y: r.h })?;
        self.head.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        let c = &cx.gfx.compositor;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(0.0, r.x, &c.CreateLinearEasingFunction()?)?;
        a.InsertKeyFrameWithEasingFunction(1.0, r.right() - w, &c.CreateLinearEasingFunction()?)?;
        a.SetDuration(lasting(Duration::from_secs_f32(part.secs())))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.head.StartAnimation(h!("Offset.X"), &a)?;
        fade(&self.head, None, 0.95, cx.motion.content_in() / 2, Duration::ZERO)
    }
    /// It has begun anew, so the line does as well.
    pub fn again(&self, cx: &Cx) -> Result<()> {
        self.show.as_ref().map_or(Ok(()), |(s, _)| self.run(cx, s.round))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_glow_has_the_colours_of_the_picture_and_no_edges() {
        // Red on the left, blue on the right.
        let b = Bitmap::new(300, 100, (0..30000).flat_map(|i| if i % 300 < 150 { [0, 0, 200, 255] } else { [200, 0, 0, 255] }).collect());
        let g = glow(&b, 880.0, 680.0, false);
        let at = |x: u32| &g.bgra[((85 * g.w + x) * 4) as usize..][..4];
        assert!(at(50)[2] > 150 && at(50)[0] < 40 && at(170)[0] > 150 && at(170)[2] < 40, "{:?} {:?}", at(50), at(170));
        let black = glow(&Bitmap::new(8, 8, [0, 0, 0, 255].repeat(64)), 880.0, 680.0, true);
        assert!(black.bgra.as_chunks::<4>().0.iter().all(|p| p.iter().all(|v| *v == p[3])), "dirt on a light ground");
        assert!((1..g.w).all(|x| at(x).iter().zip(at(x - 1)).all(|(a, b)| a.abs_diff(*b) < 20)));
    }
    #[test]
    fn the_rest_ends_before_the_window_does() {
        let b = edges(880.0, 680.0, SOON);
        assert_eq!((b.w, b.h), (220, 170));
        let at = |x: u32, y: u32| b.bgra[((y * b.w + x) * 4) as usize];
        assert!(at(110, 85) == 255 && at(0, 85) < 20 && at(219, 85) < 20 && at(110, 0) == 0 && at(110, 169) < 20);
        // No step anywhere that could be seen.
        assert!((1..b.w).all(|x| at(x, 85).abs_diff(at(x - 1, 85)) < 20));
    }
    #[test]
    fn the_part_that_is_chosen_fills_the_frame() {
        let (w, h) = (1080.0, 348.0);
        for size in [(4000.0, 3000.0), (900.0, 1600.0)] {
            for cut in [Cut::default(), Cut { x: 0.4, y: 0.3, zoom: 2.5 }] {
                let c = cut.kept(size);
                let [sx, sy, x, y] = numbers(&c, size, w, h);
                let r = c.rect(size);
                // The corners of the part lie on those of the frame, and a square stays one.
                assert!((r.x * sx * w + x).abs() < 0.01 && (r.right() * sx * w + x - w).abs() < 0.01);
                assert!((r.y * sy * h + y).abs() < 0.01 && (r.bottom() * sy * h + y - h).abs() < 0.01);
                assert!((sx * w / size.0 - sy * h / size.1).abs() < 1e-3);
            }
        }
    }
}
