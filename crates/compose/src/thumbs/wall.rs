//! All the windows of Alt+Tab as live pictures. Each takes about half a millisecond, so they are made while nobody sees them yet, the first
//! ones at once and the rest a few at a time; to show them, one visual is hung up. Whoever comes too late appears where its place is.
use super::*;
use crate::painter::{Bitmap, Painter};
use smooth_shapes::color::Color;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::Dxgi::Common::*;

/// How large a picture is when it is gone, or before it has come, as a part of its size.
const SMALL: f32 = 0.88;

/// How the pictures move when one of them goes or comes back: the others on this spring, and that one in this time.
#[derive(Clone, Copy)]
pub struct Moves {
    pub spring: Spring,
    pub time: Duration,
}

/// The cross that closes a window, on its picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cross {
    pub source: isize,
    /// Its side, and how far it is from the right and from above, in pixels.
    pub side: f32,
    pub off: f32,
    /// How much of it is to be seen, and whether the pointer is on it.
    pub seen: f32,
    pub lit: bool,
    pub time: Duration,
}

/// A window: where its picture goes, in pixels of ours, and what lies on it.
#[derive(Clone)]
pub struct Piece {
    pub source: isize,
    pub at: Rect,
    pub radius: f32,
    /// How bright it is while it is not the chosen one.
    pub rest: f32,
    pub minimized: bool,
    /// The sign of its program, and where.
    pub badge: Option<(Rc<Bitmap>, Rect)>,
    /// What stands for it where there is no picture: a card in this colour, with the sign there.
    pub card: (Color, Rect),
}
impl Piece {
    fn is(&self, o: &Piece) -> bool {
        let badge = |p: &Piece| p.badge.as_ref().map(|b| (b.0.is(), b.1));
        (self.source, self.at, self.radius, self.rest) == (o.source, o.at, o.radius, o.rest) && badge(self) == badge(o)
    }
}

#[derive(Default)]
pub(super) struct Wall {
    wanted: Vec<Piece>,
    there: Vec<Hung>,
    /// There is no picture of these.
    without: Vec<isize>,
    chosen: Option<isize>,
    up: bool,
    /// What the signs are painted on: whose, how large, and on which device. They outlast the pictures, being small and slow to make.
    signs: Vec<((u64, i32, u64), IDCompositionSurface)>,
    ground: Option<(u64, IDCompositionSurface)>,
    /// The cross as it is, and under the pointer.
    cross: Option<((i32, u64), [IDCompositionSurface; 2])>,
    /// Those that are no longer wanted, until they cannot be seen any more.
    leaving: Vec<(Hung, Instant)>,
    /// How those come that are wanted again.
    coming: Vec<(isize, Moves)>,
    /// Something has moved, so what has no picture is a card in here: what is painted below cannot go along.
    lifted: bool,
    /// Words beside the cross.
    hint: Option<IDCompositionVisual2>,
}
struct Hung {
    piece: Piece,
    /// 0 for a card.
    id: isize,
    /// Its left edge, its top, and its size as a part of the one it is to have.
    way: [Animated; 3],
    seen: Fade,
    mark: Option<Mark>,
    /// How wide it is in the end.
    wide: f32,
    size: (f32, f32),
    /// Only where the window manager lets pictures lie among other things. Otherwise it is all in its hands.
    leaf: Option<Leaf>,
}
struct Mark {
    all: IDCompositionVisual2,
    lit: IDCompositionVisual2,
    at: (f32, f32),
    seen: Fade,
    light: Fade,
}
struct Leaf {
    all: IDCompositionVisual2,
    boxes: [IDCompositionVisual2; 3],
    ground: IDCompositionVisual2,
    /// Its strength is how bright the picture is, for what lies under it is black.
    lid: IDCompositionVisual2,
    picture: IDCompositionVisual2,
    badge: Option<IDCompositionVisual2>,
}

