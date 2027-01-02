// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar turns into a tool and back. The ground of the dock only gets another width; what lay on it fades, and is kept as it is.
//!
//! The tools for drawing are no part of that: they come out from below the picture, on a plate of their own, and go along with it.
use super::*;
use crate::dictation::line::{wave, Ink, Line as Words, ROOM};
use crate::dictation::Face;
use crate::guise::Guise;
use crate::views::dictation::{WAVE, WORDS};
use smooth_compose::letters::Letters;
use smooth_compose::voice::{Wave, SIZE};

/// What moves on the bar while somebody dictates.
pub struct Voice {
    pub words: Words,
    pub wave: Wave,
    /// The microphone is open, and we hear from it many times a second how loud it is.
    live: bool,
    over: bool,
    next: Option<Instant>,
}
impl Voice {
    pub fn new(gfx: &Rc<Gfx>, st: &State, motion: Motion, r: Rect, k: f32, now: Instant) -> Result<Voice> {
        let c = &st.pal;
        // On a light bar the light would only make it dirty.
        let ink = Ink { text: c.text, warm: if c.dark { c.primary } else { c.accent }, light: if c.dark { 1.0 } else { 0.35 } };
        let letters = Rc::new(Letters::new(gfx, crate::dictation::line::SIZE, k, ink.text, ink.warm)?);
        let mid = r.y + r.h / 2.0;
        let words = Words::new(gfx, letters, (r.x + WORDS, mid - ROOM.1 / 2.0), k, ink, motion.reduced, now)?;
        let wave = wave(gfx, (r.x + WAVE, mid - SIZE.1 / 2.0), k, ink, now)?;
        Ok(Voice { words, wave, live: false, over: false, next: None })
    }
}

fn is_below(w: &What) -> bool {
    matches!(w, What::Guise(g) if g.is_below())
}

