// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The people in a call: round pictures that come, go and make room for each other, and the ring around whoever speaks.
//! Somebody begins or stops speaking many times a second, so for that nothing is painted: the ring is there all the time, and
//! only its light changes.
use crate::fold::{leave, Gone};
use crate::surface::{px, Cx};
use crate::ui::{g, letter, Face, Ui};
use smooth_compose::glass::{fade, go, scale};
use smooth_compose::parts::Slide;
use smooth_compose::pieces::Veil;
use smooth_compose::{Align, Layer, Painter};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// What sets a picture off from the one it lies on. The ring takes its place.
pub const RIM: f32 = 2.0;
/// Room for the ring around a picture in a list.
const GAP: f32 = 1.0;
/// Soft: words have pauses, and a light that follows each of them only flickers.
const LIGHTS: Duration = Duration::from_millis(120);
const FADES: Duration = Duration::from_millis(320);

/// The green Discord has for this.
fn speech(c: &Palette) -> Color {
    rgb(if c.dark { 0x23a55a } else { 0x1f9950 })
}

/// The picture itself, in `r`.
pub fn portrait(p: &Painter, c: &Palette, f: &Face, r: Rect) {
    let much = if f.quiet.is_some() { 0.5 } else { 1.0 };
    match &f.pic {
        Some(b) if f.app => p.image_fit(b, r, 1.0),
        None if f.app => letter(p, c, &f.letter, r),
        Some(b) => p.image(b, r, r.h / 2.0, much),
        None => {
            p.fill(r, r.h / 2.0, c.track);
            p.text(&f.letter, r, Ui::style(r.h * 0.46, 600, if f.quiet.is_some() { c.faint } else { c.text }, Align::Center));
        }
    }
}
/// One that lies on others: its ground, the picture, and a sign if they cannot be heard.
pub fn loose(p: &Painter, c: &Palette, f: &Face, r: Rect) {
    let all = r.inset(-RIM, -RIM);
    // Apps stand next to each other, so there is nothing to keep apart.
    if !f.app {
        p.fill(all, all.h / 2.0, c.solid);
    }
    portrait(p, c, f, r);
    if let Some(sign) = f.quiet {
        let (x, y) = (r.right() - 4.0, r.bottom() - 4.0);
        p.circle(x, y, 6.5, c.solid);
        if sign == g::MIC {
            // The sign itself is too fine to be read at this size.
            p.fill(rect(x - 1.7, y - 4.2, 3.4, 6.0), 1.7, c.bad);
            p.fill(rect(x - 0.6, y + 1.5, 1.2, 2.7), 0.0, c.bad);
            p.line((x - 4.2, y - 3.6), (x + 3.6, y + 4.2), 2.6, c.solid);
            p.line((x - 3.6, y - 3.6), (x + 3.6, y + 3.6), 1.2, c.bad);
        } else {
            p.icon(sign, rect(x - 6.0, y - 6.0, 12.0, 12.0), 9.0, c.bad);
        }
    }
}
pub fn ring(p: &Painter, c: &Palette, f: &Face, r: Rect) {
    let all = around(f, r);
    p.stroke(all.inset(RIM / 2.0, RIM / 2.0), all.h / 2.0 - RIM / 2.0, RIM, speech(c));
}
/// The outer edge of the ring.
fn around(f: &Face, r: Rect) -> Rect {
    let out = RIM + if f.loose { 0.0 } else { GAP };
    r.inset(-out, -out)
}