impl Thumbs {
    /// These windows, the most important ones first. Makes up to `most` of the pictures that are not there yet. With `moves`, those that
    /// are there glide to their new places, and whoever goes or comes does it softly.
    pub fn hang(&mut self, list: Vec<Piece>, most: usize, moves: Option<Moves>) {
        if !self.healthy() {
            self.recover();
        }
        let gone = |w: &Wall, h: isize| !list.iter().any(|p| p.source == h) && w.there.iter().any(|t| t.piece.source == h);
        let old: Vec<isize> = self.wall.there.iter().map(|t| t.piece.source).filter(|h| gone(&self.wall, *h)).collect();
        let (now, moves) = (Instant::now(), moves.filter(|_| self.wall.up && self.tree.is_some()));
        for h in old {
            let i = self.wall.there.iter().position(|t| t.piece.source == h).unwrap();
            let t = self.wall.there.remove(i);
            match moves {
                Some(m) if t.leaf.is_some() => self.part(t, m, now),
                _ => self.unhang(t),
            }
        }
        if let Some(m) = moves {
            let new = |p: &&Piece| !self.wall.wanted.iter().any(|w| w.source == p.source) && !self.wall.wanted.is_empty();
            let new: Vec<(isize, Moves)> = list.iter().filter(new).map(|p| (p.source, m)).collect();
            self.wall.coming.extend(new);
        }
        self.wall.without.retain(|h| list.iter().any(|p| p.source == *h));
        for p in &list {
            if let Some(i) = self.wall.there.iter().position(|t| t.piece.source == p.source && !t.piece.is(p)) {
                let mut t = self.wall.there.remove(i);
                t.piece = p.clone();
                match self.arrange(&mut t, moves.map(|m| (m.spring, now))) {
                    Ok(()) => self.wall.there.push(t),
                    Err(_) => self.unhang(t),
                }
            }
        }
        self.wall.wanted = list;
        self.more(most);
    }
    /// Whether a cross can lie on the pictures, and whether they can move. Without a tree of their own they are all in the hands of the
    /// window manager.
    pub fn free(&self) -> bool {
        self.tree.is_some() && self.wall.there.iter().all(|t| t.leaf.is_some())
    }
    /// From now on all that is to be seen of a window is in here, and nothing of it is painted below.
    pub fn lift(&mut self) {
        if std::mem::replace(&mut self.wall.lifted, true) {
            return;
        }
        self.more(usize::MAX);
        for h in std::mem::take(&mut self.wall.without) {
            if let Some(t) = self.wall.wanted.iter().find(|p| p.source == h).cloned().and_then(|p| self.card(&p)) {
                self.wall.there.push(t);
            }
        }
    }
    /// Whether the picture of a window is on its way.
    pub fn moves(&self, h: isize, now: Instant) -> bool {
        self.wall.there.iter().any(|t| t.piece.source == h && !t.way.iter().all(|a| a.settled(now)))
    }
    /// Take away what has gone. Says when to look again.
    pub fn wall_due(&mut self, now: Instant) -> Option<Instant> {
        if self.wall.leaving.iter().any(|l| now >= l.1) {
            let (gone, stay) = std::mem::take(&mut self.wall.leaving).into_iter().partition(|l| now >= l.1);
            self.wall.leaving = stay;
            Vec::<(Hung, Instant)>::into_iter(gone).for_each(|l| self.unhang(l.0));
            self.publish();
        }
        self.wall.leaving.iter().map(|l| l.1).min()
    }
    /// It gets smaller where it is and fades.
    fn part(&mut self, mut t: Hung, m: Moves, now: Instant) {
        let a = t.piece.at;
        let less = (1.0 - SMALL) / 2.0;
        let to = [a.x + a.w * less, a.y + a.h * less, SMALL];
        for (w, to) in t.way.iter_mut().zip(to) {
            w.go(now, to, Some(m.spring));
        }
        t.seen = Fade::new(now, t.seen.at(now), 0.0, Duration::ZERO, m.time).soft();
        match self.fly(&t, now) {
            Ok(()) => self.wall.leaving.push((t, now + m.time + LATE)),
            Err(_) => self.unhang(t),
        }
    }
    /// Carry out the way it has.
    fn fly(&self, h: &Hung, now: Instant) -> Result<()> {
        let (Some(l), Some(t)) = (&h.leaf, &self.tree) else { return Ok(()) };
        let [x, y, k] = &h.way;
        unsafe {
            match glided(&t.dev, x, now, 0.05)? {
                Some(c) => l.all.SetOffsetX(&c)?,
                None => l.all.SetOffsetX2(x.target())?,
            }
            match glided(&t.dev, y, now, 0.05)? {
                Some(c) => l.all.SetOffsetY(&c)?,
                None => l.all.SetOffsetY2(y.target())?,
            }
            match glided(&t.dev, k, now, 0.0002)? {
                Some(c) => {
                    let s = t.dev.CreateScaleTransform()?;
                    s.SetScaleX(&c)?;
                    s.SetScaleY(&c)?;
                    l.all.SetTransform(&s)?;
                }
                None => l.all.SetTransform2(&Matrix3x2 { M11: k.target(), M12: 0.0, M21: 0.0, M22: k.target(), M31: 0.0, M32: 0.0 })?,
            }
            fading(t, &l.all, &h.seen, now)
        }
    }

