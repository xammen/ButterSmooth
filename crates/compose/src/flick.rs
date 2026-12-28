//! A small picture that is another one all the time, such as an icon by which a program shows that it is at work. To paint it
//! is a flush of the device and wakes up some of its threads, however small it is, for each screen. So whatever was painted is
//! kept for a while: most such pictures come again and again. All who show the same one, as large as each other, have one
//! brush, and it only gets another picture.
use crate::{Bitmap, Gfx, Layer, Painter};
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// So many pictures of one are kept, of a kilobyte or two each. An animation that goes round should fit in.
const MOST: usize = 128;

/// Where it lies: whole pixels, and in them the place of the picture, as it would be if the page had painted it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub px: Rect,
    /// In units of the interface, from the corner of `px`.
    at: Rect,
    scale: f32,
}
impl Room {
    pub fn new(r: Rect, scale: f32) -> Room {
        // What is on a pixel but for the last digits is on it.
        let (low, high) = (|v: f32| (v * scale + 0.01).floor(), |v: f32| (v * scale - 0.01).ceil());
        let (x, y) = (low(r.x), low(r.y));
        Room { px: rect(x, y, high(r.right()) - x, high(r.bottom()) - y), at: rect(r.x - x / scale, r.y - y / scale, r.w, r.h), scale }
    }
    /// Somewhere else, but the pictures look the same.
    fn like(&self, o: &Room) -> bool {
        let near = |a: f32, b: f32| ((a - b) * self.scale).abs() < 0.02;
        let (a, b) = (self.at, o.at);
        self.scale == o.scale && (self.px.w, self.px.h) == (o.px.w, o.px.h) && near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h)
    }
}

pub(crate) struct Flick {
    name: String,
    room: Room,
    gfx: Rc<Gfx>,
    brush: CompositionSurfaceBrush,
    /// The one that was asked for last is the last.
    kept: RefCell<Vec<Kept>>,
    shows: Cell<Option<(u64, u64)>>,
}
struct Kept {
    /// What it shows.
    is: u64,
    layer: Layer,
    /// It was shown since memory was given back the last time.
    fresh: bool,
}
/// Who knows them all, without keeping them.
pub(crate) type Flicks = RefCell<Vec<Weak<Flick>>>;

impl Flick {
    /// The one that everybody has who shows what goes by this name in such a place.
    fn of(gfx: &Rc<Gfx>, name: &str, room: Room) -> Result<Rc<Flick>> {
        let mut all = gfx.flicks.borrow_mut();
        all.retain(|f| f.strong_count() > 0);
        if let Some(f) = all.iter().filter_map(Weak::upgrade).find(|f| f.is(name, room)) {
            return Ok(f);
        }
        let brush = gfx.compositor.CreateSurfaceBrush()?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let f = Rc::new(Flick { name: name.into(), room, gfx: gfx.clone(), brush, kept: RefCell::default(), shows: Cell::new(None) });
        all.push(Rc::downgrade(&f));
        Ok(f)
    }
    fn is(&self, name: &str, room: Room) -> bool {
        self.name == name && self.room.like(&room)
    }
    /// Show this one now. `is`: whatever makes it look different from another. If it is not there any more, `draw` paints it,
    /// and is told where in the picture it lies.
    fn show(&self, is: u64, draw: impl FnOnce(&mut Painter, Rect)) -> Result<()> {
        let now = self.gfx.generation();
        if self.shows.get() == Some((now, is)) {
            return Ok(());
        }
        let mut kept = self.kept.borrow_mut();
        // They are on a device of which nothing else is left.
        kept.retain(|k| !k.layer.stale());
        let layer = match kept.iter().position(|k| k.is == is) {
            Some(i) => kept.remove(i).layer,
            None => {
                // The first has not been seen for longest. Its place is as large.
                let l = if kept.len() < MOST { self.gfx.layer()? } else { kept.remove(0).layer };
                let (k, at) = (self.room.scale, self.room.at);
                l.paint(self.room.px.w / k, self.room.px.h / k, k, |p| draw(p, at))?;
                l
            }
        };
        if let Some(p) = layer.picture() {
            self.brush.SetSurface(&p)?;
        }
        kept.push(Kept { is, layer, fresh: true });
        self.shows.set(Some((now, is)));
        Ok(())
    }
    /// Let go of those that have not been shown for a while.
    pub(crate) fn trim(&self) {
        let shown = self.shows.get().map(|s| s.1);
        self.kept.borrow_mut().retain_mut(|k| std::mem::take(&mut k.fresh) || shown == Some(k.is));
    }
}

/// One place on one screen where such pictures are shown.
pub struct Shown {
    pub visual: SpriteVisual,
    of: Option<Rc<Flick>>,
}
impl Shown {
    pub fn new(gfx: &Gfx) -> Result<Shown> {
        Ok(Shown { visual: gfx.compositor.CreateSpriteVisual()?, of: None })
    }
    /// It shows what goes by this name, in such a place.
    pub fn lay(&mut self, gfx: &Rc<Gfx>, name: &str, room: Room) -> Result<()> {
        if self.of.as_ref().is_some_and(|f| f.is(name, room)) {
            return Ok(());
        }
        let f = Flick::of(gfx, name, room)?;
        self.visual.SetSize(Vector2 { X: room.px.w, Y: room.px.h })?;
        self.visual.SetBrush(&f.brush)?;
        self.of = Some(f);
        Ok(())
    }
    /// See `Flick::show`.
    pub fn show(&self, is: u64, draw: impl FnOnce(&mut Painter, Rect)) -> Result<()> {
        self.of.as_ref().map_or(Ok(()), |f| f.show(is, draw))
    }
    pub fn picture(&self, b: &Bitmap) -> Result<()> {
        self.show(b.is(), |p, at| p.image_fit(b, at, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_has_the_pixels_it_would_have_on_the_page() {
        let r = Room::new(rect(10.4, 9.0, 16.0, 16.0), 1.25);
        // From 13 to 33 across, and from 11.25 to 31.25 down.
        assert_eq!(r.px, rect(13.0, 11.0, 20.0, 21.0));
        assert!(r.at.x.abs() < 0.001 && (r.at.y - 0.2).abs() < 0.001);
        assert!(r.like(&Room::new(rect(10.4 + 32.0, 9.0, 16.0, 16.0), 1.25)), "a whole number of pixels further");
        assert!(!r.like(&Room::new(rect(10.8, 9.0, 16.0, 16.0), 1.25)), "half a pixel further");
        assert!(!r.like(&Room::new(rect(10.4, 9.0, 16.0, 16.0), 1.0)));
    }
}
