//! Single letters that come out of a blur and go back into it, each on its own.
//!
//! A blur that changes would have to be worked out anew for every letter and every picture of the screen. Instead each letter is painted
//! once in four steps, from sharp to as blurred as it gets, and the compositor adds up the two that are next to what is wanted. The parts
//! are such that the sum is as wide as the blur in between would be. Nothing is painted while they move.
use crate::effect::Effect;
use crate::table;
use crate::{Align, Gfx, Layer, TextStyle};
use smooth_shapes::color::Color;
use smooth_shapes::rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_core::IInspectable;
use windows_numerics::{Vector2, Vector3};

/// The steps, as deviations in units of the interface.
pub const STEPS: [f32; 4] = [0.0, 1.1, 2.1, 3.2];
/// Around a letter there is room for the widest of them.
const PAD: f32 = 9.0;
/// So many places between two pixels a letter can stand at.
const PHASES: f32 = 4.0;
/// Whoever writes in five languages at once begins anew.
const MOST: usize = 600;

/// How much of each step makes this blur.
fn parts(blur: f32, steps: &[f32]) -> Vec<f32> {
    let last = steps.len() - 1;
    let mut out = vec![0.0; steps.len()];
    let b = blur.clamp(0.0, steps[last]);
    let i = (0..last).rev().find(|i| b >= steps[*i]).unwrap_or(0);
    let of = |i: usize| steps[i] * steps[i];
    let w = (b * b - of(i)) / (of(i + 1) - of(i));
    (out[i], out[i + 1]) = (1.0 - w, w);
    out
}
/// The compositor adds up four pictures at most. A letter that goes over into the other colour needs one of them for that, and does with
/// a step less.
const FEWER: [usize; 3] = [0, 1, 3];
/// How much of each of its four pictures a letter is made of.
fn shares(l: &Look, warm: bool) -> [f32; 4] {
    if warm {
        let p = parts(l.blur, &FEWER.map(|i| STEPS[i]));
        [p[0] * l.warm, p[1] * l.warm, p[2] * l.warm, 1.0 - l.warm]
    } else {
        parts(l.blur, &STEPS).try_into().unwrap()
    }
}

/// How a letter looks at one moment. `y` in units of the interface; `warm` from 1, the other colour, to 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub y: f32,
    pub alpha: f32,
    pub blur: f32,
    pub scale: f32,
    pub warm: f32,
}

struct Glyph {
    _layer: Layer,
    steps: [CompositionSurfaceBrush; 4],
    /// As large as this in pixels, and the letter begins so far in it.
    size: (f32, f32),
}

/// All letters of one size, in two colours.
pub struct Letters {
    gfx: Rc<Gfx>,
    size: f32,
    scale: f32,
    colors: [Color; 2],
    kept: RefCell<HashMap<(char, u8, bool), Rc<Glyph>>>,
    /// What adds up the steps.
    sum: CompositionEffectFactory,
    of: u64,
}

const NAMES: [&HSTRING; 4] = [h!("p0"), h!("p1"), h!("p2"), h!("p3")];
const PARTS: [&HSTRING; 4] = [h!("a.Source1Amount"), h!("a.Source2Amount"), h!("b.Source1Amount"), h!("b.Source2Amount")];

