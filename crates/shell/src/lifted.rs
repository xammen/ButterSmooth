// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What hangs on the pointer in Start: an app or a folder, over the page and with a shadow. It follows at once, and goes to its
//! place on a spring. The page is not painted for that.
use crate::fold::Gone;
use crate::surface::Cx;
use crate::views::pins;
use smooth_compose::glass::{fade, go, scale};
use smooth_compose::parts::Slide;
use smooth_compose::Layer;
use smooth_core::folders::Key;
use smooth_core::rect;
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// Room for the largest of them.
const SIDE: f32 = 64.0;
/// So much nearer it is.
const NEAR: f32 = 1.08;
const SHADE: f32 = 0.3;

pub struct Lifted {
    slide: Slide,
    body: Layer,
    shadow: DropShadow,
}
impl Lifted {
    /// `at`: where its middle is on the page.
    pub fn new(cx: &Cx, host: &ContainerVisual, key: &Key, at: (f32, f32)) -> Result<Lifted> {
        let k = cx.scale;
        let body = cx.gfx.layer()?;
        body.paint(SIDE, SIDE, k, |p| pins::held(p, cx.st, key, rect(0.0, 0.0, SIDE, SIDE)))?;
        let half = SIDE * k / 2.0;
        body.visual.SetCenterPoint(Vector3 { X: half, Y: half, Z: 0.0 })?;
        body.visual.SetOffset(Vector3 { X: -half, Y: -half, Z: 0.0 })?;
        let shadow = cx.gfx.compositor.CreateDropShadow()?;
        shadow.SetMask(body.brush())?;
        shadow.SetBlurRadius(18.0 * k)?;
        shadow.SetOffset(Vector3 { X: 0.0, Y: 6.0 * k, Z: 0.0 })?;
        body.visual.SetShadow(&shadow)?;
        let on = cx.motion.feedback();
        go(&shadow, h!("Opacity"), Some(0.0), SHADE, on, Duration::ZERO)?;
        scale(&body.visual, Some(1.0), NEAR, on, Duration::ZERO)?;
        let slide = Slide::new(cx.gfx)?;
        slide.visual.Children()?.InsertAtTop(&body.visual)?;
        slide.go(at.0 * k, at.1 * k, None, Instant::now())?;
        host.Children()?.InsertAtTop(&slide.visual)?;
        Ok(Lifted { slide, body, shadow })
    }
    pub fn to(&self, cx: &Cx, at: (f32, f32)) -> Result<()> {
        self.slide.go(at.0 * cx.scale, at.1 * cx.scale, None, Instant::now())
    }
    /// Into its place, and as large as it is there.
    pub fn land(&self, cx: &Cx, at: (f32, f32), size: f32) -> Result<()> {
        let on = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
        self.slide.go((at.0 * cx.scale).round(), (at.1 * cx.scale).round(), on, Instant::now())?;
        scale(&self.body.visual, None, size, on, Duration::ZERO)?;
        go(&self.shadow, h!("Opacity"), None, 0.0, on, Duration::ZERO)
    }
    /// The page shows it by now, or it is nowhere any more.
    pub fn leave(self, wait: Duration, time: Duration, gone: &mut Gone) -> Result<()> {
        fade(&self.slide.visual, None, 0.0, time, wait)?;
        gone.push((self.slide.visual.Parent()?, self.slide.visual.cast()?, Instant::now() + wait + time));
        Ok(())
    }
}