    /// Have the cross painted before anybody asks for it: once as it is, and once as it is under the pointer.
    pub fn cut_cross(&mut self, side: f32, paint: impl Fn(&mut Painter, bool)) {
        let key = (side as i32, self.gfx.generation());
        if self.wall.cross.as_ref().is_some_and(|c| c.0 == key) || self.tree().is_none() {
            return;
        }
        let one = |lit| self.surface((key.0, key.0), |p| paint(p, lit));
        if let (Ok(a), Ok(b)) = (one(false), one(true)) {
            self.wall.cross = Some((key, [a, b]));
        }
    }
    /// On which picture there is a cross. From the others it goes.
    pub fn cross(&mut self, on: Option<Cross>) {
        let now = Instant::now();
        let mut there = std::mem::take(&mut self.wall.there);
        let mut news = false;
        for h in &mut there {
            let c = on.filter(|c| c.source == h.piece.source);
            if c.is_none() && h.mark.as_ref().is_none_or(|m| m.seen.to == 0.0) {
                continue;
            }
            news |= self.mark(h, c, now).unwrap_or(false);
        }
        self.wall.there = there;
        if news {
            self.publish();
        }
    }
    fn mark(&self, h: &mut Hung, c: Option<Cross>, now: Instant) -> Result<bool> {
        let (Some(l), Some(t)) = (&h.leaf, &self.tree) else { return Ok(false) };
        if let (Some(c), None, Some((_, [rest, lit]))) = (c, &h.mark, &self.wall.cross) {
            unsafe {
                let (all, under, over) = (t.dev.CreateVisual()?, t.dev.CreateVisual()?, t.dev.CreateVisual()?);
                under.SetContent(rest)?;
                over.SetContent(lit)?;
                over.cast::<IDCompositionVisual3>()?.SetOpacity2(0.0)?;
                all.AddVisual(&under, false, None)?;
                all.AddVisual(&over, true, &under)?;
                all.SetOffsetX2(h.piece.at.w - c.side - c.off)?;
                all.SetOffsetY2(c.off)?;
                all.cast::<IDCompositionVisual3>()?.SetOpacity2(0.0)?;
                l.all.AddVisual(&all, false, None)?;
                h.mark = Some(Mark { all, lit: over, at: (c.side + c.off, c.off), seen: Fade::still(0.0), light: Fade::still(0.0) });
            }
        }
        let Some(m) = &mut h.mark else { return Ok(false) };
        // It goes quicker than it comes.
        let (seen, light, time) = c.map_or((0.0, 0.0, Duration::from_millis(90)), |c| (c.seen, c.lit as u8 as f32, c.time));
        let mut news = false;
        if m.seen.to != seen {
            m.seen = Fade::new(now, m.seen.at(now), seen, Duration::ZERO, time);
            fading(t, &m.all, &m.seen, now)?;
            news = true;
        }
        if m.light.to != light {
            m.light = Fade::new(now, m.light.at(now), light, Duration::ZERO, time);
            fading(t, &m.lit, &m.light, now)?;
            news = true;
        }
        Ok(news)
    }
    /// How much of the cross can be seen on that picture, in the end.
    pub fn crossed(&self, h: isize) -> f32 {
        self.wall.there.iter().find(|t| t.piece.source == h).and_then(|t| t.mark.as_ref()).map_or(0.0, |m| m.seen.to)
    }
    /// Words that lie on the pictures, in pixels, or none.
    pub fn hint(&mut self, at: Option<Rect>, time: Duration, paint: impl FnOnce(&mut Painter)) {
        if at.is_none() && self.wall.hint.is_none() {
            return;
        }
        let new = at.and_then(|r| {
            let s = self.surface((r.w as i32, r.h as i32), paint).ok()?;
            let t = self.tree.as_ref()?;
            unsafe {
                let v = t.dev.CreateVisual().ok()?;
                v.SetContent(&s).ok()?;
                v.SetOffsetX2(r.x).ok()?;
                v.SetOffsetY2(r.y).ok()?;
                let now = Instant::now();
                fading(t, &v, &Fade::new(now, 0.0, 1.0, Duration::ZERO, time), now).ok()?;
                t.wall.AddVisual(&v, false, None).ok()?;
                Some(v)
            }
        });
        if let (Some(v), Some(t)) = (std::mem::replace(&mut self.wall.hint, new), &self.tree) {
            let _ = unsafe { t.wall.RemoveVisual(&v) };
        }
        self.publish();
    }