struct One {
    face: Face,
    slide: Slide,
    pic: Option<Layer>,
    ring: Layer,
    dark: bool,
    speaks: bool,
}
#[derive(Default)]
pub struct Faces {
    all: Vec<One>,
    /// On their way out, where they were.
    parting: Vec<(Slide, Instant)>,
}
impl Faces {
    /// Bring them to what the page says now. `by`: how much further on the page they are as long as nothing moves. `on`: how it
    /// is about to move. `first`: the page has only now appeared, and they with it. `edges`: where the list they lie in fades.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, list: &[Face], by: (f32, f32), on: Option<Spring>, now: Instant, first: bool, edges: Option<&Veil>, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let kids = host.Children()?;
        let mut old = std::mem::take(&mut self.all);
        for f in list {
            let r = px(f.r, k);
            let was = old.iter().position(|o| o.face.id == f.id && o.face.loose == f.loose).map(|i| old.remove(i));
            let fresh = was.is_none();
            let mut one = match was {
                Some(o) => o,
                None => {
                    let o = One { face: f.clone(), slide: Slide::new(cx.gfx)?, pic: None, ring: cx.gfx.layer()?, dark: cx.st.pal.dark, speaks: false };
                    o.ring.visual.SetOpacity(0.0)?;
                    o.slide.visual.Children()?.InsertAtTop(&o.ring.visual)?;
                    o.slide.visual.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
                    match self.all.last() {
                        Some(before) => kids.InsertBelow(&o.slide.visual, &before.slide.visual)?,
                        None => kids.InsertAtTop(&o.slide.visual)?,
                    }
                    o
                }
            };
            let other = fresh || one.dark != cx.st.pal.dark || one.face.r.w != f.r.w;
            if other || one.ring.stale() {
                paint(cx, &one.ring, f, around(f, f.r), ring)?;
                if let Some(v) = edges {
                    v.over_on(&one.ring, (around(f, f.r).y * k).round() - r.y, &one.slide.visual.cast()?)?;
                }
            }
            if f.loose && (other || !one.face.looks_like(f) || one.pic.as_ref().is_none_or(Layer::stale)) {
                let l = cx.gfx.layer()?;
                paint(cx, &l, f, f.r.inset(-RIM, -RIM), loose)?;
                one.slide.visual.Children()?.InsertBelow(&l.visual, &one.ring.visual)?;
                // The new one comes to light over the old one: both are on the same ground.
                if let Some(o) = one.pic.replace(l) {
                    let time = cx.motion.content_in();
                    fade(&one.pic.as_ref().unwrap().visual, Some(0.0), 1.0, time, Duration::ZERO)?;
                    gone.push((one.slide.visual.clone(), o.visual.cast()?, Instant::now() + time));
                }
            }
            if fresh {
                one.slide.go(r.x, r.y, None, now)?;
                if !first && f.loose {
                    let v = &one.slide.visual;
                    go(v, h!("Opacity"), on.map(|_| 0.0), 1.0, on, Duration::ZERO)?;
                    scale(v, on.map(|_| 0.0), 1.0, on, Duration::ZERO)?;
                }
            }
            one.slide.ride((r.x, r.y), by, on, now)?;
            (one.face, one.dark) = (f.clone(), cx.st.pal.dark);
            self.all.push(one);
        }
        self.parting.retain(|p| p.1 > now);
        for (s, _) in &self.parting {
            s.ride(s.target(), by, on, now)?;
        }
        for o in old {
            let v = &o.slide.visual;
            if o.face.app {
                // The icons of a question go where they are, together with its words.
                let (x, y) = o.slide.target();
                o.slide.ride((x + by.0, y + by.1), by, None, now)?;
                leave(cx, v, gone)?;
                continue;
            }
            o.slide.ride(o.slide.target(), by, on, now)?;
            go(v, h!("Opacity"), None, 0.0, on, Duration::ZERO)?;
            if o.face.loose {
                scale(v, None, 0.0, on, Duration::ZERO)?;
            }
            let until = now + if on.is_some() { cx.motion.making_room() } else { Duration::ZERO };
            gone.push((host.clone(), v.cast()?, until));
            self.parting.push((o.slide, until));
        }
        self.speaks(cx)
    }
    /// Somebody has begun to speak, or stopped.
    pub fn speaks(&mut self, cx: &Cx) -> Result<()> {
        for o in &mut self.all {
            let on = o.face.quiet.is_none() && cx.st.company.speaking.contains(&o.face.id);
            if std::mem::replace(&mut o.speaks, on) != on {
                fade(&o.ring.visual, None, on as u8 as f32, if on { LIGHTS } else { FADES }, Duration::ZERO)?;
            }
        }
        Ok(())
    }
}

/// `at`: what of the page is painted, on a layer in the slide of this face.
fn paint(cx: &Cx, l: &Layer, f: &Face, at: Rect, draw: fn(&Painter, &Palette, &Face, Rect)) -> Result<()> {
    let k = cx.scale;
    let (to, from) = (px(at, k), px(f.r, k));
    l.paint(to.w / k, to.h / k, k, |p| draw(p, &cx.st.pal, f, rect((from.x - to.x) / k, (from.y - to.y) / k, from.w / k, from.h / k)))?;
    l.visual.SetOffset(Vector3 { X: to.x - from.x, Y: to.y - from.y, Z: 0.0 })
}
