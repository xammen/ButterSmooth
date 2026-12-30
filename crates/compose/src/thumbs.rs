//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use crate::glass::{FOLDED, LATE};
use crate::Gfx;
use smooth_motion::{Animated, Fade, Spring, Stage};
use smooth_shapes::{rect, Corner, Rect};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

mod wall;
pub use wall::{Cross, Moves, Piece};

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    /// In the host, and never larger than the glass while that is on its way.
    stage: IDCompositionVisual2,
    /// Beside the host: all the windows of Alt+Tab, see `wall`.
    wall: IDCompositionVisual2,
    root: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let (root, host, stage, wall) = (dev.CreateVisual()?, dev.CreateVisual()?, dev.CreateVisual()?, dev.CreateVisual()?);
                _target.SetRoot(&root)?;
                root.AddVisual(&host, false, None)?;
                host.AddVisual(&stage, false, None)?;
                Ok(Tree { dev, host, stage, wall, root, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    /// Some window had no picture to give yet.
    pub missing: bool,
    win: HWND,
    gfx: Rc<Gfx>,
    wall: wall::Wall,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// Those that give way to others, and when they can no longer be seen.
    parting: Vec<(Pic, Instant)>,
    turn: Option<Turn>,
}

/// A live picture: of which window, where, in pixels of ours, and with which corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub source: isize,
    pub at: Rect,
    pub radius: f32,
}

/// The glass on its way to another place, from now on. What lies on it goes along and never sticks out.
pub struct Ride {
    /// After so many seconds: the glass, and the point of it that its contents hold on to.
    pub steps: Vec<(f32, Rect, (f32, f32))>,
    pub radius: f32,
    /// How long the old pictures and the new ones take to turn into each other.
    pub time: Duration,
}

/// All pictures on their way with the glass under them: 0 is in place, 1 is gone.
#[derive(Clone, Copy)]
struct Turn {
    from: f32,
    to: f32,
    start: Instant,
    time: Duration,
    at: (f32, f32),
}
impl Turn {
    fn value(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.start).as_secs_f32() / self.time.as_secs_f32();
        self.from + (self.to - self.from) * Stage::WHOLE.at(t)
    }
}

struct Pic {
    shot: Shot,
    /// The part of the place that the picture fills: all of it, unless the window has changed its shape since.
    fills: Rect,
    size: (f32, f32),
    id: isize,
    /// Only with rounded corners.
    page: Option<Page>,
}
/// What cuts the corners: three boxes in each other, see `smooth_shapes::corner`.
struct Page {
    boxes: [IDCompositionVisual2; 3],
    picture: IDCompositionVisual2,
    /// Where the glass held it when it was put there.
    hold: (f32, f32),
    /// When it begins to show, and for how long.
    fade: (Instant, Duration),
}
impl Page {
    fn seen(&self, now: Instant) -> f32 {
        let (from, time) = self.fade;
        if time.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(from).as_secs_f32() / time.as_secs_f32()).min(1.0)
    }
}

/// A curve through these values, as smooth as they are.
fn through(dev: &IDCompositionDesktopDevice, at: &[(f32, f32)]) -> Result<IDCompositionAnimation> {
    let speed = |i: usize| {
        let (a, b) = (at[i.saturating_sub(1)], at[(i + 1).min(at.len() - 1)]);
        (b.1 - a.1) / (b.0 - a.0).max(1e-4)
    };
    unsafe {
        let x = dev.CreateAnimation()?;
        for i in 1..at.len() {
            let ((t, a), (u, b)) = (at[i - 1], at[i]);
            let (s, v, w) = (u - t, speed(i - 1), speed(i));
            x.AddCubic(t as f64, a, v, (3.0 * (b - a) / s - 2.0 * v - w) / s, (2.0 * (a - b) / s + v + w) / (s * s))?;
        }
        let end = at[at.len() - 1];
        x.End(end.0 as f64, end.1)?;
        Ok(x)
    }
}

