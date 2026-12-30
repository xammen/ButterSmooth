//! Movements that follow points which somebody else has worked out. Sizes are physical pixels.
use crate::glass::{put, span};
use smooth_shapes::Rect;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// One number of something along these points, each as long as the others. `after`: it waits at the first one until then.
pub fn run(o: &impl Interface, name: &HSTRING, points: &[f32], time: Duration, after: Duration) -> Result<()> {
    let Some(last) = points.last() else { return Ok(()) };
    if time.is_zero() || points.len() < 2 {
        return put(o, name, *last);
    }
    let a = keys(o, points, time)?;
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.cast::<CompositionObject>()?.StartAnimation(name, &a)
}
fn keys(o: &impl Interface, points: &[f32], time: Duration) -> Result<ScalarKeyFrameAnimation> {
    let c = o.cast::<CompositionObject>()?.Compositor()?;
    let (a, even) = (c.CreateScalarKeyFrameAnimation()?, c.CreateLinearEasingFunction()?);
    for (i, v) in points.iter().enumerate() {
        a.InsertKeyFrameWithEasingFunction(i as f32 / (points.len() - 1) as f32, *v, &even)?;
    }
    a.SetDuration(span(time))?;
    Ok(a)
}

/// Where something stands: whole pixels.
pub fn place(v: &impl Interface, r: Rect) -> Result<()> {
    let v: Visual = v.cast()?;
    v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
    v.SetSize(Vector2 { X: r.w, Y: r.h })
}
