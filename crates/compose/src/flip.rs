//! Pictures that take turns, like a flip book. All of them lie side by side on one sheet, and a window as large as one of
//! them jumps along it. The compositor turns the pages: nothing here has a timer, and a new way through the book takes the
//! place of the one before. Sizes are physical pixels.
use crate::glass::{fade, put, span};
use crate::pieces::Veil;
use crate::{Gfx, Layer, Painter};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const AT: &HSTRING = h!("Offset.X");

pub struct Flip {
    pub visual: ContainerVisual,
    sheet: Layer,
    window: ContainerVisual,
    /// The same sheet again: what was seen before fades out there.
    ghost: SpriteVisual,
    behind: ContainerVisual,
    /// How large a picture is.
    size: Cell<(f32, f32)>,
}
impl Flip {
    pub fn new(gfx: &Rc<Gfx>) -> Result<Flip> {
        let c = &gfx.compositor;
        let sheet = gfx.layer()?;
        let ghost = c.CreateSpriteVisual()?;
        ghost.SetBrush(sheet.brush())?;
        let window = |on: &SpriteVisual| -> Result<ContainerVisual> {
            let v = c.CreateContainerVisual()?;
            v.SetClip(&c.CreateInsetClip()?)?;
            v.Children()?.InsertAtTop(on)?;
            Ok(v)
        };
        let (window, behind) = (window(&sheet.visual)?, window(&ghost)?);
        behind.SetOpacity(0.0)?;
        let visual = c.CreateContainerVisual()?;
        visual.Children()?.InsertAtTop(&window)?;
        visual.Children()?.InsertAtTop(&behind)?;
        Ok(Flip { visual, sheet, window, ghost, behind, size: Cell::default() })
    }
    /// `count` pictures of this size, painted `more` times finer than they are seen. `draw` gets all of the sheet, one
    /// unit for each pixel that is seen.
    pub fn paint(&self, (w, h): (f32, f32), count: usize, more: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let all = Vector2 { X: w * count as f32, Y: h };
        self.sheet.paint(all.X, all.Y, more, draw)?;
        self.sheet.stretch()?;
        self.sheet.visual.SetSize(all)?;
        self.ghost.SetSize(all)?;
        let one = Vector2 { X: w, Y: h };
        [&self.visual, &self.window, &self.behind].into_iter().try_for_each(|v| v.SetSize(one))?;
        self.size.set((w, h));
        Ok(())
    }
    /// It was painted small, one pixel for each of its own, and is seen many times larger without getting soft.
    pub fn coarse(&self) -> Result<()> {
        self.sheet.brush().SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)
    }
    /// It lies on something that scrolls, `y` below its top, and fades at the ends of the view.
    pub fn veil(&self, veil: &Veil, y: f32) -> Result<()> {
        veil.over(&self.sheet, y)?;
        self.ghost.SetBrush(&veil.mask(self.sheet.brush(), y, None)?)
    }
    pub fn stale(&self) -> bool {
        self.sheet.stale()
    }
    fn place(&self, i: usize) -> f32 {
        -(i as f32) * self.size.get().0
    }
    /// Show this one.
    pub fn stand(&self, i: usize) -> Result<()> {
        put(&self.behind, h!("Opacity"), 0.0)?;
        put(&self.sheet.visual, AT, self.place(i))
    }
    /// Show this one, while the one before it goes.
    pub fn cross(&self, from: usize, to: usize, time: Duration) -> Result<()> {
        self.stand(to)?;
        if time.is_zero() {
            return Ok(());
        }
        put(&self.ghost, AT, self.place(from))?;
        fade(&self.behind, Some(1.0), 0.0, time, Duration::ZERO)
    }
    /// Each for so long, one after the other, and then `end`.
    pub fn play(&self, all: &[(Duration, usize)], end: usize) -> Result<()> {
        let total = all.iter().map(|f| f.0).sum::<Duration>();
        let Some(first) = all.first().filter(|_| !total.is_zero()) else { return self.stand(end) };
        put(&self.behind, h!("Opacity"), 0.0)?;
        // It jumps: between two of them is a moment too short to be seen.
        const JUMP: f32 = 1e-4;
        let c = self.visual.Compositor()?;
        let (a, even) = (c.CreateScalarKeyFrameAnimation()?, c.CreateLinearEasingFunction()?);
        a.InsertKeyFrameWithEasingFunction(0.0, self.place(first.1), &even)?;
        let mut gone = Duration::ZERO;
        for (i, (time, at)) in all.iter().enumerate() {
            gone += *time;
            let t = if i + 1 == all.len() { 1.0 } else { gone.as_secs_f32() / total.as_secs_f32() };
            a.InsertKeyFrameWithEasingFunction(t - JUMP, self.place(*at), &even)?;
            a.InsertKeyFrameWithEasingFunction(t, self.place(all.get(i + 1).map_or(end, |n| n.1)), &c.CreateStepEasingFunction()?)?;
        }
        a.SetDuration(span(total))?;
        self.sheet.visual.StartAnimation(AT, &a)
    }
}
