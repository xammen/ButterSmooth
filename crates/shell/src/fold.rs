// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A widget in the bar that turns into its controls: the words give way, the buttons come from beside them, all on
//! layers of their own. What moves is one number (`compose::parts::Morph`), so it turns around wherever it is.
//! In the wide music the words stay as they are, and only the wave steps aside.
use crate::surface::{px, Cx};
use crate::ui::{Key, Line, Morph as Look, Word, ASIDE, FROM, LINE};
use smooth_compose::glass::{self, fade, go as go_to, scale, zoom};
use smooth_compose::parts::{still_line, End, Frame, Morph};
use smooth_compose::Layer;
use smooth_core::controls::LESS;
use smooth_core::{rect, Rect};
use smooth_motion::{Fade, Stage};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// On their way out: from where to take them, and when.
pub type Gone = Vec<(ContainerVisual, Visual, Instant)>;

/// Something new takes the place of another: one is on its way out before the other can be read, so they never lie on
/// top of each other. Whatever changes with a song does it at the same time, the picture too.
pub fn come(cx: &Cx, v: &impl Interface) -> Result<()> {
    come_after(cx, v, Duration::ZERO)
}
/// Not before `wait` is over.
pub fn come_after(cx: &Cx, v: &impl Interface, wait: Duration) -> Result<()> {
    fade(v, Some(0.0), 1.0, cx.motion.content_in(), wait.max(cx.motion.content_out() / 4))
}
pub fn leave(cx: &Cx, v: &impl Interface, gone: &mut Gone) -> Result<()> {
    let (v, time) = (v.cast::<Visual>()?, cx.motion.content_out());
    fade(&v, None, 0.0, time, Duration::ZERO)?;
    gone.push((v.Parent()?, v, Instant::now() + time));
    Ok(())
}

struct Button {
    look: Key,
    host: ContainerVisual,
    face: Layer,
}

struct Track {
    host: ContainerVisual,
    /// All of it, what is done, and the knob to take it by.
    frames: [Frame; 3],
    look: Line,
    near: bool,
}

/// A line of text or a glyph, and how much of it can be seen.
struct Said {
    word: Word,
    layer: Layer,
    fade: Fade,
}
/// How far words come from when they are about the thing beside the one before.
const NUDGE: f32 = 4.0;
/// And how far a line of the song goes up.
const RISE: f32 = 4.0;

pub struct Fold {
    morph: Morph,
    /// What gives way. The wave and passing titles are in here too.
    pub rest: ContainerVisual,
    words: Vec<Said>,
    about: Option<usize>,
    /// By then the words that are on their way out cannot be read any more.
    clear: Instant,
    on: bool,
    /// Whether the words stay. Not known before the first time.
    stays: Option<bool>,
    /// The button that is pointed at.
    lit: Option<String>,
    area: (f32, f32),
    /// Made when they are wanted for the first time.
    buttons: Vec<Button>,
    track: Option<Track>,
}

impl Fold {
    pub fn new(cx: &Cx, root: &ContainerVisual, look: &Look) -> Result<Fold> {
        let c = &cx.gfx.compositor;
        let rest = c.CreateContainerVisual()?;
        let morph = Morph::new(cx.gfx, look.on)?;
        root.Children()?.InsertAtTop(&rest)?;
        Ok(Fold { morph, rest, words: vec![], about: look.about, clear: Instant::now(), on: look.on, stays: None, lit: None, area: (0.0, 0.0), buttons: vec![], track: None })
    }
    pub fn remove(self, root: &ContainerVisual) {
        let hosts = self.buttons.iter().map(|b| &b.host).chain(self.track.as_ref().map(|t| &t.host)).chain([&self.rest]);
        for v in hosts {
            let _ = root.Children().and_then(|c| c.Remove(v));
        }
    }