    /// Make up to so many of those that are missing. Says whether there are more.
    pub fn more(&mut self, most: usize) -> bool {
        let missing = |w: &Wall, p: &Piece| !w.without.contains(&p.source) && !w.there.iter().any(|t| t.piece.source == p.source);
        let next: Vec<Piece> = self.wall.wanted.iter().filter(|p| missing(&self.wall, p)).take(most).cloned().collect();
        for p in next {
            let lifted = self.wall.lifted;
            match self.hung(&p).or_else(|| if lifted { self.card(&p) } else { None }) {
                Some(mut t) => {
                    if let Some(i) = self.wall.coming.iter().position(|c| c.0 == p.source) {
                        let (m, now) = (self.wall.coming.remove(i).1, Instant::now());
                        let (a, less) = (p.at, (1.0 - SMALL) / 2.0);
                        t.way = [(a.x + a.w * less, a.x), (a.y + a.h * less, a.y), (SMALL, 1.0)].map(|(from, to)| Animated::launch(now, from, 0.0, to, Some(m.spring)));
                        t.seen = Fade::new(now, 0.0, 1.0, Duration::ZERO, m.time);
                        let _ = self.fly(&t, now);
                    }
                    self.wall.there.push(t);
                }
                None => self.wall.without.push(p.source),
            }
        }
        self.publish();
        self.wall.wanted.iter().any(|p| missing(&self.wall, p))
    }
    /// All of them can be seen now, and this one is the chosen one. It takes one picture of the screen, however many they are.
    pub fn choose(&mut self, h: Option<isize>) {
        let was = std::mem::replace(&mut self.wall.chosen, h);
        let first = !std::mem::replace(&mut self.wall.up, true);
        if let Some(t) = self.tree.as_ref().filter(|_| first) {
            let _ = unsafe { t.root.AddVisual(&t.wall, false, None) };
        }
        for t in self.wall.there.iter().filter(|t| was != h && [was, h].contains(&Some(t.piece.source)) || first && t.leaf.is_none()) {
            let _ = self.light(t);
        }
        self.publish();
    }
    /// Out of sight at once, but ready to come back.
    pub fn lower(&mut self) {
        self.wall.chosen = None;
        if !std::mem::replace(&mut self.wall.up, false) {
            return;
        }
        if let Some(t) = &self.tree {
            let _ = unsafe { t.root.RemoveVisual(&t.wall) };
        }
        for (t, _) in std::mem::take(&mut self.wall.leaving) {
            self.unhang(t);
        }
        self.wall.coming.clear();
        if std::mem::take(&mut self.wall.lifted) {
            // What is painted below stands for them again.
            let (cards, rest) = std::mem::take(&mut self.wall.there).into_iter().partition(|t| t.id == 0);
            self.wall.there = rest;
            Vec::<Hung>::into_iter(cards).for_each(|t| {
                self.wall.without.push(t.piece.source);
                self.unhang(t);
            });
        }
        self.cross(None);
        self.hint(None, Duration::ZERO, |_| ());
        for t in &self.wall.there {
            let _ = self.light(t);
        }
        self.publish();
    }
    /// Let go of all of them, and of what they were hung up with.
    pub fn clear_wall(&mut self) {
        self.take_down();
        self.wall = Wall::default();
    }
    /// Let go of all of them.
    pub fn take_down(&mut self) {
        self.lower();
        let (signs, ground, cross) = (std::mem::take(&mut self.wall.signs), self.wall.ground.take(), self.wall.cross.take());
        let old = std::mem::replace(&mut self.wall, Wall { signs, ground, cross, ..Default::default() });
        if old.there.is_empty() && old.wanted.is_empty() {
            return;
        }
        for t in old.there {
            self.unhang(t);
        }
        self.publish();
    }
    /// How many windows have a picture, and whether they can be seen.
    pub fn hanging(&self) -> (usize, bool) {
        (self.wall.there.len(), self.wall.up)
    }
    /// Until the compositor has all of it.
    #[cfg(test)]
    pub(super) fn wait(&self) {
        unsafe { self.tree.as_ref().unwrap().dev.WaitForCommitCompletion().unwrap() };
    }