impl Letters {
    pub fn new(gfx: &Rc<Gfx>, size: f32, scale: f32, plain: Color, warm: Color) -> Result<Letters> {
        let source = |i: usize| -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(NAMES[i])?.cast() };
        let (a, b) = (Effect::sum("a", source(0)?, source(1)?, [0.0, 0.0]), Effect::sum("b", source(2)?, source(3)?, [0.0, 0.0]));
        let props = windows_collections::IIterable::<HSTRING>::from(PARTS.map(|s| s.clone()).to_vec());
        let sum = gfx.compositor.CreateEffectFactoryWithProperties(&Effect::sum("c", a.cast()?, b.cast()?, [1.0, 1.0]), &props)?;
        Ok(Letters { gfx: gfx.clone(), size, scale, colors: [plain, warm], kept: RefCell::default(), sum, of: gfx.generation() })
    }
    /// They were painted for something else: another screen, other colours, or a device that is gone.
    pub fn suits(&self, size: f32, scale: f32, plain: Color, warm: Color) -> bool {
        (self.size, self.scale, self.colors, self.of) == (size, scale, [plain, warm], self.gfx.generation())
    }
    fn glyph(&self, c: char, phase: u8, warm: bool) -> Result<Rc<Glyph>> {
        if let Some(g) = self.kept.borrow().get(&(c, phase, warm)) {
            return Ok(g.clone());
        }
        let (k, text) = (self.scale, c.to_string());
        let (wide, high) = self.gfx.shared.measure(&text, self.size, 400, None);
        let cell = (((wide + 2.0 * PAD) * k).ceil(), ((high + 2.0 * PAD) * k).ceil());
        let layer = self.gfx.layer()?;
        let style = TextStyle { size: self.size, weight: 400, align: Align::Center, color: self.colors[warm as usize], wrap: false };
        let mut done = Ok(());
        layer.paint(cell.0 * 4.0 / k, cell.1 / k, k, |p| {
            done = p.softer((cell.0 as u32, cell.1 as u32), &STEPS.map(|s| s * k), |p| p.text(&text, rect(phase as f32 / PHASES / k, 0.0, cell.0 / k, cell.1 / k), style));
        })?;
        done?;
        let picture = layer.picture().ok_or_else(Error::empty)?;
        let mut steps = vec![];
        for i in 0..4 {
            let b = self.gfx.compositor.CreateSurfaceBrushWithSurface(&picture)?;
            b.SetStretch(CompositionStretch::None)?;
            b.SetHorizontalAlignmentRatio(0.0)?;
            b.SetVerticalAlignmentRatio(0.0)?;
            b.SetOffset(Vector2 { X: -(i as f32) * cell.0, Y: 0.0 })?;
            steps.push(b);
        }
        let g = Rc::new(Glyph { _layer: layer, steps: steps.try_into().ok().unwrap(), size: cell });
        let mut kept = self.kept.borrow_mut();
        if kept.len() >= MOST {
            kept.clear();
        }
        kept.insert((c, phase, warm), g.clone());
        Ok(g)
    }
    /// A letter that begins at `x`, its line in the middle of `high`; in units of the interface. It cannot be seen yet. `warm`: it is
    /// born in the other colour.
    pub fn letter(&self, c: char, x: f32, high: f32, warm: bool) -> Result<Letter> {
        let k = self.scale;
        let wide = self.gfx.shared.measure(&c.to_string(), self.size, 400, None).0;
        // In the middle of its cell, and so moved a little if the cell is not as wide as it wants to be.
        let cell = ((wide + 2.0 * PAD) * k).ceil();
        let within = (cell - wide * k) / 2.0;
        let at = x * k - within;
        let phase = ((at - at.floor()) * PHASES).round().min(PHASES - 1.0);
        let g = self.glyph(c, phase as u8, warm)?;
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: g.size.0, Y: g.size.1 })?;
        v.SetCenterPoint(Vector3 { X: g.size.0 / 2.0, Y: g.size.1 / 2.0, Z: 0.0 })?;
        let y = ((high * k - g.size.1) / 2.0).round();
        v.SetOffset(Vector3 { X: at.floor(), Y: y, Z: 0.0 })?;
        v.SetOpacity(0.0)?;
        let cool = if warm { self.glyph(c, phase as u8, false)? } else { g.clone() };
        let b = self.sum.CreateBrush()?;
        for (i, n) in NAMES.iter().enumerate() {
            let s = if !warm { &g.steps[i] } else { FEWER.get(i).map_or(&cool.steps[0], |i| &g.steps[*i]) };
            b.SetSourceParameter(n, s)?;
        }
        v.SetBrush(&b)?;
        Ok(Letter { visual: v, brush: Some(b), warm, sum: self.sum.clone(), _glyph: g, cool, y, scale: k, off: x * k - at.floor() })
    }
}