    /// `area`: the page in units of the interface, and `wave` where that is in it at rest. `wait`: what is new shows only after that. `rest`: there are other words
    /// that go, which are not among these. Returns when new words show.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, end: &End, wave: Rect, root: &ContainerVisual, area: (f32, f32), look: &Look, wait: Duration, rest: bool, gone: &mut Gone) -> Result<Duration> {
        let k = cx.scale;
        let was = std::mem::replace(&mut self.area, area);
        let (first, resized) = (was == (0.0, 0.0), was != area);
        let was_on = std::mem::replace(&mut self.on, look.on);
        if self.stays.replace(look.aside.is_some()) != Some(look.aside.is_some()) {
            if look.aside.is_some() {
                self.morph.stays(&self.rest)?;
                self.morph.steps_aside(&end.aside, Stage::ASIDE, LESS, px(wave, k).h / 2.0)?;
            } else {
                self.morph.goes(&self.rest, Stage::GOING, ((ASIDE * k).round(), 0.0))?;
                self.morph.stays(&end.aside)?;
            }
        }
        if let Some(to) = look.aside {
            // Another player has other buttons, and more or fewer of them.
            self.morph.far(px(to, k).x - px(wave, k).x, cx.motion.room().filter(|_| !first))?;
        }
        let wait = self.words(cx, end, look, first, wait, rest, gone)?;
        // Another size of the widget has others, and another player too. Those that cannot be used any more may stay until they are gone.
        let others = !self.buttons.iter().map(|b| b.look.name).eq(look.keys.iter().map(|k| k.name));
        let swap = others && look.on && was_on && !self.buttons.is_empty();
        if others && look.on {
            for b in self.buttons.drain(..) {
                if swap {
                    leave(cx, &b.face.visual, gone)?;
                    gone.push((root.clone(), b.host.cast()?, Instant::now() + cx.motion.content_out()));
                } else {
                    root.Children()?.Remove(&b.host)?;
                }
            }
        }
        if look.on && self.buttons.is_empty() {
            for (i, key) in look.keys.iter().enumerate() {
                let host = cx.gfx.compositor.CreateContainerVisual()?;
                let at = px(key.r, k);
                self.morph.comes(&host, look.stage(i), (at.x, at.y), ((FROM * k).round(), 0.0))?;
                root.Children()?.InsertAtTop(&host)?;
                let face = face(cx, key)?;
                host.Children()?.InsertAtTop(&face.visual)?;
                let light = look.light(self.lit.as_deref() == Some(key.name));
                if swap {
                    fade(&face.visual, Some(0.0), light, cx.motion.content_in(), cx.motion.content_out() / 4)?;
                } else {
                    fade(&face.visual, None, light, Duration::ZERO, Duration::ZERO)?;
                }
                self.buttons.push(Button { look: *key, host, face });
            }
        }
        // On their way out they stay as they were: the widget may already have another width.
        for (i, (b, key)) in self.buttons.iter_mut().zip(&look.keys).enumerate() {
            if b.look == *key || !look.on {
                continue;
            }
            let (glyph, moved) = (b.look.glyph != key.glyph, b.look.r != key.r);
            b.look = *key;
            if moved {
                let at = px(key.r, k);
                self.morph.comes(&b.host, look.stage(i), (at.x, at.y), ((FROM * k).round(), 0.0))?;
            }
            let new = face(cx, key)?;
            b.host.Children()?.InsertAtTop(&new.visual)?;
            let old = std::mem::replace(&mut b.face, new);
            let time = if was_on { cx.motion.content_in() } else { Duration::ZERO };
            // One sign shrinks away while the other grows in its place; another colour only fades.
            fade(&b.face.visual, Some(0.0), look.light(self.lit.as_deref() == Some(key.name)), time, Duration::ZERO)?;
            if glyph && !time.is_zero() {
                scale(&b.face.visual, Some(0.5), 1.0, cx.motion.bounce(), Duration::ZERO)?;
                zoom(&old.visual, None, 0.5, time)?;
            }
            fade(&old.visual, None, 0.0, time, Duration::ZERO)?;
            gone.push((b.host.clone(), old.visual.cast()?, Instant::now() + time));
        }
        if let Some(old) = self.track.take_if(|t| look.on && (resized || look.line.is_none_or(|l| l.r != t.look.r))) {
            root.Children()?.Remove(&old.host)?;
        }
        if let Some(line) = look.line.filter(|_| look.on && self.track.is_none()) {
            self.track = Some(Track::new(cx, root, &self.morph, area, look.keys.len(), line)?);
        }
        if let Some((t, line)) = self.track.as_mut().zip(look.line).filter(|_| look.on) {
            if (t.look.fill, t.look.track) != (line.fill, line.track) {
                for (f, c) in t.frames.iter().zip([line.track, line.fill, line.fill]) {
                    f.color(c, cx.motion.content_in())?;
                }
            }
            if t.look != line {
                t.look = line;
                t.place(cx)?;
            }
        }
        self.morph.go(look.on, cx.motion.morph())?;
        Ok(wait)
    }

    /// What can be read, and which line of the song that is.
    #[cfg(test)]
    pub fn says(&self) -> impl Iterator<Item = (&str, Option<usize>)> {
        self.words.iter().map(|w| (w.word.text.as_str(), w.word.verse))
    }
    /// The song goes on by a line, and nothing else has changed.
    pub fn say(&mut self, cx: &Cx, end: &End, look: &Look, gone: &mut Gone) -> Result<()> {
        self.words(cx, end, look, false, Duration::ZERO, false, gone).map(|_| ())
    }
    /// Bring the words to what they are to say. Returns when new ones show.
    #[allow(clippy::too_many_arguments)]
    fn words(&mut self, cx: &Cx, end: &End, look: &Look, first: bool, wait: Duration, rest: bool, gone: &mut Gone) -> Result<Duration> {
        let k = cx.scale;
        // A line that says the same in the same place stays as it is.
        let (stay, go) = std::mem::take(&mut self.words).into_iter().partition(|w| look.words.contains(&w.word));
        self.words = stay;
        let about = std::mem::replace(&mut self.about, look.about);
        let mut wait = wait;
        // Pointing at one thing after the other goes on quicker than any fade. So what can hardly be seen yet goes at once, and
        // the new words wait only for as much as there still is to read: however many there are on the way, it is one change.
        let quick = about.is_some() || look.about.is_some();
        // Another line of the song: the one before goes up and the next comes from below, as on a page that is read.
        let sung = !quick && (look.words.iter().any(|w| w.verse.is_some()) || go.iter().any(|w: &Said| w.word.verse.is_some()));
        if quick {
            let seen = go.iter().map(|w: &Said| w.fade.at(cx.now)).fold(rest as u8 as f32, f32::max);
            for w in go {
                let (v, at) = (&w.layer.visual, w.fade.at(cx.now));
                if at < 0.1 {
                    self.rest.Children()?.Remove(v)?;
                } else {
                    let time = cx.motion.word_out();
                    fade(v, None, 0.0, time, Duration::ZERO)?;
                    gone.push((self.rest.clone(), v.cast()?, Instant::now() + time));
                }
            }
            self.clear = self.clear.max(cx.now + cx.motion.word_gap().mul_f32(seen));
            wait = wait.max(self.clear.saturating_duration_since(cx.now));
        } else {
            for w in go {
                let v = &w.layer.visual;
                if sung {
                    let time = cx.motion.verse_out();
                    fade(v, None, 0.0, time, Duration::ZERO)?;
                    go_to(v, h!("Offset.Y"), None, (w.word.r.y * k).round() - (RISE * k).round(), cx.motion.line(), Duration::ZERO)?;
                    gone.push((self.rest.clone(), v.cast()?, Instant::now() + time));
                } else {
                    leave(cx, v, gone)?;
                }
            }
        }
        // In the direction the pointer goes.
        let nudge = match (about, look.about) {
            (Some(a), Some(b)) if a != b => (NUDGE * k).round() * if a < b { -1.0 } else { 1.0 },
            _ => 0.0,
        };
        for w in &look.words {
            if !self.words.iter().any(|o| o.word == *w) {
                let layer = still_line(cx.gfx, end, w.r, w.clear, k, &w.text, w.style)?;
                let v = &layer.visual;
                self.rest.Children()?.InsertAtTop(v)?;
                let mut fade = Fade::still(1.0);
                if quick && !first {
                    fade = Fade::new(cx.now, 0.0, 1.0, wait, cx.motion.word_in());
                    glass::fade(v, Some(0.0), 1.0, fade.time, wait)?;
                    if nudge != 0.0 {
                        let x = v.Offset()?.X;
                        go_to(v, h!("Offset.X"), cx.motion.ring().map(|_| x + nudge), x, cx.motion.ring(), wait)?;
                    }
                } else if !first && sung {
                    let wait = wait.max(cx.motion.verse_out() / 2);
                    glass::fade(v, Some(0.0), 1.0, cx.motion.verse_in(), wait)?;
                    let y = v.Offset()?.Y;
                    go_to(v, h!("Offset.Y"), cx.motion.line().map(|_| y + (RISE * k).round()), y, cx.motion.line(), wait)?;
                } else if !first {
                    come_after(cx, v, wait)?;
                }
                self.words.push(Said { word: w.clone(), layer, fade });
            }
        }
        Ok(wait)
    }

    /// The face of a button, which gives way when it is pressed.
    pub fn face(&self, name: &str) -> Option<&Layer> {
        self.buttons.iter().find(|b| b.look.name == name).map(|b| &b.face)
    }
    /// This button is pointed at, or none. Where nothing lights up behind it, the sign itself does.
    pub fn light(&mut self, cx: &Cx, look: &Look, name: Option<&str>) -> Result<()> {
        if self.lit.as_deref() == name {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.lit, name.map(String::from));
        for b in &self.buttons {
            let on = Some(b.look.name) == name;
            if on || was.as_deref() == Some(b.look.name) {
                fade(&b.face.visual, None, look.light(on), cx.motion.content_in().mul_f32(0.6), Duration::ZERO)?;
            }
        }
        Ok(())
    }
    pub fn progress(&mut self, cx: &Cx, v: f32) -> Result<()> {
        match &mut self.track {
            Some(t) if t.look.value != v => {
                t.look.value = v;
                t.place(cx)
            }
            _ => Ok(()),
        }
    }
    /// The timeline is under the pointer, or no longer.
    pub fn near(&mut self, cx: &Cx, on: bool) -> Result<()> {
        match &mut self.track {
            Some(t) if t.near != on => {
                t.near = on;
                t.place(cx)
            }
            _ => Ok(()),
        }
    }
}

