// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Both ends of a call on one line: its left half swings while we speak, its right half while the others do, and in silence it lies
//! still. The page is not painted for that. The compositor moves the line (`compose/swing.rs`), and hears of another level now and then.
use crate::fold::Gone;
use crate::surface::{px, Cx};
use smooth_compose::parts::Slide;
use smooth_compose::swing::Half;
use smooth_compose::Painter;
use smooth_core::color::Color;
use smooth_core::line::LOUD;
use smooth_core::Rect;
use smooth_motion::Spring;
use std::time::Instant;
use windows::core::*;
use windows::UI::Composition::*;

/// The line on a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swing {
    pub r: Rect,
    /// Which ends can be heard: we, the others. One that is switched off lies still and is dim, whatever is measured.
    pub on: [bool; 2],
    /// Both ends, what is off, and the middle.
    pub colors: [Color; 4],
}
impl Swing {
    fn level(&self, end: usize, levels: [u8; 2]) -> f32 {
        if self.on[end] {
            levels[end].min(LOUD) as f32 / LOUD as f32
        } else {
            0.0
        }
    }
    /// Without movement the light says who speaks.
    fn colors(&self, end: usize, level: f32, still: bool) -> [Color; 2] {
        let [_, _, off, middle] = self.colors;
        [if self.on[end] && (level > 0.0 || !still) { self.colors[end] } else { off }, middle]
    }
    /// For pictures.
    pub fn draw(&self, p: &Painter, levels: [u8; 2]) {
        p.swing(self.r, [0, 1].map(|i| self.level(i, levels)), [0, 1].map(|i| self.colors(i, 0.0, false)));
    }
}

struct Line {
    is: Swing,
    slide: Slide,
    halves: [Half; 2],
    colors: [[Color; 2]; 2],
    /// From then on nothing has to move any more.
    still: [Option<Instant>; 2],
}
#[derive(Default)]
pub struct Swings(Option<Line>);
impl Swings {
    /// Bring it to what the page says now. The rest is as with `Faces::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, new: Option<Swing>, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let old = self.0.take();
        let Some(s) = new else {
            if let Some(o) = old {
                gone.push((host.clone(), o.slide.visual.cast()?, now));
            }
            return Ok(());
        };
        let r = px(s.r, cx.scale);
        self.0 = Some(match old {
            Some(mut o) if (o.is.r.w, o.is.r.h) == (s.r.w, s.r.h) => {
                o.slide.ride((r.x, r.y), by, on, now)?;
                o.is = s;
                o
            }
            old => {
                if let Some(o) = old {
                    gone.push((host.clone(), o.slide.visual.cast()?, now));
                }
                let slide = Slide::new(cx.gfx)?;
                let left = (r.w / 2.0).round();
                let colors = [0, 1].map(|i| s.colors(i, 0.0, cx.motion.reduced));
                let halves = [Half::new(cx.gfx, (left, r.h), cx.scale, false, colors[0])?, Half::new(cx.gfx, (r.w - left, r.h), cx.scale, true, colors[1])?];
                halves[1].visual.SetOffset(windows_numerics::Vector3 { X: left, Y: 0.0, Z: 0.0 })?;
                for h in &halves {
                    slide.visual.Children()?.InsertAtTop(&h.visual)?;
                }
                host.Children()?.InsertAtTop(&slide.visual)?;
                slide.go(r.x, r.y, None, now)?;
                Line { is: s, slide, halves, colors, still: [None; 2] }
            }
        });
        self.hears(cx)
    }
    /// Another level.
    pub fn hears(&mut self, cx: &Cx) -> Result<()> {
        let Some(l) = &mut self.0 else { return Ok(()) };
        let (now, still) = (Instant::now(), cx.motion.reduced);
        for (i, h) in l.halves.iter().enumerate() {
            let level = l.is.level(i, cx.st.levels);
            let colors = l.is.colors(i, level, still);
            if std::mem::replace(&mut l.colors[i], colors) != colors {
                h.color(colors, cx.motion.voice_off())?;
            }
            if !still {
                l.still[i] = h.go(level, cx.motion.voice(level > h.level()), now)?;
            }
        }
        Ok(())
    }
    /// Stop what cannot be seen any more. Says when there is something to stop.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let l = self.0.as_mut()?;
        for (h, at) in l.halves.iter().zip(&mut l.still) {
            if at.is_some_and(|t| now >= t) {
                *at = None;
                let _ = h.rest();
            }
        }
        l.still.iter().flatten().min().copied()
    }
    #[cfg(test)]
    fn runs(&self) -> bool {
        self.0.as_ref().is_some_and(|l| l.halves.iter().any(Half::runs))
    }
}