/// How the picture of a window lies in a place: it covers it, for the place has its proportions but for a pixel. If the
/// window has another shape by now, all of it is shown.
fn lay(at: Rect, (w, h): (f32, f32)) -> Rect {
    let (x, y) = (at.w / w, at.h / h);
    if x.max(y) < x.min(y) * 1.06 {
        return at;
    }
    let k = x.min(y);
    let q = at.center((w * k).round(), (h * k).round());
    rect(q.x.round(), q.y.round(), q.w, q.h)
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

impl Thumbs {
    pub fn new(gfx: &Rc<Gfx>, win: isize) -> Thumbs {
        Thumbs { missing: false, win: HWND(win as _), gfx: gfx.clone(), wall: Default::default(), tree: None, shown: vec![], parting: vec![], turn: None }
    }
    /// Whether the device behind the pictures, if there is one, still works.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    /// Whether exactly these are there, and nothing has happened to them.
    pub fn shows(&self, list: &[Shot]) -> bool {
        self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.shot == *b) && self.healthy()
    }
    /// Start afresh, after the screens or the window manager were reset.
    pub fn recover(&mut self) {
        self.clear();
        self.clear_wall();
        self.tree = None;
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.clear_wall();
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Show exactly these windows at these places. With a `ride` the pictures move along with the glass, and what is
    /// new fades in where the old fades out.
    pub fn show(&mut self, list: &[Shot], ride: Option<&Ride>) {
        if !self.healthy() {
            self.recover();
        }
        if self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.shot == *b) {
            return;
        }
        if list.is_empty() || self.leaving().is_some() {
            self.clear();
        }
        let mut rebuilt = false;
        self.apply(list, ride, true);
        loop {
            match after_commit(self.commit(ride), rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => {
                    rebuilt = true;
                    self.recover();
                    self.apply(list, None, true);
                }
                Recovery::Plain => {
                    self.recover();
                    self.apply(list, None, false);
                    break;
                }
            }
        }
    }
    fn commit(&self, ride: Option<&Ride>) -> bool {
        self.tree.as_ref().is_none_or(|t| unsafe {
            let _ = Self::hem(t, ride);
            t.dev.Commit().is_ok()
        })
    }
    fn apply(&mut self, list: &[Shot], ride: Option<&Ride>, rounded: bool) {
        let now = Instant::now();
        let mut old = std::mem::take(&mut self.shown);
        for shot in list {
            // Starting over would make it blink, so a window that is there already only gets another place.
            let pic = match old.iter().position(|p| p.shot.source == shot.source) {
                Some(i) => {
                    let mut p = old.remove(i);
                    p.shot = *shot;
                    p.fills = lay(shot.at, p.size);
                    Some(p)
                }
                None => self.add(*shot, now, ride, rounded),
            };
            if let Some(mut p) = pic {
                let _ = self.put(&mut p, ride);
                self.shown.push(p);
            }
        }
        self.missing = self.shown.len() < list.len();
        for p in old {
            match ride.filter(|r| !r.time.is_zero() && self.go(&p, r, now).is_ok()) {
                Some(r) => self.parting.push((p, now + r.time + LATE)),
                None => self.drop_pic(p),
            }
        }
    }
    /// Keep all of them on the glass.
    fn hem(t: &Tree, ride: Option<&Ride>) -> Result<()> {
        unsafe {
            let Some(r) = ride else { return t.stage.SetClip(None) };
            let clip = t.dev.CreateRectangleClip()?;
            let side = |f: fn(Rect) -> f32| through(&t.dev, &r.steps.iter().map(|s| (s.0, f(s.1))).collect::<Vec<_>>());
            clip.SetLeft(&side(|r| r.x)?)?;
            clip.SetTop(&side(|r| r.y)?)?;
            clip.SetRight(&side(|r| r.right())?)?;
            clip.SetBottom(&side(|r| r.bottom())?)?;
            round(&clip, (r.radius, r.radius))?;
            t.stage.SetClip(&clip)
        }
    }
    /// An old picture stays with the contents it belongs to and fades out with them.
    fn go(&self, p: &Pic, r: &Ride, now: Instant) -> Result<()> {
        let (Some(t), Some(page)) = (&self.tree, &p.page) else { return Err(E_FAIL.into()) };
        Self::follow(t, page, p.fills, r)?;
        let out = through(&t.dev, &[(0.0, page.seen(now)), (r.time.as_secs_f32(), 0.0)])?;
        unsafe { page.boxes[0].cast::<IDCompositionVisual3>()?.SetOpacity(&out) }
    }
    fn follow(t: &Tree, page: &Page, at: Rect, r: &Ride) -> Result<()> {
        let path = |f: &dyn Fn((f32, f32)) -> f32| through(&t.dev, &r.steps.iter().map(|s| (s.0, f(s.2))).collect::<Vec<_>>());
        unsafe {
            page.boxes[0].SetOffsetX(&path(&|p| at.x + p.0 - page.hold.0)?)?;
            page.boxes[0].SetOffsetY(&path(&|p| at.y + p.1 - page.hold.1)?)
        }
    }
    /// Go with the glass that folds up towards `at`. Says when they are gone, if there is anything to see until then.
    pub fn leave(&mut self, at: (f32, f32), time: Duration) -> Option<Instant> {
        // Without a page of its own a picture cannot fade.
        if time.is_zero() || self.shown.is_empty() || self.shown.iter().any(|p| p.page.is_none()) || self.turn(1.0, at, time).is_err() {
            self.clear();
        }
        self.leaving()
    }
    /// The glass turns around, and so do they.
    pub fn back(&mut self, time: Duration) {
        if let Some(t) = self.turn.filter(|t| t.to > 0.0) {
            if time.is_zero() || self.turn(0.0, t.at, time).is_err() {
                self.clear();
            }
        }
    }
    pub fn count(&self) -> usize {
        self.shown.len()
    }
    pub fn leaving(&self) -> Option<Instant> {
        self.turn.filter(|t| t.to > 0.0).map(|t| t.start + t.time + LATE)
    }
    /// The same curve as `Glass::fold`, in the terms of this other compositor.
    fn turn(&mut self, to: f32, at: (f32, f32), time: Duration) -> Result<()> {
        let Some(t) = &self.tree else { return Ok(()) };
        let now = Instant::now();
        let turn = Turn { from: self.turn.map_or(0.0, |t| t.value(now)), to, start: now, time, at };
        let secs = time.as_secs_f64();
        let curve = |f: &dyn Fn(f32) -> f32| -> Result<IDCompositionAnimation> {
            let (a, b, s) = (f(turn.from), f(to), secs as f32);
            unsafe {
                let x = t.dev.CreateAnimation()?;
                x.AddCubic(0.0, a, 0.0, (b - a) * 3.0 / (s * s), (a - b) * 2.0 / (s * s * s))?;
                x.End(secs, b)?;
                Ok(x)
            }
        };
        let (size, seen) = (curve(&|v| 1.0 - (1.0 - FOLDED) * v)?, curve(&|v| 1.0 - v)?);
        unsafe {
            let s = t.dev.CreateScaleTransform()?;
            s.SetCenterX2(at.0)?;
            s.SetCenterY2(at.1)?;
            s.SetScaleX(&size)?;
            s.SetScaleY(&size)?;
            t.host.SetTransform(&s)?;
            t.host.cast::<IDCompositionVisual3>()?.SetOpacity(&seen)?;
            t.dev.Commit()?;
        }
        self.turn = Some(turn);
        Ok(())
    }
    pub fn clear(&mut self) {
        self.missing = false;
        if self.shown.is_empty() && self.parting.is_empty() {
            if !self.healthy() {
                self.clear_wall();
                (self.tree, self.turn) = (None, None);
            }
            return;
        }
        let parting = std::mem::take(&mut self.parting).into_iter().map(|p| p.0);
        for p in std::mem::take(&mut self.shown).into_iter().chain(parting) {
            self.drop_pic(p);
        }
        let turned = self.turn.take().is_some();
        if let Some(t) = &self.tree {
            unsafe {
                if turned {
                    let _ = t.host.SetTransform(None);
                    let _ = t.host.cast::<IDCompositionVisual3>().and_then(|v| v.SetOpacity2(1.0));
                }
                let _ = t.stage.SetClip(None);
            }
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.clear_wall();
                self.tree = None;
            }
        }
    }
    /// Remove those that have gone. Says when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        if self.parting.iter().any(|p| now >= p.1) {
            let (gone, stay) = std::mem::take(&mut self.parting).into_iter().partition(|p| now >= p.1);
            self.parting = stay;
            for (p, _) in gone {
                self.drop_pic(p);
            }
            if let Some(t) = &self.tree {
                unsafe {
                    let _ = t.dev.Commit();
                }
            }
        }
        self.parting.iter().map(|p| p.1).min()
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(p), Some(t)) = (p.page, &self.tree) {
                let _ = t.stage.RemoveVisual(&p.boxes[0]);
            }
        }
    }
    fn add(&mut self, shot: Shot, now: Instant, ride: Option<&Ride>, rounded: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(shot.source as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            let size = (size.cx as f32, size.cy as f32);
            let mut pic = Pic { shot, fills: lay(shot.at, size), size, id: plain, page: None };
            if let (true, Some(t)) = (rounded, self.tree()) {
                if let Some((id, v)) = visual(t, win, source, whole) {
                    let fade = (now, ride.map_or(Duration::from_millis(180), |r| r.time));
                    if let Ok(page) = frame(t, &v, fade) {
                        let _ = DwmUnregisterThumbnail(plain);
                        (pic.id, pic.page) = (id, Some(page));
                        return Some(pic);
                    }
                    let _ = DwmUnregisterThumbnail(id);
                }
            }
            Some(pic)
        }
    }
    /// Bring a picture to its place, or on the way there.
    fn put(&self, p: &mut Pic, ride: Option<&Ride>) -> Result<()> {
        let q = p.fills;
        let (Some(page), Some(t)) = (&mut p.page, &self.tree) else {
            let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
            let to = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
            return unsafe { DwmUpdateThumbnailProperties(p.id, &to) };
        };
        corners(t, &page.boxes, (q.w, q.h), p.shot.radius)?;
        let (w, h) = p.size;
        let k = (q.w / w).max(q.h / h);
        unsafe {
            page.picture.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: (q.w - w * k) / 2.0, M32: (q.h - h * k) / 2.0 })?;
            match ride {
                Some(r) => {
                    page.hold = r.steps[r.steps.len() - 1].2;
                    Self::follow(t, page, q, r)
                }
                None => {
                    page.boxes[0].SetOffsetX2(q.x)?;
                    page.boxes[0].SetOffsetY2(q.y)
                }
            }
        }
    }
}