fn face(cx: &Cx, key: &Key) -> Result<Layer> {
    let l = cx.gfx.layer()?;
    l.paint(key.r.w, key.r.h, cx.scale, |p| key.draw(p, p.area(), key.color))?;
    let s = l.visual.Size()?;
    l.visual.SetCenterPoint(Vector3 { X: s.X / 2.0, Y: s.Y / 2.0, Z: 0.0 })?;
    Ok(l)
}

impl Track {
    fn new(cx: &Cx, root: &ContainerVisual, morph: &Morph, area: (f32, f32), after: usize, line: Line) -> Result<Track> {
        let k = cx.scale;
        let host = cx.gfx.compositor.CreateContainerVisual()?;
        host.SetSize(Vector2 { X: area.0 * k, Y: area.1 * k })?;
        let stage = Stage::coming(after);
        morph.comes(&host, stage, (0.0, 0.0), (0.0, 0.0))?;
        morph.unrolls(&host, stage, px(line.r, k).x)?;
        root.Children()?.InsertAtTop(&host)?;
        let frame = |c| Frame::new(cx.gfx, 0.0, c);
        let frames = [frame(line.track)?, frame(line.fill)?, frame(line.fill)?];
        for f in &frames {
            host.Children()?.InsertAtTop(&f.visual)?;
        }
        let t = Track { host, frames, look: line, near: false };
        t.place(cx)?;
        Ok(t)
    }
    fn place(&self, cx: &Cx) -> Result<()> {
        let k = cx.scale;
        let thick = if self.near { LINE.1 } else { LINE.0 };
        let [all, done] = self.look.parts(thick);
        let all = px(all, k);
        // Not rounded along the line, or it would creep in jerks.
        let done = rect(all.x, all.y, (done.w * k).min(all.w), all.h);
        let spring = |f: &Frame, r: Rect| cx.motion.feedback().filter(|_| f.at().is_some_and(|a| a.h != r.h || (a.right() - r.right()).abs() > 2.0 * k));
        for (f, r) in self.frames.iter().zip([all, done]) {
            f.go(r, r.h / 2.0, spring(f, r), Duration::ZERO)?;
        }
        let knob = &self.frames[2];
        if self.near {
            let d = (9.0 * k).round();
            let r = rect((done.right() - d / 2.0).clamp(all.x, all.right() - d), all.cy() - d / 2.0, d, d);
            knob.go(r, d / 2.0, spring(knob, r), cx.motion.content_out())
        } else {
            knob.hide(cx.motion.content_out())
        }
    }
}
