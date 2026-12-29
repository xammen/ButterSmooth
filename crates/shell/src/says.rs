// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the bar says of the sound: its sign, and how loud it is. While the volume is turned both are something else many
//! times a second, on every screen. So each has a layer of its own above the page, and shows pictures that are kept
//! (`compose/flick.rs`): whatever it has said lately is not painted again.
use crate::fold::Gone;
use crate::state::State;
use crate::surface::Cx;
use crate::ui::{g, Ui};
use crate::views::bar::{percent, volume_glyph};
use smooth_compose::flick::{Room, Shown};
use smooth_compose::glass::{fade, LATE};
use smooth_compose::painter::mark;
use smooth_compose::parts::Slide;
use smooth_compose::Painter;
use smooth_core::color::Color;
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::ContainerVisual;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    /// The sign, so large. What is missing to the loudest is faint, so it is always as wide.
    Sign(f32),
    /// The number, in letters of this size and weight.
    Number(f32, u16, Color),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Say {
    pub is: Is,
    pub r: Rect,
}
impl Say {
    /// There is one of each on a page.
    fn same(&self, o: &Say) -> bool {
        std::mem::discriminant(&self.is) == std::mem::discriminant(&o.is)
    }
    /// Who shows the same pictures.
    fn name(&self) -> String {
        match self.is {
            Is::Sign(size) => format!("sound {size}"),
            Is::Number(size, weight, _) => format!("loud {size} {weight}"),
        }
    }
    /// Around all that can be seen of it.
    fn around(&self) -> Rect {
        let (r, high) = (
            self.r,
            match self.is {
                Is::Sign(size) => size,
                Is::Number(size, ..) => size * 1.5,
            },
        );
        rect(r.x, r.cy() - high / 2.0, r.w, high).inset(-2.0, -2.0)
    }
    /// All that it looks like.
    fn mark(&self, st: &State) -> u64 {
        let bits = |c: Color| [c.r, c.g, c.b, c.a].map(f32::to_bits);
        match self.is {
            Is::Sign(_) => mark((volume_glyph(&st.sound), st.sound.muted, [st.pal.text, st.pal.faint, st.pal.dim].map(bits))),
            Is::Number(.., ink) => mark((percent(st.sound.volume), bits(ink))),
        }
    }
    /// In `r`.
    pub fn draw(&self, p: &Painter, st: &State, r: Rect) {
        match self.is {
            Is::Sign(size) => {
                let (muted, c) = (st.sound.muted, &st.pal);
                if !muted {
                    p.icon(g::VOLUME[3], r, size, c.faint);
                }
                p.icon(volume_glyph(&st.sound), r, size, if muted { c.dim } else { c.text });
            }
            Is::Number(size, weight, ink) => p.text(&percent(st.sound.volume), r, Ui::style(size, weight, ink, smooth_compose::Align::Left)),
        }
    }
}

struct Live {
    say: Say,
    slide: Slide,
    shown: Shown,
}
impl Live {
    fn show(&self, st: &State) -> Result<()> {
        let (say, a) = (self.say, self.say.around());
        self.shown.show(say.mark(st), |p, at| say.draw(p, st, say.r.offset(at.x - a.x, at.y - a.y)))
    }
}
#[derive(Default)]
pub struct Says(Vec<Live>);
impl Says {
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
    /// Bring them to what the page says now. `by`: how much further on the page they are as long as nothing moves, `on`: how
    /// that is about to move. `first`: the page has only now appeared, and they with it.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, all: &[Say], by: (f32, f32), on: Option<Spring>, now: Instant, first: bool, gone: &mut Gone) -> Result<()> {
        let m = cx.motion;
        for l in self.0.extract_if(.., |l| !all.iter().any(|s| s.same(&l.say))) {
            let time = m.content_out();
            fade(&l.slide.visual, None, 0.0, time, Duration::ZERO)?;
            l.slide.ride(l.slide.target(), by, on, now)?;
            gone.push((host.clone(), l.slide.visual.cast()?, now + time + LATE));
        }
        for s in all {
            let room = Room::new(s.around(), cx.scale);
            let at = (room.px.x, room.px.y);
            let i = match self.0.iter().position(|l| l.say.same(s)) {
                Some(i) => {
                    self.0[i].say = *s;
                    self.0[i].slide.ride(at, by, on, now)?;
                    i
                }
                None => {
                    let l = Live { say: *s, slide: Slide::new(cx.gfx)?, shown: Shown::new(cx.gfx)? };
                    l.slide.visual.Children()?.InsertAtTop(&l.shown.visual)?;
                    l.slide.go(at.0, at.1, None, now)?;
                    host.Children()?.InsertAtTop(&l.slide.visual)?;
                    if !first {
                        // Its neighbours have to make room first.
                        fade(&l.slide.visual, Some(0.0), 1.0, m.content_in(), m.making_room().mul_f32(0.4))?;
                    }
                    self.0.push(l);
                    self.0.len() - 1
                }
            };
            self.0[i].shown.lay(cx.gfx, &s.name(), room)?;
            self.0[i].show(cx.st)?;
        }
        Ok(())
    }
    /// It is another volume, and nothing else is news.
    pub fn again(&self, st: &State) -> Result<()> {
        self.0.iter().try_for_each(|l| l.show(st))
    }
}

impl Ui<'_, '_> {
    /// In a picture it is just painted.
    pub fn say(&mut self, is: Is, r: Rect) {
        let s = Say { is, r };
        #[cfg(test)]
        if crate::views::quick::ON_THE_PAGE.get() {
            return s.draw(self.p, self.st, r);
        }
        if self.staged {
            self.out.says.push(s);
        } else {
            s.draw(self.p, self.st, r);
        }
    }
}