/// Cut the corners of what is in these boxes.
fn corners(t: &Tree, boxes: &[IDCompositionVisual2; 3], (w, h): (f32, f32), radius: f32) -> Result<()> {
    for (v, r) in boxes.iter().zip(Corner::new(w, h, radius).boxes()) {
        unsafe {
            let clip = t.dev.CreateRectangleClip()?;
            clip.SetLeft2(0.0)?;
            clip.SetTop2(0.0)?;
            clip.SetRight2(w)?;
            clip.SetBottom2(h)?;
            round(&clip, r)?;
            v.SetClip(&clip)?;
        }
    }
    Ok(())
}
fn round(clip: &IDCompositionRectangleClip, (x, y): (f32, f32)) -> Result<()> {
    unsafe {
        clip.SetTopLeftRadiusX2(x)?;
        clip.SetTopLeftRadiusY2(y)?;
        clip.SetTopRightRadiusX2(x)?;
        clip.SetTopRightRadiusY2(y)?;
        clip.SetBottomLeftRadiusX2(x)?;
        clip.SetBottomLeftRadiusY2(y)?;
        clip.SetBottomRightRadiusX2(x)?;
        clip.SetBottomRightRadiusY2(y)
    }
}

/// The picture of a window as something that can lie among other things.
fn visual(t: &Tree, win: HWND, source: HWND, whole: RECT) -> Option<(isize, IUnknown)> {
    const ENABLE_3D: u32 = 0x400_0000;
    let p = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
        rcDestination: whole,
        rcSource: whole,
        opacity: 255,
        fVisible: true.into(),
        ..Default::default()
    };
    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
    unsafe {
        let done = shared()?(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id);
        (done.is_ok() && !v.is_null()).then(|| (id, IUnknown::from_raw(v)))
    }
}

/// Everything around a picture. It comes up softly instead of all at once.
fn frame(t: &Tree, v: &IUnknown, fade: (Instant, Duration)) -> Result<Page> {
    unsafe {
        let picture: IDCompositionVisual2 = v.cast()?;
        let boxes = [t.dev.CreateVisual()?, t.dev.CreateVisual()?, t.dev.CreateVisual()?];
        boxes[0].SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
        boxes[0].SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
        boxes[0].AddVisual(&boxes[1], false, None)?;
        boxes[1].AddVisual(&boxes[2], false, None)?;
        boxes[2].AddVisual(&picture, false, None)?;
        let time = fade.1.as_secs_f32();
        if time > 0.0 {
            boxes[0].cast::<IDCompositionVisual3>()?.SetOpacity(&through(&t.dev, &[(0.0, 0.0), (time, 1.0)])?)?;
        }
        t.stage.AddVisual(&boxes[0], false, None)?;
        Ok(Page { boxes, picture, hold: (0.0, 0.0), fade })
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
        self.take_down();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }
}