    fn publish(&self) {
        if let Some(t) = &self.tree {
            // What is lost shows in `healthy`.
            let _ = unsafe { t.dev.Commit() };
        }
    }
    fn unhang(&self, h: Hung) {
        unsafe {
            if h.id != 0 {
                let _ = DwmUnregisterThumbnail(h.id);
            }
            if let (Some(l), Some(t)) = (h.leaf, &self.tree) {
                let _ = t.wall.RemoveVisual(&l.all);
            }
        }
    }
    fn hung(&mut self, p: &Piece) -> Option<Hung> {
        let (win, source) = (self.win, HWND(p.source as _));
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            let (w, h) = (size.cx as f32, size.cy as f32);
            // A window that has been minimised ever since it was opened has nothing to show but its title.
            let other = || p.minimized && (w / h / (p.at.w / p.at.h)).ln().abs() > 0.22;
            if size.cx <= 0 || size.cy <= 0 || other() {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let mut out = Hung::new(p, plain, (w, h));
            if let Some(t) = self.tree() {
                if let Some((id, v)) = visual(t, win, source, RECT { left: 0, top: 0, right: size.cx, bottom: size.cy }) {
                    let _ = DwmUnregisterThumbnail(plain);
                    out.id = id;
                    match leaf(t, Some(&v)) {
                        Ok(l) => out.leaf = Some(l),
                        Err(_) => {
                            let _ = DwmUnregisterThumbnail(id);
                            return None;
                        }
                    }
                }
            }
            self.placed(out)
        }
    }
    /// The same for a window without a picture.
    fn card(&mut self, p: &Piece) -> Option<Hung> {
        let mut out = Hung::new(p, 0, (p.at.w, p.at.h));
        out.leaf = Some(leaf(self.tree.as_ref()?, None).ok()?);
        self.placed(out)
    }
    fn placed(&mut self, mut h: Hung) -> Option<Hung> {
        match self.arrange(&mut h, None) {
            Ok(()) => Some(h),
            Err(_) => {
                self.unhang(h);
                None
            }
        }
    }
    /// Put it in its place, or on the way there.
    fn arrange(&mut self, h: &mut Hung, on: Option<(Spring, Instant)>) -> Result<()> {
        if h.id == 0 {
            h.size = (h.piece.at.w, h.piece.at.h);
        }
        let q = lay(h.piece.at, h.size);
        let place = if h.id == 0 { Some(h.piece.card.1) } else { None };
        let sign = match (&h.leaf, &h.piece.badge) {
            (Some(_), Some((b, r))) => {
                let r = place.unwrap_or(*r);
                Some((self.sign(b, r.w.round() as i32)?, r))
            }
            _ => None,
        };
        let ground = match &h.leaf {
            Some(_) if h.id == 0 => Some(self.surface((1, 1), |p| p.fill(p.area(), 0.0, h.piece.card.0))?),
            Some(_) => Some(self.ground()?),
            None => None,
        };
        // From where it can be seen now, as fast as it is, to where it is to be.
        let (a, now) = (h.piece.at, on.map_or_else(Instant::now, |o| o.1));
        let grown = h.wide / a.w;
        let from = [h.way[0].at(now), h.way[1].at(now), h.way[2].scaled(grown).at(now)];
        for ((w, (v, speed)), to) in h.way.iter_mut().zip(from).zip([a.x, a.y, 1.0]) {
            *w = Animated::launch(now, v, speed, to, on.map(|o| o.0));
        }
        h.wide = a.w;
        if let (Some(l), Some(t), Some(ground)) = (&mut h.leaf, &self.tree, ground) {
            let place = |v: &IDCompositionVisual2, r: Rect| unsafe {
                v.SetOffsetX2(r.x)?;
                v.SetOffsetY2(r.y)
            };
            let ((w, high), a) = (h.size, h.piece.at);
            let k = (q.w / w).max(q.h / high);
            corners(t, &l.boxes, (a.w, a.h), h.piece.radius)?;
            let q = q.offset(-a.x, -a.y);
            unsafe {
                l.ground.SetContent(&ground)?;
                l.ground.SetTransform2(&Matrix3x2 { M11: a.w, M12: 0.0, M21: 0.0, M22: a.h, M31: 0.0, M32: 0.0 })?;
                if let Some(m) = &h.mark {
                    place(&m.all, rect(a.w - m.at.0, m.at.1, 0.0, 0.0))?;
                }
                l.picture.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: q.x + (q.w - w * k) / 2.0, M32: q.y + (q.h - high * k) / 2.0 })?;
                if let Some(b) = l.badge.take() {
                    l.all.RemoveVisual(&b)?;
                }
                if let Some((s, r)) = sign {
                    let b = t.dev.CreateVisual()?;
                    b.SetContent(&s)?;
                    place(&b, rect((r.x - a.x).round(), (r.y - a.y).round(), r.w, r.h))?;
                    l.all.AddVisual(&b, true, &l.boxes[0])?;
                    l.badge = Some(b);
                }
            }
        }
        self.fly(h, now)?;
        self.light(h)
    }
    fn light(&self, h: &Hung) -> Result<()> {
        let bright = if self.wall.chosen == Some(h.piece.source) { 1.0 } else { h.piece.rest };
        match &h.leaf {
            Some(l) => unsafe { l.lid.cast::<IDCompositionVisual3>()?.SetOpacity2(bright) },
            None => {
                let q = lay(h.piece.at, h.size);
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY,
                    rcDestination: RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 },
                    opacity: (bright * 255.0) as u8,
                    fVisible: self.wall.up.into(),
                    ..Default::default()
                };
                unsafe { DwmUpdateThumbnailProperties(h.id, &p) }
            }
        }
    }
    /// The sign of a program, painted once however many windows it has.
    fn sign(&mut self, b: &Rc<Bitmap>, side: i32) -> Result<IDCompositionSurface> {
        let key = (b.is(), side, self.gfx.generation());
        if let Some(s) = self.wall.signs.iter().find(|s| s.0 == key) {
            return Ok(s.1.clone());
        }
        let s = self.surface((side, side), |p| p.image_fit(b, p.area(), 1.0))?;
        self.wall.signs.push((key, s.clone()));
        Ok(s)
    }
    /// One black pixel.
    fn ground(&mut self) -> Result<IDCompositionSurface> {
        let of = self.gfx.generation();
        if let Some(s) = self.wall.ground.as_ref().filter(|g| g.0 == of) {
            return Ok(s.1.clone());
        }
        let s = self.surface((1, 1), |p| p.fill(p.area(), 0.0, Color::BLACK))?;
        self.wall.ground = Some((of, s.clone()));
        Ok(s)
    }
    fn surface(&self, (w, h): (i32, i32), draw: impl FnOnce(&mut Painter)) -> Result<IDCompositionSurface> {
        let t = self.tree.as_ref().ok_or(E_FAIL)?;
        unsafe {
            let s: IDCompositionSurface = t.dev.CreateSurfaceFactory(&self.gfx.device())?.CreateSurface(w as u32, h as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: at.x as f32, M32: at.y as f32 };
            dc.SetTransform(&base);
            dc.Clear(None);
            draw(&mut Painter::new(&dc, &self.gfx, base, 1.0, (w as f32, h as f32)));
            s.EndDraw()?;
            Ok(s)
        }
    }
}

