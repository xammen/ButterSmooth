// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! One screen while a picture of it is taken or drawn on: a window of its own right under the bar, there for as long as that lasts.
use smooth_compose::curtain::{Curtain, Frame, CARD};
use smooth_compose::{Align, Gfx, Painter, TextStyle};
use smooth_core::capture::Area;
use smooth_core::color::Color;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::ocr::Line;
use smooth_platform::screen::Still;
use smooth_platform::util::{hwnd, Monitor};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

/// What was read on a screen.
#[derive(Default)]
pub enum Text {
    #[default]
    Unread,
    Coming,
    /// It did not work. Whoever takes a part of it finds out why.
    Failed,
    There(Vec<Line>),
}

pub struct Sheet {
    pub win: isize,
    pub m: Monitor,
    /// Pixels for a unit of the interface.
    pub k: f32,
    pub curtain: Curtain,
    _target: DesktopWindowTarget,
    pub still: Option<Arc<Still>>,
    pub text: Text,
    /// What the magnifier says just now.
    label: String,
    /// It fades, and then it is over.
    pub leaves: Option<Instant>,
}
impl Sheet {
    /// `under`: the windows of the bar on that screen, if there is one.
    pub fn new(gfx: &Rc<Gfx>, m: &Monitor, k: f32, under: &[isize]) -> Result<Sheet> {
        let win = crate::win::veil(m.x, m.y, m.w, m.h)?;
        let made = (|| -> Result<(DesktopWindowTarget, Curtain)> {
            let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(win), false)? };
            let curtain = Curtain::new(gfx, (m.w as f32, m.h as f32), k)?;
            target.SetRoot(&curtain.root)?;
            Ok((target, curtain))
        })();
        let (target, curtain) = made.inspect_err(|_| crate::win::destroy(win))?;
        crate::win::below(win, under);
        Ok(Sheet { win, m: m.clone(), k, curtain, _target: target, still: None, text: Text::Unread, label: String::new(), leaves: None })
    }
    pub fn area(&self) -> Area {
        smooth_platform::screen::area(&self.m)
    }
    pub fn local(&self, a: Area) -> Rect {
        a.offset(-self.m.x, -self.m.y).rect()
    }
    /// Where a point of the desktop is here, at most at the edge.
    pub fn point(&self, (x, y): (i32, i32)) -> (i32, i32) {
        ((x - self.m.x).clamp(0, self.m.w), (y - self.m.y).clamp(0, self.m.h))
    }
    /// The colour of a pixel, as it is written.
    pub fn hex(&self, at: (i32, i32)) -> Option<String> {
        let p = &self.still.as_ref()?.all;
        let (x, y) = self.point(at);
        let i = ((y.min(self.m.h - 1) * self.m.w + x.min(self.m.w - 1)) * 4) as usize;
        let c = p.bgra.get(i..i + 3)?;
        Some(format!("#{:02X}{:02X}{:02X}", c[2], c[1], c[0]))
    }
    /// The magnifier beside the pointer. `swatch`: what it says is a colour, and that is shown as well. `keep`: so much of the screen at
    /// the bottom belongs to the bar.
    pub fn magnify(&mut self, at: (i32, i32), label: String, swatch: bool, keep: f32, m: &Motion) -> Result<()> {
        let (x, y) = self.point(at);
        let (k, new) = (self.k, self.label != label);
        let corner = beside((x as f32 / k, y as f32 / k), (self.m.w as f32 / k, self.m.h as f32 / k), keep);
        self.curtain.magnify((x, y), (corner.0 * k, corner.1 * k), new, |p| says(p, &label, swatch), m)?;
        self.label = label;
        Ok(())
    }
    pub fn bright(&self, what: Option<(Area, Frame)>, glide: bool, m: &Motion) -> Result<()> {
        self.curtain.show(what.map(|(a, f)| (self.local(a), f)), glide, m)
    }
    /// The screen is itself again: what lies over it takes no clicks any more, and goes out.
    pub fn leave(&mut self, m: &Motion) {
        if self.leaves.is_some() {
            return;
        }
        crate::win::through(self.win);
        let _ = self.curtain.thaw().and_then(|_| self.curtain.dim(0.0, m)).and_then(|_| self.curtain.show(None, false, m)).and_then(|_| self.curtain.put_away(m));
        self.still = None;
        self.text = Text::Unread;
        self.leaves = Some(Instant::now() + m.dusk());
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        crate::win::destroy(self.win);
    }
}

/// Right of the pointer and below it, unless there is no room.
fn beside((x, y): (f32, f32), (w, h): (f32, f32), keep: f32) -> (f32, f32) {
    let left = if x + 18.0 + CARD.0 > w - 6.0 { x - 18.0 - CARD.0 } else { x + 18.0 };
    let top = if y + 18.0 + CARD.1 > h - keep { y - 27.0 - CARD.1 } else { y + 18.0 };
    (left.max(6.0), top.max(6.0))
}
/// It lies on something dark of its own, whatever the theme is.
fn says(p: &mut Painter, label: &str, swatch: bool) {
    let mut r = p.area();
    let col = Color::WHITE.alpha(0.92);
    let style = TextStyle { size: 12.0, weight: 600, align: Align::Center, color: col, wrap: false };
    if let Some(c) = swatch.then_some(label).and_then(Color::parse) {
        let w = p.measure(label, 12.0, 600) + 18.0;
        let q = rect(r.cx() - w / 2.0, r.cy() - 6.0, 12.0, 12.0);
        p.fill(q, 4.0, c);
        p.stroke(q, 4.0, 1.0, Color::WHITE.alpha(0.25));
        r.x += 9.0;
    }
    p.text(label, r, style);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_magnifier_never_leaves_the_screen_or_covers_the_pointer() {
        let (w, h) = (1536.0, 864.0);
        for x in (0..=1536).step_by(16) {
            for y in (0..=864).step_by(16) {
                let (x, y) = (x as f32, y as f32);
                let (l, t) = beside((x, y), (w, h), 60.0);
                assert!(l >= 6.0 && l + CARD.0 <= w && t >= 6.0 && t + CARD.1 <= h, "{x} {y}: {l} {t}");
                assert!(!rect(l, t, CARD.0, CARD.1).contains(x, y), "{x} {y}: {l} {t}");
            }
        }
    }
}