pub struct Letter {
    pub visual: SpriteVisual,
    brush: Option<CompositionEffectBrush>,
    warm: bool,
    sum: CompositionEffectFactory,
    _glyph: Rc<Glyph>,
    cool: Rc<Glyph>,
    y: f32,
    scale: f32,
    /// Its place is so far to the right of its visual.
    off: f32,
}
impl Letter {
    /// Where its visual stands when it begins at `x`: on whole pixels, or it would be blurred at rest.
    pub fn left(&self, x: f32) -> f32 {
        (x * self.scale - self.off).round()
    }
    /// It looks like these, one after the other, evenly over `time`, and then stays like the last one.
    pub fn play(&mut self, looks: &[Look], time: Duration) -> Result<()> {
        let along = |f: &dyn Fn(&Look) -> f32| looks.iter().map(f).collect::<Vec<f32>>();
        let run = |o: &IInspectable, n: &HSTRING, f: &dyn Fn(&Look) -> f32| {
            let all = along(f);
            let still = all.iter().all(|v| *v == all[0]);
            table::run(o, n, if still { &all[..1] } else { &all }, time, Duration::ZERO)
        };
        let v: IInspectable = self.visual.cast()?;
        run(&v, h!("Opacity"), &|l| l.alpha)?;
        run(&v, h!("Offset.Y"), &|l| self.y + l.y * self.scale)?;
        run(&v, h!("Scale.X"), &|l| l.scale)?;
        run(&v, h!("Scale.Y"), &|l| l.scale)?;
        let soft = looks.iter().any(|l| l.blur > 0.0 || l.warm > 0.0);
        if self.brush.is_none() && soft {
            // It rested, and now it melts.
            let b = self.sum.CreateBrush()?;
            NAMES.iter().zip(&self.cool.steps).try_for_each(|(n, s)| b.SetSourceParameter(n, s))?;
            self.visual.SetBrush(&b)?;
            self.brush = Some(b);
        }
        let Some(b) = &self.brush else { return Ok(()) };
        let b: IInspectable = b.Properties()?.cast()?;
        for (i, part) in PARTS.iter().enumerate() {
            run(&b, part, &|l| shares(l, self.warm)[i])?;
        }
        Ok(())
    }
    /// It is sharp and has its last colour, and will be for a while: a plain picture is enough for that.
    pub fn rest(&mut self) -> Result<()> {
        if self.brush.take().is_some() {
            self.visual.SetBrush(&self.cool.steps[0])?;
            self.warm = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_steps_make_every_blur_between_them() {
        for steps in [STEPS.to_vec(), FEWER.map(|i| STEPS[i]).to_vec()] {
            for i in 0..=64 {
                let b = i as f32 * 0.05;
                let p = parts(b, &steps);
                assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-5 && p.iter().all(|v| (0.0..=1.0).contains(v)));
                // The squares of the deviations add up.
                let wide: f32 = p.iter().zip(&steps).map(|(p, s)| p * s * s).sum();
                assert!((wide.sqrt() - b.min(3.2)).abs() < 1e-3, "{b} {p:?}");
            }
        }
        assert_eq!((parts(0.0, &STEPS), parts(9.0, &STEPS)), (vec![1.0, 0.0, 0.0, 0.0], vec![0.0, 0.0, 0.0, 1.0]));
        // Whatever its colour, there is one letter, no more and no less.
        for warm in [0.0, 0.3, 1.0] {
            let l = Look { y: 0.0, alpha: 1.0, blur: 0.7, scale: 1.0, warm };
            assert!((shares(&l, true).iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }
}