impl Hung {
    fn new(p: &Piece, id: isize, size: (f32, f32)) -> Hung {
        let way = [p.at.x, p.at.y, 1.0].map(Animated::new);
        Hung { piece: p.clone(), id, way, wide: p.at.w, seen: Fade::still(1.0), mark: None, size, leaf: None }
    }
}
/// What the other compositor does by itself with a spring, as a curve for this one. None if there is nothing to move.
fn glided(dev: &IDCompositionDesktopDevice, a: &Animated, now: Instant, eps: f32) -> Result<Option<IDCompositionAnimation>> {
    let left = a.left(now, eps).as_secs_f32();
    if left <= 0.0 {
        return Ok(None);
    }
    let n = (left / 0.012).ceil().max(2.0);
    let mut all: Vec<(f32, f32)> = (0..n as usize).map(|i| i as f32 * left / n).map(|s| (s, a.value(now + Duration::from_secs_f32(s)))).collect();
    all.push((left, a.target()));
    through(dev, &all).map(Some)
}
fn fading(t: &Tree, v: &IDCompositionVisual2, f: &Fade, now: Instant) -> Result<()> {
    let v: IDCompositionVisual3 = v.cast()?;
    let (wait, time) = (f.delay.as_secs_f32(), f.time.as_secs_f32());
    unsafe {
        if time <= 0.0 || f.from == f.to {
            return v.SetOpacity2(f.to);
        }
        let mut all = if wait > 0.0 { vec![(0.0, f.from)] } else { vec![] };
        all.extend((0..=12).map(|i| wait + time * i as f32 / 12.0).map(|s| (s, f.at(now + Duration::from_secs_f32(s)))));
        v.SetOpacity(&through(&t.dev, &all)?)
    }
}

