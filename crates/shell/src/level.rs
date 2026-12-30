// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The line that says how loud something is: in the place of the music, on a glass of its own, or beside the sign of the
//! sound. It is told where to be, and what fills it glides there in the compositor. A turn of the wheel paints one number.
use crate::fold::Gone;
use crate::state::State;
use crate::surface::{px, Cx};
use crate::ui::{draw_sprite, g, Drawn, Sprite, Ui};
use smooth_compose::flick::{Room, Shown};
use smooth_compose::glass::{fade, go};
use smooth_compose::painter::mark;
use smooth_compose::parts::{Frame, Slide};
use smooth_compose::{Align, Layer, Painter};
use smooth_core::color::Palette;
use smooth_core::i18n::tr;
use smooth_core::mixer::Loud;
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;

/// What it says, and where. Its own places count from its corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// On the page.
    pub r: Rect,
    /// Whose it is: an app, and where its icon is. Without one the sign of the sound stands before it already.
    pub app: Option<(String, Rect)>,
    /// What else goes along with it, above the line.
    pub note: Option<(String, Rect)>,
    pub line: Rect,
    pub number: Rect,
    /// `None`: nothing can be heard of it.
    pub loud: Option<Loud>,
    /// It takes the place of everything else on the page.
    pub alone: bool,
}
impl Plan {
    fn said(&self) -> Said {
        match self.loud {
            None => Said::Nothing,
            Some(l) if l.muted && self.app.is_some() => Said::Muted,
            Some(l) => Said::Number((l.seen() * 100.0).round() as u8),
        }
    }
    /// At the end of a line that ends there, and next to one with neighbours.
    fn align(&self) -> Align {
        if self.alone {
            Align::Right
        } else {
            Align::Left
        }
    }
    /// Where that stands.
    fn place(&self, s: Said) -> Rect {
        match s {
            Said::Nothing => rect(self.line.x, 0.0, self.number.right() - self.line.x, self.r.h),
            _ => self.number.inset(-AIR, 0.0),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Said {
    Number(u8),
    Muted,
    Nothing,
}

/// How far below its place it comes from, and as far the music gives way. In units of the interface.
const RISE: f32 = 9.0;
/// The number is wider than its place, so that no letter is cut.
const AIR: f32 = 4.0;

pub struct Level {
    slide: Slide,
    plan: Plan,
    pic: Option<Layer>,
    note: Option<Layer>,
    track: Frame,
    fill: Frame,
    /// The number, the sign that it is muted, and the words that there is nothing to hear.
    says: [Option<Shown>; 3],
    said: Option<Said>,
}

/// Bring it to what the page says. `aside`: what gives way to one that is alone. `by`: how much further on the page it is as
/// long as nothing moves, `on`: how that is about to move. `first`: the page has only now appeared, and it with it.
#[allow(clippy::too_many_arguments)]
pub fn update(
    level: &mut Option<Level>,
    cx: &Cx,
    plan: Option<&Plan>,
    host: &ContainerVisual,
    aside: &ContainerVisual,
    by: (f32, f32),
    on: Option<Spring>,
    now: Instant,
    first: bool,
    gone: &mut Gone,
) -> Result<()> {
    let m = cx.motion;
    let rise = RISE * cx.scale;
    let Some(plan) = plan else {
        let Some(old) = level.take() else { return Ok(()) };
        let time = m.content_out();
        fade(&old.slide.visual, None, 0.0, time, Duration::ZERO)?;
        let (x, y) = old.slide.target();
        if old.plan.alone {
            go(&old.slide.visual, h!("Offset.Y"), None, y + rise, m.room(), Duration::ZERO)?;
            go(aside, h!("Offset.Y"), None, 0.0, m.room(), Duration::ZERO)?;
            fade(aside, None, 1.0, m.content_in(), time.mul_f32(0.5))?;
        } else {
            old.slide.ride((x, y), by, on, now)?;
        }
        gone.push((host.clone(), old.slide.visual.cast()?, now + time));
        return Ok(());
    };
    let at = px(plan.r, cx.scale);
    if level.as_ref().is_some_and(|l| l.plan.alone != plan.alone) {
        *level = None;
    }
    let fresh = level.is_none();
    let l = match level {
        Some(l) => l,
        none => none.insert(Level::new(cx, plan)?),
    };
    if fresh {
        host.Children()?.InsertAtTop(&l.slide.visual)?;
        l.slide.go(at.x, at.y, None, now)?;
        if plan.alone {
            go(aside, h!("Offset.Y"), None, -rise, m.room().filter(|_| !first), Duration::ZERO)?;
            fade(aside, None, 0.0, if first { Duration::ZERO } else { m.content_out() }, Duration::ZERO)?;
        }
        if !first {
            if plan.alone {
                go(&l.slide.visual, h!("Offset.Y"), m.room().map(|_| at.y + rise), at.y, m.room(), Duration::ZERO)?;
            }
            // Beside the sign its neighbours have to make room first.
            let wait = if plan.alone { m.content_out().mul_f32(0.5) } else { m.making_room().mul_f32(0.4) };
            fade(&l.slide.visual, Some(0.0), 1.0, m.content_in(), wait)?;
        }
    } else if plan.alone {
        l.slide.go(at.x, at.y, on, now)?;
    } else {
        l.slide.ride((at.x, at.y), by, on, now)?;
    }
    l.show(cx, plan, fresh, gone)
}

impl Level {
    fn new(cx: &Cx, plan: &Plan) -> Result<Level> {
        let c = &cx.st.pal;
        let (slide, track, fill) = (Slide::new(cx.gfx)?, Frame::new(cx.gfx, 0.0, c.track)?, Frame::new(cx.gfx, 0.0, c.text)?);
        for f in [&track, &fill] {
            slide.visual.Children()?.InsertAtTop(&f.visual)?;
        }
        Ok(Level { slide, plan: plan.clone(), pic: None, note: None, track, fill, says: [const { None }; 3], said: None })
    }
    /// It says something else, in the place it has.
    pub fn show(&mut self, cx: &Cx, plan: &Plan, fresh: bool, gone: &mut Gone) -> Result<()> {
        let (k, m) = (cx.scale, cx.motion);
        let was = std::mem::replace(&mut self.plan, plan.clone());
        let (time, kids) = (if fresh { Duration::ZERO } else { m.content_in() }, self.slide.visual.Children()?);

        // Whose it is. The next one comes to light over the one before.
        if self.pic.as_ref().is_none_or(Layer::stale) || was.app != plan.app {
            if let Some((id, r)) = &plan.app {
                let (l, r) = (cx.gfx.layer()?, px(*r, k));
                l.paint(r.w / k, r.h / k, k, |p| icon(p, cx.st, id, rect(0.0, 0.0, r.w / k, r.h / k)))?;
                l.visual.SetOffset(windows_numerics::Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                kids.InsertAtTop(&l.visual)?;
                if let Some(old) = self.pic.replace(l) {
                    fade(&self.pic.as_ref().unwrap().visual, Some(0.0), 1.0, time, Duration::ZERO)?;
                    fade(&old.visual, None, 0.0, time, Duration::ZERO)?;
                    gone.push((self.slide.visual.clone(), old.visual.cast()?, Instant::now() + time));
                }
            }
        }

        if self.note.as_ref().is_some_and(Layer::stale) || self.note.is_none() && plan.note.is_some() || was.note != plan.note {
            if let Some(old) = self.note.take() {
                fade(&old.visual, None, 0.0, time, Duration::ZERO)?;
                gone.push((self.slide.visual.clone(), old.visual.cast()?, Instant::now() + time));
            }
            if let Some((n, r)) = &plan.note {
                let (l, r) = (cx.gfx.layer()?, px(*r, k));
                l.paint(r.w / k, r.h / k, k, |p| note(p, &cx.st.pal, n, rect(0.0, 0.0, r.w / k, r.h / k)))?;
                l.visual.SetOffset(windows_numerics::Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                kids.InsertAtTop(&l.visual)?;
                if !fresh {
                    fade(&l.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
                }
                self.note = Some(l);
            }
        }

        // The line, and how far it is filled. Another app has another line: that one is not poured from one into the other.
        let (all, on) = (px(plan.line, k), m.ring().filter(|_| !fresh && was.app.as_ref().map(|a| &a.0) == plan.app.as_ref().map(|a| &a.0)));
        match plan.loud {
            None => {
                self.track.hide(m.content_out())?;
                self.fill.hide(m.content_out())?;
            }
            Some(l) => {
                let v = l.seen();
                self.track.go(all, all.h / 2.0, on, time)?;
                // A line this short is a dot.
                let r = rect(all.x, all.y, (all.w * v).max(all.h), all.h);
                if v > 0.0 {
                    self.fill.go(r, all.h / 2.0, on, m.content_out())?;
                } else if self.fill.at().is_some() {
                    self.fill.go(r, all.h / 2.0, on, Duration::ZERO)?;
                    self.fill.hide(m.content_in())?;
                }
            }
        }

        // What it says.
        let said = plan.said();
        let old = self.said.replace(said);
        let n = |s: &Said| match s {
            Said::Number(_) => 0,
            Said::Muted => 1,
            Said::Nothing => 2,
        };
        let i = n(&said);
        if self.says[i].is_none() {
            let l = Shown::new(cx.gfx)?;
            l.visual.SetOpacity(0.0)?;
            kids.InsertAtTop(&l.visual)?;
            self.says[i] = Some(l);
        }
        // A turn goes over the same numbers again and again, on every screen.
        let (l, to, c) = (self.says[i].as_mut().unwrap(), px(plan.place(said), k), &cx.st.pal);
        l.lay(cx.gfx, if plan.alone { "level" } else { "level beside" }, Room::new(rect(to.x / k, to.y / k, to.w / k, to.h / k), k))?;
        l.show(mark((said, [c.text, c.dim].map(|c| [c.r, c.g, c.b, c.a].map(f32::to_bits)))), |p, at| words(p, c, said, at, plan.align()))?;
        if old != Some(said) || was.number != plan.number || was.line != plan.line {
            l.visual.SetOffset(windows_numerics::Vector3 { X: to.x, Y: to.y, Z: 0.0 })?;
        }
        if old.as_ref().map(n) != Some(i) {
            for (j, l) in self.says.iter().enumerate().filter_map(|(j, l)| Some((j, l.as_ref()?))) {
                let there = j == i;
                let (time, wait) = if there { (m.content_in(), m.content_out()) } else { (m.content_out().mul_f32(0.6), Duration::ZERO) };
                let none = Duration::ZERO;
                fade(&l.visual, None, there as u8 as f32, if fresh { none } else { time }, if fresh { none } else { wait })?;
            }
        }
        Ok(())
    }
}

fn words(p: &Painter, c: &Palette, said: Said, a: Rect, align: Align) {
    match said {
        Said::Number(n) => p.text(&n.to_string(), a.inset(AIR, 0.0), Ui::style(13.0, 600, c.text, align)),
        Said::Muted => p.icon(g::MUTE, rect(a.right() - AIR - 19.0, 0.0, 19.0, a.h), 15.0, c.dim),
        Said::Nothing => p.text(tr("No sound right now"), a, Ui::style(13.0, 400, c.dim, Align::Left)),
    }
}
fn note(p: &Painter, c: &Palette, s: &str, r: Rect) {
    p.text_fading(s, r, Ui::style(11.0, 400, c.dim, Align::Left), 14.0);
}
/// All of it at once, for a picture.
pub fn draw(p: &mut Painter, st: &State, plan: &Plan) {
    p.inner(plan.r, |p| {
        if let Some((id, r)) = &plan.app {
            icon(p, st, id, *r);
        }
        if let Some((n, r)) = &plan.note {
            note(p, &st.pal, n, *r);
        }
        if let Some(l) = plan.loud {
            let a = plan.line;
            p.fill(a, a.h / 2.0, st.pal.track);
            if l.seen() > 0.0 {
                p.fill(rect(a.x, a.y, (a.w * l.seen()).max(a.h), a.h), a.h / 2.0, st.pal.text);
            }
        }
        words(p, &st.pal, plan.said(), plan.place(plan.said()), plan.align());
    });
}
/// As in the dock.
fn icon(p: &Painter, st: &State, id: &str, r: Rect) {
    let draw = match st.icon(st.cfg.bar.icons.get(id).map_or(id, |k| k)) {
        Some(b) => Drawn::Icon(b, 1.0),
        None => Drawn::Letter(st.app_name(id)),
    };
    draw_sprite(p, &st.pal, &Sprite { key: String::new(), r, draw, badge: None, magnify: false }, r);
}
