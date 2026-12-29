// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The row of covers in the bar: the song that plays, and in the wide widget what else could be played. A cover keeps its
//! identity as long as it is there, so when a song is over the next one really travels to its place, and the others move
//! up behind it. All of it on one spring that sets out at one moment (`Cx::now`), so it also comes to rest as one.
use crate::fold::{come, leave, Gone};
use crate::surface::{px, Cx};
use crate::ui::{cover_face, cover_mark, Cover, Drawn, Sprite, RING};
use smooth_compose::glass::{fade, go, scale};
use smooth_compose::parts::Slide;
use smooth_compose::Layer;
use smooth_core::controls::PITCH;
use smooth_core::train::moved;
use smooth_core::Rect;
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The side of what a cover lies in, whatever size it has: there is room for the ring and for growing.
const HOST: f32 = 64.0;
/// How much it grows under the pointer.
const LIFT: f32 = 1.08;
/// How small something is that comes out from behind the song that plays, or goes there.
const BEHIND: f32 = 0.8;

struct One {
    key: String,
    look: Cover,
    /// In pixels, with the room around it.
    r: Rect,
    slide: Slide,
    /// Gives way under the finger and comes towards the pointer.
    hold: ContainerVisual,
    /// Its place across is the side of the cover right now, so whatever shows the cover has the same size at any moment.
    side: Slide,
    face: Layer,
    mark: Option<Layer>,
}

pub struct Covers {
    host: ContainerVisual,
    all: Vec<One>,
    /// One that could be played, and the one that plays, which leads to the panel.
    lifted: [Option<String>; 2],
}