/// Everything around a picture. Without one there is only the ground.
fn leaf(t: &Tree, v: Option<&IUnknown>) -> Result<Leaf> {
    unsafe {
        let new = || t.dev.CreateVisual();
        let picture: IDCompositionVisual2 = match v {
            Some(v) => v.cast()?,
            None => new()?,
        };
        let (all, boxes, ground, lid) = (new()?, [new()?, new()?, new()?], new()?, new()?);
        boxes[0].SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
        boxes[0].SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
        all.AddVisual(&boxes[0], false, None)?;
        boxes[0].AddVisual(&boxes[1], false, None)?;
        boxes[1].AddVisual(&boxes[2], false, None)?;
        boxes[2].AddVisual(&ground, false, None)?;
        boxes[2].AddVisual(&lid, true, &ground)?;
        lid.AddVisual(&picture, false, None)?;
        t.wall.AddVisual(&all, false, None)?;
        Ok(Leaf { all, boxes, ground, lid, picture, badge: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
    link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> BOOL);

    fn pump(time: u64) {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_millis(time) {
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&m) };
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    /// With windows of its own on a desktop nobody sees. `cargo test -p smooth-compose --profile fast wall:: -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a desktop; measures"]
    fn live_pictures_of_many_windows() {
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothPictures"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let make = |ex, style, x: i32, w: i32, h: i32| unsafe { CreateWindowExW(ex, w!("STATIC"), w!("x"), style, x, 20, w, h, None, None, None, None).unwrap() };
        let ours = make(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_NOACTIVATE, WS_POPUP, 0, 1920, 1080);
        let _ = unsafe { ShowWindow(ours, SW_SHOWNOACTIVATE) };
        let gfx = Gfx::new().unwrap();
        let sign = Bitmap::new(32, 32, vec![200; 32 * 32 * 4]);
        for n in [8usize, 15, 30] {
            let window = |i: usize| {
                let h = make(Default::default(), WS_OVERLAPPEDWINDOW, 20 * i as i32, 1280, 800);
                // Some were there and then minimised, some have never been seen.
                let _ = unsafe { ShowWindow(h, if i == 4 { SW_SHOWMINNOACTIVE } else { SW_SHOWNOACTIVATE }) };
                h
            };
            let all: Vec<HWND> = (0..n).map(window).collect();
            pump(500);
            let _ = unsafe { ShowWindow(all[3], SW_SHOWMINNOACTIVE) };
            pump(500);
            let list: Vec<Piece> = all
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    let at = rect((i % 6) as f32 * 300.0, (i / 6) as f32 * 200.0, 280.0, 175.0);
                    Piece {
                        source: h.0 as isize,
                        at,
                        radius: 8.0,
                        rest: 0.86,
                        minimized: i == 3 || i == 4,
                        badge: Some((sign.clone(), rect(at.x + 6.0, at.bottom() - 30.0, 24.0, 24.0))),
                        card: (Color::BLACK, rect(at.x + 120.0, at.y + 68.0, 40.0, 40.0)),
                    }
                })
                .collect();
            let mut t = Thumbs::new(&gfx, ours.0 as isize);
            let mut rows = ["the first four", "all of the rest", "show them", "one further", "out of sight", "let go"].map(|n| (n, vec![]));
            let mut time = |k: usize, t: &mut Thumbs, f: &dyn Fn(&mut Thumbs)| {
                pump(8);
                let begun = Instant::now();
                f(t);
                let work = begun.elapsed();
                if t.tree.is_some() {
                    t.wait();
                }
                rows[k].1.push((work.as_secs_f64() * 1e3, begun.elapsed().as_secs_f64() * 1e3));
            };
            for _ in 0..25 {
                time(0, &mut t, &|t| t.hang(list.clone(), 4, None));
                time(1, &mut t, &|t| while t.more(4) {});
                let missing = t.wall.without.clone();
                assert!(missing.iter().all(|h| *h == list[4].source), "only one that was never seen has no picture");
                assert_eq!(t.hanging(), (n - missing.len(), false));
                time(2, &mut t, &|t| t.choose(Some(list[0].source)));
                time(3, &mut t, &|t| t.choose(Some(list[1].source)));
                time(4, &mut t, &|t| t.lower());
                time(5, &mut t, &|t| t.take_down());
                assert_eq!(t.hanging(), (0, false));
            }
            println!("\n{n} windows        work: median  worst | the compositor has it: median  worst (ms)");
            for (name, v) in &mut rows {
                let mut of = |f: fn(&(f64, f64)) -> f64| {
                    v.sort_by(|a, b| f(a).total_cmp(&f(b)));
                    (f(&v[v.len() / 2]), f(&v[v.len() - 1]))
                };
                let (w, c) = (of(|x| x.0), of(|x| x.1));
                println!("{name:<16}{:>19.2} {:>6.2} | {:>31.2} {:>6.2}", w.0, w.1, c.0, c.1);
            }
            // The others stay as they are when one goes, or another place is wanted.
            t.hang(list.clone(), 99, None);
            t.choose(Some(list[0].source));
            let ids = |t: &Thumbs| t.wall.there.iter().map(|h| (h.piece.source, h.id)).collect::<std::collections::BTreeMap<_, _>>();
            let before = ids(&t);
            let mut fewer = list.clone();
            fewer.remove(1);
            fewer[2].at.x += 40.0;
            t.hang(fewer.clone(), 0, None);
            let after = ids(&t);
            assert!(after.len() == before.len() - 1 && after.iter().all(|(k, v)| before[k] == *v));
            assert!(t.hanging().1 && t.healthy());
            // While somebody looks on, one that goes fades first, and the others are on their way.
            let last = fewer.pop().unwrap();
            fewer[0].at.x += 30.0;
            t.hang(fewer.clone(), 0, Some(Moves { spring: Spring::new(26.0, 1.0), time: Duration::from_millis(100) }));
            assert!(t.wall_due(Instant::now()).is_some() && t.moves(fewer[0].source, Instant::now()) && !t.wall.there.iter().any(|h| h.piece.source == last.source));
            pump(600);
            assert!(t.wall_due(Instant::now()).is_none() && !t.moves(fewer[0].source, Instant::now()));
            t.clear_wall();
            assert_eq!(t.hanging(), (0, false));
            for h in all {
                unsafe { DestroyWindow(h).unwrap() };
            }
        }
    }
}
