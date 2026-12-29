// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How loud each app is right now, in the mixer: a thin light inside the filled part of its line. It is painted once, as long as
//! the whole line, and a level only moves the edge that cuts it off. So music paints nothing.
use crate::fold::Gone;
use crate::surface::{px, Cx};
use smooth_compose::parts::Slide;
use smooth_compose::pieces::Veil;
use smooth_compose::Layer;
use smooth_core::color::Color;
use smooth_core::line::LOUD;
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use smooth_platform::audio::PEAK;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;

/// The light in the line of one app.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub exe: String,
    /// The whole line, whatever the volume is.
    pub r: Rect,
    /// How far it is filled. The light never reaches further.
    pub fill: f32,
    pub color: Color,
}
impl Light {
    /// How much of the line is lit.
    pub fn reach(&self, peaks: &[(String, u8)]) -> f32 {
        let level = peaks.iter().find(|p| p.0 == self.exe).map_or(0, |p| p.1.min(LOUD));
        self.r.w * self.fill.clamp(0.0, 1.0) * level as f32 / LOUD as f32
    }
}

struct One {
    is: Light,
    slide: Slide,
    lit: Layer,
    edge: InsetClip,
    /// How much is dark at its end, in pixels.
    dark: f32,
}
#[derive(Default)]
pub struct Lights(Vec<One>);
impl Lights {
    /// Bring them to what the page says now. The rest is as with `Faces::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, list: &[Light], by: (f32, f32), on: Option<Spring>, now: Instant, first: bool, veil: Option<&Veil>, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let mut old = std::mem::take(&mut self.0);
        for l in list {
            let r = px(l.r, k);
            let one = match old.iter().position(|o| o.is.exe == l.exe).map(|i| old.remove(i)) {
                Some(mut o) => {
                    if o.is.color != l.color || o.lit.stale() || (o.is.r.w, o.is.r.h) != (l.r.w, l.r.h) {
                        paint(&o.lit, l, k)?;
                    }
                    o.slide.ride((r.x, r.y), by, on, now)?;
                    o.is = l.clone();
                    o
                }
                None => {
                    let c = &cx.gfx.compositor;
                    let o = One { is: l.clone(), slide: Slide::new(cx.gfx)?, lit: cx.gfx.layer()?, edge: c.CreateInsetClip()?, dark: r.w };
                    paint(&o.lit, l, k)?;
                    o.edge.SetRightInset(r.w)?;
                    o.lit.visual.SetClip(&o.edge)?;
                    o.slide.visual.Children()?.InsertAtTop(&o.lit.visual)?;
                    if let Some(v) = veil {
                        v.over_on(&o.lit, 0.0, &o.slide.visual.cast()?)?;
                    }
                    host.Children()?.InsertAtTop(&o.slide.visual)?;
                    o.slide.go(r.x + by.0, r.y + by.1, None, now)?;
                    o.slide.go(r.x, r.y, on.filter(|_| !first), now)?;
                    o
                }
            };
            self.0.push(one);
        }
        for o in old {
            gone.push((host.clone(), o.slide.visual.cast()?, now));
        }
        self.glow(cx)
    }
    /// Another level. Only the edge moves.
    pub fn glow(&mut self, cx: &Cx) -> Result<()> {
        for o in &mut self.0 {
            let dark = px(o.is.r, cx.scale).w - (o.is.reach(&cx.st.peaks) * cx.scale).round();
            if std::mem::replace(&mut o.dark, dark) == dark {
                continue;
            }
            let time = if cx.motion.reduced { Duration::from_millis(1) } else { PEAK };
            let c = &cx.gfx.compositor;
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, dark, &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(windows::Foundation::TimeSpan { Duration: time.as_micros() as i64 * 10 })?;
            o.edge.StartAnimation(h!("RightInset"), &a)?;
        }
        Ok(())
    }
}
fn paint(l: &Layer, is: &Light, k: f32) -> Result<()> {
    let r = px(is.r, k);
    l.paint(r.w / k, r.h / k, k, |p| p.fill(rect(is.r.x - r.x / k, is.r.y - r.y / k, is.r.w, is.r.h), is.r.h / 2.0, is.color))
}
