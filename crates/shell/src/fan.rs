// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The three tiles above the guide for a mailbox: a letter, whose mailbox it is, and an @. The outer two come out from
//! behind the one in the middle and lean away from it, and that one turns into the sign of whoever the address belongs to.
//! All of it moves in the compositor; a tile is painted once.
use crate::fold::Gone;
use crate::logo;
use crate::services::{self, Mark};
use crate::surface::{px, Cx};
use crate::ui::{g, Ui};
use smooth_compose::glass::{fade, go, scale};
use smooth_compose::parts::Slide;
use smooth_compose::{Layer, Painter};
use smooth_core::color::{Color, Palette};
use smooth_core::{rect, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// How far the outer ones lean, in degrees, and where their middle is, seen from the middle one, in its widths.
const LEAN: f32 = 11.0;
const ASIDE: (f32, f32) = (0.86, 0.1);
/// They are a little smaller.
const LESS: f32 = 0.86;
/// What sets a tile off from those behind it, in its widths.
const RIM: f32 = 0.055;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fan {
    /// The tile in the middle.
    pub r: Rect,
    /// Whose sign is on it; ours as long as nobody is known.
    pub sign: Option<Mark>,
    /// The others are out. When not, they are behind it and out of sight.
    pub open: bool,
    /// The mailbox is connected.
    pub done: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Tile {
    Letter,
    At,
    Sign(Option<Mark>),
    Done,
}

/// One tile in `r`, upright, with its rim around it.
fn tile(ui: &Ui, t: Tile, r: Rect) {
    let c = &ui.c;
    let (q, rim) = (r.w * 0.27, r.w * RIM);
    if t == Tile::Done {
        ui.p.fill(r.inset(-rim, -rim), r.w, c.solid);
        ui.p.fill(r, r.w, c.good);
        return ui.p.icon(g::CHECK, r, r.w * 0.56, c.solid);
    }
    ui.p.fill(r.inset(-rim, -rim), q + rim, c.solid);
    match t {
        Tile::Letter => {
            ui.p.fill(r, q, c.accent);
            ui.p.icon(g::MAIL, r, r.w * 0.44, c.on_accent);
        }
        Tile::At => {
            ui.p.fill(r, q, c.track);
            ui.center("@", rect(r.x, r.y - r.w * 0.03, r.w, r.h), r.w * 0.5, 600, c.text);
        }
        // The marks are made for a white ground.
        Tile::Sign(Some(m)) => {
            ui.p.fill(r, q, Color::WHITE);
            let s = r.center(r.w * 0.54, r.h * 0.54);
            match m {
                Mark::Sign(glyph) => ui.p.icon(glyph, r, r.w * 0.44, Color::BLACK.alpha(0.66)),
                Mark::Free => services::draw(ui, m, r.center(r.w * 0.8, r.h * 0.42)),
                m => services::draw(ui, m, s),
            }
        }
        _ => {
            ui.p.fill(r, q, c.raised);
            logo::icon(ui.p, r.center(r.w * 0.6, r.h * 0.6));
        }
    }
}
/// Where the outer ones stand, and how they lean.
fn sides(r: Rect) -> [(Tile, Rect, f32); 2] {
    let at = |s: f32| rect(r.x + (s * ASIDE.0 + (1.0 - LESS) / 2.0) * r.w, r.y + (ASIDE.1 + (1.0 - LESS) / 2.0) * r.h, r.w * LESS, r.h * LESS);
    [(Tile::Letter, at(-1.0), -LEAN), (Tile::At, at(1.0), LEAN)]
}
/// The small sign at its corner that says it worked.
fn corner(r: Rect) -> Rect {
    let s = r.w * 0.4;
    rect(r.right() - s * 0.7, r.bottom() - s * 0.7, s, s)
}

/// As it stands in a picture.
pub fn still(ui: &mut Ui, f: Fan) {
    if f.open {
        for (t, r, lean) in sides(f.r) {
            let (st, ctx) = (ui.st, ui.ctx);
            ui.p.leaning(r, lean, |p| {
                let a = p.area();
                tile(&Ui::new(p, st, ctx), t, a);
            });
        }
    }
    tile(ui, Tile::Sign(f.sign), f.r);
    if f.done {
        tile(ui, Tile::Done, corner(f.r));
    }
}

const PASSING: Duration = Duration::from_millis(110);

/// One tile and what it is painted on. Its slide has its middle where the tile has it.
struct One {
    slide: Slide,
    face: Layer,
}
impl One {
    fn new(cx: &Cx, t: Tile, side: f32) -> Result<One> {
        let o = One { slide: Slide::new(cx.gfx)?, face: cx.gfx.layer()? };
        o.slide.visual.Children()?.InsertAtTop(&o.face.visual)?;
        o.paint(cx, t, side)?;
        Ok(o)
    }
    fn paint(&self, cx: &Cx, t: Tile, side: f32) -> Result<()> {
        paint(cx, &self.face, t, side)
    }
}
/// Painted around the origin.
fn paint(cx: &Cx, l: &Layer, t: Tile, side: f32) -> Result<()> {
    // With an empty edge, which stays smooth when it leans.
    let all = (side * (1.0 + 2.0 * RIM) + 4.0).ceil();
    l.paint(all, all, cx.scale, |p: &mut Painter| {
        let r = p.area().center(side, side);
        tile(&Ui::new(p, cx.st, cx.ctx), t, r);
    })?;
    let half = all * cx.scale / 2.0;
    l.visual.SetOffset(Vector3 { X: -half, Y: -half, Z: 0.0 })
}

struct Live {
    fan: Fan,
    pal: Palette,
    outer: [One; 2],
    middle: One,
    done: One,
}
#[derive(Default)]
pub struct Fans(Option<Live>);

impl Fans {
    /// Bring it to what the page says now. `by`: how much further on the page it is as long as nothing moves, `on`: how that is
    /// about to move.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, cx: &Cx, host: &ContainerVisual, fan: Option<Fan>, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let k = cx.scale;
        let Some(f) = fan else {
            if let Some(l) = self.0.take() {
                let time = cx.motion.content_out();
                for o in l.outer.iter().chain([&l.middle, &l.done]) {
                    // The page is another one, but it goes out where it stands.
                    let at = o.slide.target();
                    o.slide.ride((at.0 + by.0, at.1 + by.1), by, on, now)?;
                    fade(&o.slide.visual, None, 0.0, time, Duration::ZERO)?;
                    gone.push((host.clone(), o.slide.visual.cast()?, now + time));
                }
            }
            return Ok(());
        };
        let mid = |r: Rect| {
            let r = px(r, k);
            (r.x + r.w / 2.0, r.y + r.h / 2.0)
        };
        let to = mid(f.r);
        let fresh = self.0.is_none();
        // The heading of a panel that grows is still on its way through there.
        let wait = if fresh && on.is_some() { PASSING } else { Duration::ZERO };
        if fresh {
            let [a, b] = sides(f.r);
            let l = Live {
                fan: Fan { open: false, done: false, ..f },
                pal: cx.st.pal,
                outer: [One::new(cx, a.0, a.1.w)?, One::new(cx, b.0, b.1.w)?],
                middle: One::new(cx, Tile::Sign(f.sign), f.r.w)?,
                done: One::new(cx, Tile::Done, corner(f.r).w)?,
            };
            let kids = host.Children()?;
            for o in l.outer.iter().chain([&l.middle, &l.done]) {
                kids.InsertAtTop(&o.slide.visual)?;
                o.slide.go(to.0, to.1, None, now)?;
            }
            l.outer.iter().chain([&l.done]).try_for_each(|o| o.slide.visual.SetOpacity(0.0))?;
            l.done.slide.go(mid(corner(f.r)).0, mid(corner(f.r)).1, None, now)?;
            let (time, m) = (cx.motion.content_in(), &l.middle.slide.visual);
            if on.is_some() || !time.is_zero() {
                fade(m, Some(0.0), 1.0, time, wait)?;
            }
            self.0 = Some(l);
        }
        // What is new is where it belongs at once, and opens there.
        let by = if fresh { (0.0, 0.0) } else { by };
        let Some(l) = &mut self.0 else { return Ok(()) };
        let was = std::mem::replace(&mut l.fan, f);
        let pal = std::mem::replace(&mut l.pal, cx.st.pal);
        let other = was.r.w != f.r.w || pal != cx.st.pal;
        // Painted in the size it is going to have, and seen in the one it had.
        let from = was.r.w / f.r.w;
        if other || l.middle.face.stale() {
            for (o, (t, r, _)) in l.outer.iter().zip(sides(f.r)) {
                o.paint(cx, t, r.w)?;
            }
            l.done.paint(cx, Tile::Done, corner(f.r).w)?;
        }
        if was.sign != f.sign {
            // The new sign comes to light over the old one, and settles in its place.
            let new = cx.gfx.layer()?;
            paint(cx, &new, Tile::Sign(f.sign), f.r.w)?;
            let kids = l.middle.slide.visual.Children()?;
            kids.InsertAtTop(&new.visual)?;
            let time = cx.motion.manner(smooth_motion::Register::Quiet).enter;
            fade(&new.visual, Some(0.0), 1.0, time, Duration::ZERO)?;
            let old = std::mem::replace(&mut l.middle.face, new);
            gone.push((l.middle.slide.visual.clone(), old.visual.cast()?, now + time));
            if !other && !fresh {
                scale(&l.middle.slide.visual, cx.motion.panel().map(|_| 0.92), 1.0, cx.motion.panel(), Duration::ZERO)?;
            }
        } else if other || l.middle.face.stale() {
            l.middle.paint(cx, Tile::Sign(f.sign), f.r.w)?;
        }
        if other && from != 1.0 {
            for o in l.outer.iter().chain([&l.middle]) {
                scale(&o.slide.visual, on.map(|_| from), 1.0, on, Duration::ZERO)?;
            }
        }
        l.middle.slide.ride(to, by, on, now)?;
        // The outer ones take a livelier spring than the page, unless they only go along with it.
        let turned = was.open != f.open;
        let own = if turned { cx.motion.panel() } else { on };
        for (o, (_, r, lean)) in l.outer.iter().zip(sides(f.r)) {
            let v = &o.slide.visual;
            o.slide.ride(if f.open { mid(r) } else { to }, by, own, now)?;
            if turned {
                go(v, h!("RotationAngleInDegrees"), own.map(|_| if f.open { 0.0 } else { lean }), if f.open { lean } else { 0.0 }, own, wait)?;
                fade(v, None, f.open as u8 as f32, cx.motion.content_in(), wait)?;
            }
        }
        l.done.slide.ride(mid(corner(f.r)), by, on, now)?;
        if was.done != f.done {
            let (v, on) = (&l.done.slide.visual, cx.motion.panel());
            fade(v, None, f.done as u8 as f32, cx.motion.content_in(), Duration::ZERO)?;
            if f.done {
                scale(v, on.map(|_| 0.4), 1.0, on, Duration::ZERO)?;
            }
        }
        Ok(())
    }
}