impl Covers {
    pub fn new(cx: &Cx, root: &ContainerVisual) -> Result<Covers> {
        let host = cx.gfx.compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&host)?;
        Ok(Covers { host, all: vec![], lifted: [None, None] })
    }

    /// `end`: how far the end of the song is from where it goes. A row that was not there before comes along behind it.
    pub fn update(&mut self, cx: &Cx, list: &[Sprite], first: bool, end: f32, gone: &mut Gone) -> Result<()> {
        let new: Vec<(&Sprite, &Cover)> = list
            .iter()
            .filter_map(|s| match &s.draw {
                Drawn::Cover(c) => Some((s, c)),
                _ => None,
            })
            .collect();
        if new.is_empty() && self.all.is_empty() {
            return Ok(());
        }
        let ride = cx.motion.room().filter(|_| !first);
        let kids = self.host.Children()?;
        let mut old = std::mem::take(&mut self.all);
        let by_place = |all: &[(usize, &str)]| {
            let mut v = vec![None; all.iter().map(|a| a.0 + 1).max().unwrap_or(0)];
            all.iter().for_each(|a| v[a.0] = Some(a.1.to_string()));
            v
        };
        let was = by_place(&old.iter().map(|o| (o.look.place, o.key.as_str())).collect::<Vec<_>>());
        let on = moved(&was, &by_place(&new.iter().map(|(s, c)| (c.place, s.key.as_str())).collect::<Vec<_>>()));
        let was_open = was.len() > 1;
        // Those that stay: how far the row is from where it goes. What is new hangs on behind it.
        let lag = new.iter().filter(|n| n.1.place > 0).find_map(|(s, _)| {
            let o = old.iter().find(|o| o.key == s.key && o.look.place > 0)?;
            Some(o.slide.at(cx.now).0 - (px(s.r, cx.scale).x - inset(cx, px(s.r, cx.scale).w)))
        });
        let pitch = PITCH * cx.scale;
        let lag = lag.unwrap_or(on.clamp(-3, 3) as f32 * pitch);
        for (s, c) in &new {
            let r = px(s.r, cx.scale);
            let (x, y) = (r.x - inset(cx, r.w), r.y - inset(cx, r.h));
            let side = r.w - 2.0 * RING * cx.scale;
            if let Some(i) = old.iter().position(|o| o.key == s.key) {
                let mut o = old.remove(i);
                if (o.look.place == 0) != (c.place == 0) {
                    // Over all the others on its way.
                    kids.Remove(&o.slide.visual)?;
                    kids.InsertAtTop(&o.slide.visual)?;
                }
                o.slide.go(x, y, ride, cx.now)?;
                o.side.go(side, 0.0, ride, cx.now)?;
                o.show(cx, c, r, gone)?;
                self.all.push(o);
                continue;
            }
            let o = One::new(cx, s, c, r)?;
            let v = &o.slide.visual;
            o.side.go(side, 0.0, None, cx.now)?;
            let taken = was.get(c.place).is_some_and(|w| w.is_some());
            // From how far away.
            let from = match c.place {
                0 => 0.0,
                _ if on > 0 => lag.max(0.0),
                _ if on == 0 && was_open && !taken => pitch,
                _ if on == 0 && !was_open => end,
                _ => 0.0,
            };
            if on < 0 && c.place == 0 {
                // The song before comes out from behind the one that played.
                kids.InsertAtBottom(v)?;
                scale(v, ride.map(|_| BEHIND), 1.0, ride, Duration::ZERO)?;
            } else {
                kids.InsertAtTop(v)?;
            }
            o.slide.go(x + if ride.is_some() { from } else { 0.0 }, y, None, cx.now)?;
            o.slide.go(x, y, ride, cx.now)?;
            if first {
            } else if on == 0 && !was_open && c.place > 0 {
                come(cx, v)?;
            } else if from > 0.0 {
                // Once it is clear of the end of the widget.
                fade(v, ride.map(|_| 0.0), 1.0, cx.motion.content_in(), cx.motion.making_room() / 3)?;
            } else if on != 0 {
                go(v, h!("Opacity"), ride.map(|_| 0.0), 1.0, ride, Duration::ZERO)?;
            } else if taken {
                // In front of the one that was there, which waits until it is covered. One of another shape never is, and goes at once.
                fade(v, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
            } else {
                come(cx, v)?;
            }
            self.all.push(o);
        }
        for o in old {
            let v = &o.slide.visual;
            let covered = new.iter().any(|n| n.1.place == o.look.place && (px(n.0.r, cx.scale).w, px(n.0.r, cx.scale).h) == (o.r.w, o.r.h));
            let Some(ride) = ride.filter(|_| on != 0) else {
                if covered && !first && !cx.motion.content_in().is_zero() {
                    let (wait, time) = (cx.motion.content_in(), cx.motion.content_out());
                    fade(v, None, 0.0, time, wait)?;
                    gone.push((self.host.clone(), v.cast()?, Instant::now() + wait + time));
                } else {
                    leave(cx, v, gone)?;
                }
                continue;
            };
            let (x, y) = o.slide.target();
            if on > 0 && (o.look.place > 0 || o.slide.at(cx.now).0 - x > pitch / 2.0) {
                // It was skipped, and the others come by here at once. Or it was still on its way over the words.
                scale(v, None, BEHIND, Some(ride), Duration::ZERO)?;
                leave(cx, v, gone)?;
                continue;
            }
            if on > 0 {
                scale(v, None, BEHIND, Some(ride), Duration::ZERO)?;
            } else {
                // Gone before it gets to the end of the widget.
                o.slide.go(x - on as f32 * pitch, y, Some(ride), cx.now)?;
                leave(cx, v, gone)?;
                continue;
            }
            go(v, h!("Opacity"), None, 0.0, Some(ride), Duration::ZERO)?;
            gone.push((self.host.clone(), v.cast()?, Instant::now() + cx.motion.making_room()));
        }
        Ok(())
    }

    /// How long the new words wait: a cover that comes across them from the right is past them by then, so it never covers
    /// what can be read. They still are there before the row has come to rest.
    pub fn passing(&self, cx: &Cx, list: &[Sprite]) -> Duration {
        let song = list.iter().find(|s| matches!(&s.draw, Drawn::Cover(c) if c.place == 0));
        let comes = song.is_some_and(|s| self.all.iter().any(|o| o.key == s.key && o.look.place > 0));
        if comes {
            cx.motion.making_room().mul_f32(0.5)
        } else {
            Duration::ZERO
        }
    }

    /// One of those that could be played is pointed at.
    pub fn over(&mut self, cx: &Cx, key: Option<&str>) -> Result<()> {
        self.lift(cx, 0, key.filter(|k| self.all.iter().any(|o| o.key == *k && o.look.place > 0)))
    }
    /// The song is pointed at, where a click opens the panel.
    pub fn song(&mut self, cx: &Cx, key: Option<&str>) -> Result<()> {
        self.lift(cx, 1, key.filter(|k| self.all.iter().any(|o| o.key == *k && o.look.place == 0)))
    }
    fn up(&self, key: &str) -> bool {
        self.lifted.iter().flatten().any(|k| k == key)
    }
    fn lift(&mut self, cx: &Cx, which: usize, key: Option<&str>) -> Result<()> {
        if self.lifted[which].as_deref() == key {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.lifted[which], key.map(String::from));
        for o in self.all.iter().filter(|o| [key, was.as_deref()].contains(&Some(o.key.as_str()))) {
            scale(&o.hold, None, if self.up(&o.key) { LIFT } else { 1.0 }, cx.motion.feedback(), Duration::ZERO)?;
        }
        Ok(())
    }
    /// A cover is pressed, or let go. Returns whether it is one.
    pub fn press(&self, cx: &Cx, key: &str, down: bool) -> Result<bool> {
        let Some(o) = self.all.iter().find(|o| o.key == key) else { return Ok(false) };
        let rest = if self.up(key) { LIFT } else { 1.0 };
        if !cx.motion.reduced {
            let (to, on): (f32, Option<Spring>) = if down { (0.93, cx.motion.feedback()) } else { (rest, cx.motion.bounce()) };
            scale(&o.hold, None, to, on, Duration::ZERO)?;
        }
        Ok(true)
    }
}