#[cfg(test)]
mod tests {
    use crate::overlay::{Overlay, Panel, Shown, Slot};
    use crate::state::What;
    use crate::views::topic;
    use smooth_compose::tally::{self, What as Of};
    use smooth_compose::Gfx;
    use smooth_core::config::Island;
    use smooth_motion::Motion;
    use smooth_platform::util::Monitor;
    use std::time::{Duration, Instant};

    /// Without that the compositor would draw a picture of the panel for every one of the screen, for a line that lies still.
    #[test]
    fn nothing_runs_in_silence() {
        crate::reel::on_stage();
        let mut st = crate::render::demo(true, None, None);
        crate::render::call(&mut st, "on", 5);
        st.levels = [0; 2];
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1400, h: 900, scale: 1.0, primary: true };
        let gfx = Gfx::new().unwrap();
        let (mut o, _root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        let panel = Panel { what: What::Widget(Island::Discord), monitor: 1, from: Default::default() };
        let mut motion = Motion::default();
        let show = |o: &mut Overlay, st: &_, motion| o.refresh(st, motion, &Shown { panel: Some(panel.clone()), ..Default::default() }, topic::ALL).unwrap();
        show(&mut o, &st, motion);
        let line = |o: &mut Overlay| {
            let p = &mut o.pop.as_mut().unwrap().page;
            let next = p.swing.tick(Instant::now());
            (p.swing.runs(), next.is_some())
        };
        assert_eq!(line(&mut o), (false, false), "it opens and is still");
        let painted = || [Of::Paint, Of::Surface, Of::Refresh].map(|w| tally::sums()[w as usize]);
        let was = painted();
        for end in 0..2 {
            st.levels[end] = 20;
            o.hears(&st, motion).unwrap();
            assert_eq!(line(&mut o), (true, false), "as long as somebody speaks");
            st.levels = [0; 2];
            o.hears(&st, motion).unwrap();
            assert_eq!(line(&mut o), (true, true), "it sinks");
            let begin = Instant::now();
            while line(&mut o).0 {
                assert!(begin.elapsed() < Duration::from_secs(5), "it never comes to rest");
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(line(&mut o), (false, false));
        }
        // Somebody goes on speaking while it sinks.
        for level in [20, 0, 9] {
            st.levels = [level, 0];
            o.hears(&st, motion).unwrap();
        }
        assert_eq!(line(&mut o), (true, false));
        assert_eq!(painted(), was, "a voice paints nothing");
        // Switched off it sinks, whatever is measured.
        crate::render::call(&mut st, "muted", 5);
        show(&mut o, &st, motion);
        assert_eq!(line(&mut o), (true, true));
        // Without animations the light says it.
        motion.reduced = true;
        crate::render::call(&mut st, "on", 5);
        let (mut o, _root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        show(&mut o, &st, motion);
        assert_eq!(line(&mut o), (false, false));
        let light = |o: &mut Overlay| o.surface(Slot::Pop).unwrap().page.swing.0.as_ref().unwrap().colors.map(|c| c[0].a);
        let (speaks, _) = (light(&mut o), st.levels = [0; 2]);
        o.hears(&st, motion).unwrap();
        assert!(speaks[0] > light(&mut o)[0], "{speaks:?}");
    }
}
