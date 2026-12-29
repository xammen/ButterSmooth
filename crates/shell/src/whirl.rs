// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The sign for asking anew. It turns on a layer of its own for as long as something is asked for, and then comes round to
//! where it stood, slower and slower. The page is not painted for that, and at rest nothing runs.
use crate::fold::Gone;
use crate::surface::{px, Cx};
use crate::ui::g;
use smooth_compose::glass::{fade, LATE};
use smooth_compose::pace::lasting;
use smooth_compose::parts::Slide;
use smooth_compose::{Layer, Painter};
use smooth_core::color::Color;
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Degrees in a second.
const SPEED: f32 = 400.0;
/// So far it goes on while it gets slower. At an even rate that takes twice as long as it would at full speed.
const COAST: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whirl {
    pub key: u64,
    /// A square, in the middle of which it turns.
    pub r: Rect,
    pub size: f32,
    pub color: Color,
    pub on: bool,
}
impl Whirl {
    /// For pictures.
    pub fn draw(&self, p: &Painter) {
        p.icon(g::REFRESH, self.r, self.size, self.color);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Turn {
    Still,
    /// Since when, and from which angle.
    On(Instant, f32),
    /// Coming to rest: since when, from where, for how long at full speed, and how far in all.
    Off(Instant, f32, f32, f32),
}
impl Turn {
    fn angle(self, now: Instant) -> f32 {
        let since = |t: Instant| now.saturating_duration_since(t).as_secs_f32();
        match self {
            Turn::Still => 0.0,
            Turn::On(t, a) => (a + since(t) * SPEED) % 360.0,
            Turn::Off(t, a, even, all) => {
                let (s, slow) = (since(t), 2.0 * COAST / SPEED);
                let left = 1.0 - ((s - even) / slow).clamp(0.0, 1.0);
                if s < even {
                    (a + s * SPEED) % 360.0
                } else {
                    (a + all - COAST * left * left) % 360.0
                }
            }
        }
    }
    /// It ends where it stood at first, with enough of a way left to slow down.
    fn end(self, now: Instant) -> Turn {
        let a = self.angle(now);
        let all = if 360.0 - a >= COAST { 360.0 - a } else { 720.0 - a };
        Turn::Off(now, a, (all - COAST) / SPEED, all)
    }
}

struct Live {
    is: Whirl,
    slide: Slide,
    face: Layer,
    turn: Turn,
}
#[derive(Default)]
pub struct Whirls(HashMap<u64, Live>);
impl Whirls {
    /// Bring them to what the page says now. The rest is as with `Arrows::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, all: &[Whirl], by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        for (_, l) in self.0.extract_if(|key, _| !all.iter().any(|w| w.key == *key)) {
            let time = cx.motion.content_out();
            fade(&l.slide.visual, None, 0.0, time, Duration::ZERO)?;
            gone.push((host.clone(), l.slide.visual.cast()?, now + time + LATE));
        }
        for w in all {
            let mut live = self.0.remove(&w.key);
            Self::one(&mut live, cx, host, *w, by, on, now)?;
            self.0.extend(live.map(|l| (w.key, l)));
        }
        Ok(())
    }
    fn one(live: &mut Option<Live>, cx: &Cx, host: &ContainerVisual, w: Whirl, by: (f32, f32), on: Option<Spring>, now: Instant) -> Result<()> {
        let k = cx.scale;
        let r = px(w.r, k);
        let l = match live {
            Some(l) => {
                if l.face.stale() || (l.is.size, l.is.color, l.is.r.w) != (w.size, w.color, w.r.w) {
                    paint(&l.face, &w, k)?;
                }
                l.slide.ride((r.x, r.y), by, on, now)?;
                l
            }
            none => {
                let l = Live { is: Whirl { on: false, ..w }, slide: Slide::new(cx.gfx)?, face: cx.gfx.layer()?, turn: Turn::Still };
                paint(&l.face, &w, k)?;
                l.face.visual.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
                l.slide.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                l.slide.visual.Children()?.InsertAtTop(&l.face.visual)?;
                host.Children()?.InsertAtTop(&l.slide.visual)?;
                l.slide.go(r.x, r.y, None, now)?;
                fade(&l.slide.visual, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
                none.insert(l)
            }
        };
        // Without movement the line beside it says what goes on.
        let on = w.on && !cx.motion.content_in().is_zero() && cx.motion.follow().is_some();
        let turns = matches!(l.turn, Turn::On(..));
        if on != turns {
            l.turn = if on { Turn::On(now, l.turn.angle(now)) } else { l.turn.end(now) };
            turn(&l.face.visual, l.turn)?;
        }
        l.is = w;
        Ok(())
    }
}
fn paint(l: &Layer, w: &Whirl, k: f32) -> Result<()> {
    let r = px(w.r, k);
    l.paint(r.w / k, r.h / k, k, |p| p.icon(g::REFRESH, rect(0.0, 0.0, r.w / k, r.h / k), w.size, w.color))
}
fn turn(v: &SpriteVisual, t: Turn) -> Result<()> {
    let c = v.Compositor()?;
    let line = c.CreateLinearEasingFunction()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    match t {
        Turn::Still => return v.SetRotationAngleInDegrees(0.0),
        Turn::On(_, from) => {
            a.InsertKeyFrame(0.0, from)?;
            a.InsertKeyFrameWithEasingFunction(1.0, from + 360.0, &line)?;
            a.SetDuration(lasting(Duration::from_secs_f32(360.0 / SPEED)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        }
        Turn::Off(_, from, even, all) => {
            let time = even + 2.0 * COAST / SPEED;
            // The same braking all the way, as a curve: it begins as fast as what was before it.
            let slower = c.CreateCubicBezierEasingFunction(Vector2 { X: 1.0 / 3.0, Y: 2.0 / 3.0 }, Vector2 { X: 2.0 / 3.0, Y: 1.0 })?;
            a.InsertKeyFrame(0.0, from)?;
            if even > 0.0 {
                a.InsertKeyFrameWithEasingFunction(even / time, from + all - COAST, &line)?;
            }
            a.InsertKeyFrameWithEasingFunction(1.0, from + all, &slower)?;
            a.SetDuration(lasting(Duration::from_secs_f32(time)))?;
        }
    }
    v.StartAnimation(h!("RotationAngleInDegrees"), &a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_ends_where_it_stood_and_never_jumps() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        for stop in [0, 90, 430, 449, 451, 700, 899, 2345] {
            let on = Turn::On(start, 0.0);
            let off = on.end(ms(stop));
            assert!((off.angle(ms(stop)) - on.angle(ms(stop))).abs() < 0.1);
            // Forwards only, never faster than before, and slower at the end.
            let mut was = off.angle(ms(stop));
            for t in (stop..stop + 2000).step_by(10) {
                let step = (off.angle(ms(t + 10)) - off.angle(ms(t)) + 360.0) % 360.0;
                assert!(step <= SPEED / 100.0 + 0.1 || step > 359.9, "{stop} {t}: {step}");
                was = off.angle(ms(t + 10));
            }
            assert!(!(0.1..=359.9).contains(&was), "{stop}: {was}");
        }
    }
}
