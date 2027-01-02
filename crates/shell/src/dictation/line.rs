// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The words of a dictation on the screen. `smooth_core::dictation::letters` knows how every letter goes; here each becomes a picture of
//! its own that the compositor moves along that way. We only work when the text changes, a few times a second, and never for a picture of
//! the screen.
use smooth_compose::glass::{put, run};
use smooth_compose::letters::{Letter, Letters, Look};
use smooth_compose::voice::{evenly, window, Follows, Wave};
use smooth_compose::Gfx;
use smooth_core::color::Color;
use smooth_core::dictation::letters::{News, Words, GLOW, PLACE, SCROLL};
use smooth_core::rect;
use smooth_motion::{Animated, Spring};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub const SIZE: f32 = 14.5;
/// How much room the words have, and how much of it before they begin and where they fade.
pub const ROOM: (f32, f32) = (352.0, 46.0);
const LEFT: f32 = 16.0;
const FADES: f32 = 24.0;
const SEEN: f32 = 322.0;
/// The line stands in the middle of this.
const HIGH: f32 = 45.0;
/// The light at the end of the text: how large, and how far left of the end it begins.
const LIGHT: (f32, f32, f32) = (84.0, 46.0, 46.0);
/// Two looks of a letter are so far apart. Between them it goes straight, which nobody can tell from the curve.
const STEP: f64 = 0.016;

/// What it is painted in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub text: Color,
    /// What was corrected, the wave and the light.
    pub warm: Color,
    /// How strong the light is, 1 on a dark ground.
    pub light: f32,
}

struct Live {
    letter: Letter,
    x: Animated,
    /// When all but its place is done, so that it can rest.
    until: Option<f64>,
}

pub struct Line {
    pub visual: SpriteVisual,
    /// It moves all of them to the left.
    lay: ContainerVisual,
    row: ContainerVisual,
    pub words: Words,
    letters: Rc<Letters>,
    live: HashMap<u64, Live>,
    scroll: Animated,
    glow: SpriteVisual,
    glows: (Animated, Follows),
    gfx: Rc<Gfx>,
    scale: f32,
    still: bool,
    began: Instant,
}

