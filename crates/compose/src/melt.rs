//! One picture turns into another that has the same things in other colours.
//!
//! Two pictures that fade over each other are both half gone in the middle: words get thin, and the ground shines
//! through. Here every pixel goes straight from one colour to the other, because the two are added up and not laid on
//! top of each other. The compositor does that alone; both stay alive in the meantime.
use crate::effect::Effect;
use crate::glass::{along, span, LATE};
use smooth_motion::Curve;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub struct Melt {
    /// Where the page used to be: it is as large as that, and shows both.
    pub host: ContainerVisual,
    /// What is painted hangs in here instead, and nowhere else.
    wraps: [ContainerVisual; 2],
    time: Duration,
    until: Option<Instant>,
}

const SHARES: [&HSTRING; 2] = [h!("mix.Source1Amount"), h!("mix.Source2Amount")];

impl Melt {
    /// `size` of the larger page, where the two are in it, and how far things reach over its edge. They must not hang
    /// anywhere yet, or any more. `apart`: they do not have the same things in the same places, so one goes before the
    /// other comes: words that lie on other words cannot be read.
    #[allow(clippy::too_many_arguments)]
    pub fn new(c: &Compositor, old: &ContainerVisual, new: &ContainerVisual, size: (f32, f32), at: [(f32, f32); 2], apart: bool, over: f32, time: Duration, curve: Curve) -> Result<Melt> {
        let whole = Vector2 { X: size.0 + 2.0 * over, Y: size.1 + 2.0 * over };
        let names = [h!("old"), h!("new")];
        let source = |n: &HSTRING| -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(n)?.cast() };
        let fx = Effect::mix(source(names[0])?, source(names[1])?);
        let props = windows_collections::IIterable::<HSTRING>::from(SHARES.map(|s| s.clone()).to_vec());
        let brush = c.CreateEffectFactoryWithProperties(&fx, &props)?.CreateBrush()?;
        let easing = along(c, curve)?;
        let mut wraps = vec![];
        for (i, page) in [old, new].into_iter().enumerate() {
            let wrap = c.CreateContainerVisual()?;
            // It follows the glass on its own as a rule. Here the host does that.
            page.StopAnimation(h!("Offset"))?;
            page.SetOffset(Vector3 { X: over + at[i].0, Y: over + at[i].1, Z: 0.0 })?;
            wrap.SetSize(whole)?;
            wrap.Children()?.InsertAtTop(page)?;
            let surface = c.CreateVisualSurface()?;
            surface.SetSourceVisual(&wrap)?;
            surface.SetSourceSize(whole)?;
            let picture = c.CreateSurfaceBrushWithSurface(&surface)?;
            // Pixel for pixel.
            picture.SetStretch(CompositionStretch::None)?;
            picture.SetHorizontalAlignmentRatio(0.0)?;
            picture.SetVerticalAlignmentRatio(0.0)?;
            picture.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
            brush.SetSourceParameter(names[i], &picture)?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            let (from, to) = match (apart, i) {
                (false, _) => (0.0, 1.0),
                (true, 0) => (0.0, 0.4),
                (true, _) => (0.35, 1.0),
            };
            a.InsertKeyFrame(0.0, 1.0 - i as f32)?;
            a.InsertKeyFrame(from, 1.0 - i as f32)?;
            a.InsertKeyFrameWithEasingFunction(to, i as f32, &easing)?;
            a.SetDuration(span(time))?;
            brush.Properties()?.StartAnimation(SHARES[i], &a)?;
            wraps.push(wrap);
        }
        let host = c.CreateContainerVisual()?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetSize(whole)?;
        sprite.SetOffset(Vector3 { X: -over, Y: -over, Z: 0.0 })?;
        sprite.SetBrush(&brush)?;
        host.Children()?.InsertAtTop(&sprite)?;
        Ok(Melt { host, wraps: wraps.try_into().ok().unwrap(), time, until: None })
    }
    /// When it is over. The first one to ask is there when everything has been painted and sets out, not before: the
    /// first page of many would end too early otherwise.
    pub fn until(&mut self, now: Instant) -> Instant {
        *self.until.get_or_insert(now + self.time + LATE)
    }
    /// Lets go of both pages. What becomes of them is up to whoever has them; the host has to go as well.
    pub fn free(&self) -> Result<()> {
        self.wraps.iter().try_for_each(|w| w.Children()?.RemoveAll())
    }
}