/// How far a picture of that size is from the edge of its host. Whole pixels, or it would not be sharp.
fn inset(cx: &Cx, w: f32) -> f32 {
    (((HOST * cx.scale).round() - w) / 2.0).floor()
}

impl One {
    fn new(cx: &Cx, s: &Sprite, c: &Cover, r: Rect) -> Result<One> {
        let host = (HOST * cx.scale).round();
        let (slide, side) = (Slide::new(cx.gfx)?, Slide::new(cx.gfx)?);
        let hold = cx.gfx.compositor.CreateContainerVisual()?;
        for v in [&slide.visual, &hold] {
            v.SetSize(Vector2 { X: host, Y: host })?;
            v.SetCenterPoint(Vector3 { X: host / 2.0, Y: host / 2.0, Z: 0.0 })?;
        }
        slide.visual.Children()?.InsertAtTop(&side.visual)?;
        slide.visual.Children()?.InsertAtTop(&hold)?;
        let face = layer(cx, &side, r, |p, a| cover_face(p, &cx.st.pal, c, a))?;
        hold.Children()?.InsertAtTop(&face.visual)?;
        let mut o = One { key: s.key.clone(), look: c.clone(), r, slide, hold, side, face, mark: None };
        o.marked(cx, c)?;
        Ok(o)
    }
    fn marked(&mut self, cx: &Cx, c: &Cover) -> Result<()> {
        if c.ring || c.mark.is_some() {
            let l = layer(cx, &self.side, self.r, |p, a| cover_mark(p, &cx.st.pal, c, a))?;
            self.hold.Children()?.InsertAtTop(&l.visual)?;
            self.mark = Some(l);
        }
        Ok(())
    }
    /// It looks different now, or is somewhere else.
    fn show(&mut self, cx: &Cx, c: &Cover, r: Rect, gone: &mut Gone) -> Result<()> {
        let sized = (r.w, r.h) != (self.r.w, self.r.h);
        let shaped = r.w * self.r.h != self.r.w * r.h;
        self.r = r;
        let was = std::mem::replace(&mut self.look, c.clone());
        let other = !was.same_picture(c) || was.letter != c.letter;
        let time = cx.motion.content_in();
        if other || sized || was.round != c.round || self.face.stale() {
            let l = layer(cx, &self.side, r, |p, a| cover_face(p, &cx.st.pal, c, a))?;
            self.hold.Children()?.InsertAbove(&l.visual, &self.face.visual)?;
            let old = std::mem::replace(&mut self.face, l);
            if other && !time.is_zero() {
                fade(&self.face.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
                // An icon may have been larger than the cover that comes.
                let wait = if shaped { Duration::ZERO } else { time };
                fade(&old.visual, None, 0.0, cx.motion.content_out(), wait)?;
                gone.push((self.hold.clone(), old.visual.cast()?, Instant::now() + wait + cx.motion.content_out()));
            } else {
                self.hold.Children()?.Remove(&old.visual)?;
            }
        }
        if (was.ring, was.mark) != (c.ring, c.mark) || sized && self.mark.is_some() {
            if let Some(m) = self.mark.take() {
                fade(&m.visual, None, 0.0, time, Duration::ZERO)?;
                gone.push((self.hold.clone(), m.visual.cast()?, Instant::now() + time));
            }
            self.marked(cx, c)?;
            if let Some(m) = &self.mark {
                fade(&m.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
            }
        }
        Ok(())
    }
}

fn layer(cx: &Cx, side: &Slide, r: Rect, draw: impl FnOnce(&smooth_compose::Painter, Rect)) -> Result<Layer> {
    let l = cx.gfx.layer()?;
    let k = cx.scale;
    l.paint(r.w / k, r.h / k, k, |p| draw(p, p.area().inset(RING, RING)))?;
    l.visual.SetOffset(Vector3 { X: inset(cx, r.w), Y: inset(cx, r.h), Z: 0.0 })?;
    l.visual.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
    let e = cx.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(s.Offset.X / own, s.Offset.X / own, 1)"))?;
    e.SetReferenceParameter(h!("s"), &side.visual)?;
    e.SetScalarParameter(h!("own"), r.w - 2.0 * RING * k)?;
    l.visual.StartAnimation(h!("Scale"), &e)?;
    Ok(l)
}
