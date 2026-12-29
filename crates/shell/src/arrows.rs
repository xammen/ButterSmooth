// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The small arrows of what opens in its place, where one is part of a button. Each lies on a layer of its own and turns over
//! as its list opens. The page is not painted for that.
use crate::fold::Gone;
use crate::surface::{px, Cx};
use crate::ui::g;
use smooth_compose::glass::{fade, steer, LATE};
use smooth_compose::parts::Slide;
use smooth_compose::{Layer, Painter};
use smooth_core::color::Color;
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Spring};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    pub key: &'static str,
    /// A square, in the middle of which it turns.
    pub r: Rect,
    pub size: f32,
    pub color: Color,
    pub open: bool,
}
impl Arrow {
    /// For pictures.
    pub fn draw(&self, p: &Painter) {
        p.icon(if self.open { g::UP } else { g::DOWN }, self.r, self.size, self.color);
    }
}

struct One {
    is: Arrow,
    slide: Slide,
    /// What turns.
    body: ContainerVisual,
    face: Layer,
    angle: Animated,
}
#[derive(Default)]
pub struct Arrows(Vec<One>);
impl Arrows {
    /// Bring them to what the page says now. The rest is as with `Faces::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, list: &[Arrow], by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let mut old = std::mem::take(&mut self.0);
        for a in list {
            let (r, angle) = (px(a.r, k), if a.open { 180.0 } else { 0.0 });
            let one = match old.iter().position(|o| o.is.key == a.key).map(|i| old.remove(i)) {
                Some(mut o) => {
                    if o.face.stale() || (o.is.r.w, o.is.size) != (a.r.w, a.size) {
                        paint(&o.face, a, k)?;
                    } else if o.is.color != a.color {
                        // One comes to light as the other goes, together with the button it is on.
                        let (face, time) = (face(cx, &o.body, a)?, cx.motion.content_in());
                        fade(&face.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
                        fade(&o.face.visual, None, 0.0, time, Duration::ZERO)?;
                        gone.push((o.body.clone(), std::mem::replace(&mut o.face, face).visual.cast()?, now + time + LATE));
                    }
                    if o.angle.target() != angle {
                        let (x, speed) = o.angle.at(now);
                        o.angle = Animated::launch(now, x, speed, angle, cx.motion.follow().map(|s| Spring::new(s.omega, 1.0)));
                        steer(&o.body, h!("RotationAngleInDegrees"), &o.angle, now)?;
                    }
                    o.slide.ride((r.x, r.y), by, on, now)?;
                    o.is = *a;
                    o
                }
                None => {
                    let body = cx.gfx.compositor.CreateContainerVisual()?;
                    body.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    body.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
                    body.SetRotationAngleInDegrees(angle)?;
                    let o = One { is: *a, slide: Slide::new(cx.gfx)?, face: face(cx, &body, a)?, body, angle: Animated::new(angle) };
                    o.slide.visual.Children()?.InsertAtTop(&o.body)?;
                    host.Children()?.InsertAtTop(&o.slide.visual)?;
                    o.slide.go(r.x, r.y, None, now)?;
                    o
                }
            };
            self.0.push(one);
        }
        for o in old {
            gone.push((host.clone(), o.slide.visual.cast()?, now));
        }
        Ok(())
    }
}
fn face(cx: &Cx, body: &ContainerVisual, a: &Arrow) -> Result<Layer> {
    let l = cx.gfx.layer()?;
    paint(&l, a, cx.scale)?;
    body.Children()?.InsertAtTop(&l.visual)?;
    Ok(l)
}
fn paint(l: &Layer, a: &Arrow, k: f32) -> Result<()> {
    let r = px(a.r, k);
    l.paint(r.w / k, r.h / k, k, |p| p.icon(g::DOWN, rect(0.0, 0.0, r.w / k, r.h / k), a.size, a.color))
}