impl Overlay {
    /// Where the bar is while it is something else, and what lies there; or where the tools of the picture lie.
    pub(super) fn guise_at(&self, st: &State, places: &[Lies]) -> Option<(What, Rect)> {
        let what = What::Guise(st.guise_on(self.m.id)?);
        let size = views::size(st, &self.gfx.shared, self.ctx, &what);
        let whole = |v: f32| (v * self.scale).round() / self.scale;
        if is_below(&what) {
            // Without a picture there is nothing to be done to one.
            let r = layout::below(st, self.ctx, st.shoot.lies?, size);
            return Some((what, Rect { x: whole(r.x), y: whole(r.y), ..r }));
        }
        let mut r = layout::guise(st, self.ctx, places, size);
        r.x = whole(r.x);
        Some((what, r))
    }
    /// The bar is something else. With the tools of a picture it is not.
    pub fn is_turned(&self) -> bool {
        self.guise.as_ref().is_some_and(|g| !is_below(&g.what))
    }
    /// Where the tools of the picture are.
    pub(super) fn tools_below(&self) -> Option<Rect> {
        self.guise.as_ref().filter(|g| is_below(&g.what)).map(|g| g.rect)
    }
    /// All of the bar down to the edge of the screen, which is easy to hit.
    pub(super) fn guise_edge(&self, st: &State, r: Rect) -> Rect {
        match st.cfg.bar.edge {
            Edge::Bottom => rect(r.x, r.y, r.w, self.ctx.h - r.y),
            Edge::Top => rect(r.x, 0.0, r.w, r.bottom()),
        }
    }
    pub(super) fn set_guise(&mut self, st: &State, motion: Motion, want: Option<(What, Rect)>, dirty: u32) -> Result<()> {
        if want.is_none() && self.guise.is_none() {
            return Ok(());
        }
        let now = Instant::now();
        let below = want.as_ref().is_some_and(|w| is_below(&w.0));
        let ctx = Ctx { night: below, ..self.ctx };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx, scale: self.scale, lens: &self.lens, now };
        let ((first, after), out) = (motion.turning_in(), motion.turning_out());
        let turns = want.is_some() && !below;
        if turns != self.is_turned() {
            let on = !turns;
            // The ground may not be as wide yet as what comes, or already narrower than what goes.
            if self.dock.is_some() && !self.ctx.docked && self.hem.is_none() {
                self.front.SetClip(&self.block.hem()?)?;
                if self.wings.is_empty() {
                    self.bars.SetClip(&self.block.hem()?)?;
                }
            }
            self.hem = Some(on.then(|| now + motion.making_room() * 2));
            fade(&self.bars, None, on as u32 as f32, if on { first } else { out }, if on { after } else { Duration::ZERO })?;
        }
        if let (Some(s), Some((what, r))) = (&mut self.guise, &want) {
            if s.what == *what {
                s.update(&cx, what, *r, dirty, motion.room())?;
                return self.voice_is(st, motion, now);
            }
        }
        self.voice = None;
        if let Some(s) = self.guise.take() {
            if is_below(&s.what) && !motion.reduced {
                go(&s.glass.root, h!("Offset.Y"), None, -(layout::BELOW * self.scale).round(), motion.room(), Duration::ZERO)?;
            }
            s.glass.dim(out)?;
            self.leaving.push((s, None));
        }
        let Some((what, r)) = want else { return Ok(()) };
        if below {
            let s = Surface::new(&cx, &self.style.like(Backdrop::Slab, 1.0), (self.m.w as f32, self.m.h as f32), &what, r, (0.5, 0.0))?;
            self.panels.Children()?.InsertAtBottom(&s.glass.root)?;
            s.glass.show()?;
            // The picture is there first, and they come out from under its edge.
            let late = motion.homing().1.mul_f32(0.6);
            fade(&s.glass.root, Some(0.0), 1.0, first, late)?;
            if !motion.reduced {
                go(&s.glass.root, h!("Offset.Y"), Some(-(layout::BELOW * self.scale).round()), 0.0, motion.room(), late)?;
            }
            self.guise = Some(s);
            return Ok(());
        }
        let edge = (0.5, if st.cfg.bar.edge == Edge::Bottom { 1.0 } else { 0.0 });
        let bare = st.cfg.bar.dock();
        let s = Surface::new(&cx, if bare { &self.bare } else { &self.style }, (self.m.w as f32, self.m.h as f32), &what, r, edge)?;
        s.glass.matter(!bare, Duration::ZERO, Duration::ZERO)?;
        self.front.Children()?.InsertAtTop(&s.glass.root)?;
        s.glass.show()?;
        if what == What::Guise(Guise::Dictate(Face::Talk)) {
            let v = Voice::new(&self.gfx, st, motion, r, self.scale, now)?;
            s.glass.content.Children()?.InsertAtTop(&v.wave.visual)?;
            s.glass.content.Children()?.InsertAtTop(&v.words.visual)?;
            self.voice = Some(v);
        }
        if !first.is_zero() {
            let mid = px(r, self.scale).center_point();
            s.glass.root.SetCenterPoint(Vector3 { X: mid.0, Y: mid.1, Z: 0.0 })?;
            fade(&s.glass.root, Some(0.0), 1.0, first, after)?;
            zoom(&s.glass.root, Some(0.97), 1.0, first + after * 2)?;
        }
        self.guise = Some(s);
        // It may be a new bar for a dictation that goes on.
        self.voice_is(st, motion, now)
    }
    pub(super) fn restyle_guise(&mut self, st: &State, motion: Motion, time: Duration) -> Result<()> {
        let bare = st.cfg.bar.dock();
        // The letters are painted in their colours. New ones come with the next look at the bar.
        if time.is_zero() || self.voice.is_some() {
            self.voice = None;
            if let Some(s) = self.guise.take() {
                s.glass.root.Parent()?.Children()?.Remove(&s.glass.root)?;
            }
        } else if let Some(s) = &mut self.guise {
            let below = is_below(&s.what);
            let cx = Cx { gfx: &self.gfx, st, motion, ctx: Ctx { night: below, ..self.ctx }, scale: self.scale, lens: &self.lens, now: Instant::now() };
            if below {
                return s.redo(&cx, &self.style.like(Backdrop::Slab, 1.0), time);
            }
            s.redo(&cx, if bare { &self.bare } else { &self.style }, time)?;
        }
        Ok(())
    }
    /// Whether anybody listens. Nothing but the voice may move the wave, and a closed microphone has none.
    fn voice_is(&mut self, st: &State, motion: Motion, now: Instant) -> Result<()> {
        let Some(v) = &mut self.voice else { return Ok(()) };
        if std::mem::replace(&mut v.live, st.voice.live) && !st.voice.live {
            v.next = Some(now);
        }
        if v.over != std::mem::replace(&mut v.over, st.voice.over) {
            fade(&v.wave.visual, None, if v.over { 0.0 } else { 1.0 }, motion.content_in(), Duration::ZERO)?;
        }
        // On a bar that was made anew they are all there at once.
        if v.words.words.text() != st.voice.text {
            v.words.say(&st.voice.text, st.voice.sure, now)?;
            v.next = Some(now);
        }
        Ok(())
    }
    pub fn voice_loud(&mut self, l: f32, now: Instant) -> Result<()> {
        let Some(v) = self.voice.as_mut().filter(|v| v.live) else { return Ok(()) };
        v.wave.loud(l, now)?;
        v.words.loud(l, true, now)
    }
    pub fn voice_words(&mut self, st: &State, now: Instant) -> Result<()> {
        let Some(v) = &mut self.voice else { return Ok(()) };
        v.words.say(&st.voice.text, st.voice.sure, now)?;
        v.next = Some(now);
        Ok(())
    }
    pub fn voice_lifts(&mut self, now: Instant) -> Result<()> {
        self.voice.as_mut().map_or(Ok(()), |v| v.words.lift(now))
    }
    fn tick_voice(&mut self, now: Instant) -> Option<Instant> {
        let v = self.voice.as_mut()?;
        if v.next.is_none_or(|t| now < t) {
            return v.next;
        }
        v.next = v.words.tick(now).ok().flatten();
        if !v.live && !(v.wave.is_still() && v.words.is_dark()) {
            // It comes to rest, and then nothing is left to be done.
            let _ = v.wave.loud(0.0, now).and_then(|()| v.words.loud(0.0, false, now));
            let soon = now + Duration::from_millis(33);
            v.next = Some(v.next.map_or(soon, |n| n.min(soon)));
        }
        v.next
    }
    /// The bar is as wide again as it was. Panels that open out of it may reach over it now.
    pub(super) fn tick_guise(&mut self, now: Instant) -> Option<Instant> {
        let voice = self.tick_voice(now);
        let Some(until) = self.hem.flatten() else { return voice };
        if now < until {
            return Some(voice.map_or(until, |v| v.min(until)));
        }
        self.hem = None;
        let _ = self.bars.SetClip(None).and_then(|_| self.front.SetClip(None));
        voice
    }
}