impl Line {
    /// `at`: where the room for the words begins. `still`: nothing moves, there is only light.
    pub fn new(gfx: &Rc<Gfx>, letters: Rc<Letters>, at: (f32, f32), scale: f32, ink: Ink, still: bool, now: Instant) -> Result<Line> {
        let (c, k) = (&gfx.compositor, scale);
        let (inside, lay, row) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        lay.SetOffset(Vector3 { X: (LEFT * k).round(), Y: 0.0, Z: 0.0 })?;
        inside.Children()?.InsertAtTop(&lay)?;
        let light = gfx.layer()?;
        let side = LIGHT.0;
        light.paint(side, side, k, |p| {
            let stops = [(0.0, 0.169), (0.3, 0.122), (0.62, 0.051), (0.84, 0.012), (1.0, 0.0)].map(|(at, a)| (at, ink.warm.alpha(a * ink.light)));
            p.glow(side / 2.0, side / 2.0, side / 2.0, &stops);
        })?;
        light.stretch()?;
        let glow = light.visual.clone();
        glow.SetSize(Vector2 { X: LIGHT.0 * k, Y: LIGHT.1 * k })?;
        glow.SetOffset(Vector3 { X: -LIGHT.2 * k, Y: 0.0, Z: 0.0 })?;
        glow.SetOpacity(0.0)?;
        lay.Children()?.InsertAtTop(&glow)?;
        lay.Children()?.InsertAtTop(&row)?;
        let r = rect((at.0 * k).round(), (at.1 * k).round(), (ROOM.0 * k).round(), (ROOM.1 * k).round());
        let rest = (LEFT * k).round();
        let visual = window(gfx, &inside, &lay, r, FADES * k, &format!("Clamp(({rest} - s.Offset.X) * 1.4, {}, {})", 14.0 * k, 30.0 * k))?;
        Ok(Line {
            visual,
            lay,
            row,
            words: Words::new(SEEN),
            letters,
            live: HashMap::new(),
            scroll: Animated::new(rest),
            glow,
            glows: (Animated::new(-LIGHT.2 * k), Follows::new(7.0, now)),
            gfx: gfx.clone(),
            scale,
            still,
            began: now,
        })
    }
    fn time(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.began).as_secs_f64()
    }
    /// The text is this now.
    pub fn say(&mut self, text: &str, sure: usize, now: Instant) -> Result<()> {
        let t = self.time(now);
        let shared = &self.gfx.shared;
        let news = self.words.say(t, text, sure, &|s| shared.edges(s, SIZE, 400));
        self.follow(&news, now)?;
        let k = self.scale;
        let on = |quick: f32| (!self.still).then_some(Spring::new(quick, 1.0));
        let to = ((LEFT + self.words.scroll.to) * k).round();
        if to != self.scroll.target() {
            run(&self.gfx.compositor, &self.lay.cast()?, h!("Offset.X"), &mut self.scroll, to, on(SCROLL), now)?;
        }
        let to = (self.words.end - LIGHT.2) * k;
        if to != self.glows.0.target() {
            run(&self.gfx.compositor, &self.glow.cast()?, h!("Offset.X"), &mut self.glows.0, to, on(GLOW), now)?;
        }
        Ok(())
    }
    /// All letters lift off. The text is on its way to where it was meant for.
    pub fn lift(&mut self, now: Instant) -> Result<()> {
        let news = self.words.lift(self.time(now));
        self.follow(&news, now)
    }
    fn follow(&mut self, news: &[News], now: Instant) -> Result<()> {
        let t = self.time(now);
        for n in news {
            match *n {
                News::Born(id) => {
                    let Some(l) = self.words.letter(id).filter(|l| !l.c.is_whitespace()) else { continue };
                    let letter = self.letters.letter(l.c, l.place.to, HIGH, l.mends)?;
                    self.row.Children()?.InsertAtTop(&letter.visual)?;
                    let x = letter.left(l.place.to);
                    put(&letter.visual, h!("Offset.X"), x)?;
                    self.live.insert(id, Live { letter, x: Animated::new(x), until: None });
                    self.play(id, t)?;
                }
                News::Moves(id) => {
                    let (Some(l), Some(v)) = (self.words.letter(id), self.live.get_mut(&id)) else { continue };
                    // Without movement, what melts goes out where it stood.
                    if self.still && l.goes() {
                        continue;
                    }
                    let to = v.letter.left(l.place.to);
                    let on = (!self.still).then_some(Spring::new(PLACE, 1.0));
                    run(&self.gfx.compositor, &v.letter.visual.cast()?, h!("Offset.X"), &mut v.x, to, on, now)?;
                }
                News::Turns(id) => self.play(id, t)?,
                News::Gone(id) => {
                    if let Some(v) = self.live.remove(&id) {
                        self.row.Children()?.Remove(&v.letter.visual)?;
                    }
                }
            }
        }
        Ok(())
    }
    /// Its whole way from now on, all at once.
    fn play(&mut self, id: u64, t: f64) -> Result<()> {
        let (Some(l), Some(v)) = (self.words.letter(id), self.live.get_mut(&id)) else { return Ok(()) };
        let end = l.busy().1.max(t + STEP);
        let n = ((end - t) / STEP).ceil() as usize;
        let looks: Vec<Look> = (0..=n)
            .map(|i| {
                let a = l.look(t + (end - t) * i as f64 / n as f64, self.still);
                Look { y: a.y, alpha: a.alpha, blur: a.blur, scale: a.scale, warm: a.warm }
            })
            .collect();
        v.until = Some(end);
        v.letter.play(&looks, Duration::from_secs_f64(end - t))
    }
    pub fn loud(&mut self, level: f32, on: bool, now: Instant) -> Result<()> {
        let to = if on && !self.still { 0.45 + 0.55 * level } else { 0.0 };
        let was = self.glows.1.at();
        let (at, time) = self.glows.1.step(to, now);
        if at != was {
            evenly(&self.glow, h!("Opacity"), at, time)?;
        }
        Ok(())
    }
    /// The light at the end has gone out.
    pub fn is_dark(&self) -> bool {
        self.glows.1.at() == 0.0
    }
    /// Take away what has melted, and let rest what is done. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Result<Option<Instant>> {
        // The screen is a little behind, see `glass::LATE`.
        let t = self.time(now) - 0.05;
        let gone = self.words.tidy(t);
        self.follow(&gone, now)?;
        let mut next = f64::MAX;
        for v in self.live.values_mut() {
            match v.until {
                Some(u) if u <= t => {
                    v.until = None;
                    v.letter.rest()?;
                }
                Some(u) => next = next.min(u),
                None => {}
            }
        }
        // Several at once: nobody sees when it happens.
        Ok((next < f64::MAX).then(|| self.began + Duration::from_secs_f64(next + 0.2)))
    }
    #[cfg(test)]
    pub fn pieces(&self) -> usize {
        self.live.len()
    }
}

/// The wave beside it, at `at`.
pub fn wave(gfx: &Gfx, at: (f32, f32), scale: f32, ink: Ink, now: Instant) -> Result<Wave> {
    Wave::new(gfx, at, scale, ink.warm, now)
}
