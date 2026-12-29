//! All the windows of Alt+Tab as live pictures. Each takes about half a millisecond, so they are made while nobody sees them yet, the first
//! ones at once and the rest a few at a time; to show them, one visual is hung up. Whoever comes too late appears where its place is.
use super::*;
use crate::painter::{Bitmap, Painter};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;
use windows::Win32::Graphics::Dxgi::Common::*;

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
}
struct Hung {
    piece: Piece,
    id: isize,
    size: (f32, f32),
    /// Only where the window manager lets pictures lie among other things. Otherwise it is all in its hands.
    leaf: Option<Leaf>,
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
    /// These windows, the most important ones first. Makes up to `most` of the pictures that are not there yet.
    pub fn hang(&mut self, list: Vec<Piece>, most: usize) {
        if !self.healthy() {
            self.recover();
        }
        let gone = |w: &Wall, h: isize| !list.iter().any(|p| p.source == h) && w.there.iter().any(|t| t.piece.source == h);
        let old: Vec<isize> = self.wall.there.iter().map(|t| t.piece.source).filter(|h| gone(&self.wall, *h)).collect();
        for h in old {
            let i = self.wall.there.iter().position(|t| t.piece.source == h).unwrap();
            let t = self.wall.there.remove(i);
            self.unhang(t);
        }
        self.wall.without.retain(|h| list.iter().any(|p| p.source == *h));
        for p in &list {
            if let Some(i) = self.wall.there.iter().position(|t| t.piece.source == p.source && !t.piece.is(p)) {
                let mut t = self.wall.there.remove(i);
                t.piece = p.clone();
                match self.arrange(&mut t) {
                    Ok(()) => self.wall.there.push(t),
                    Err(_) => self.unhang(t),
                }
            }
        }
        self.wall.wanted = list;
        self.more(most);
    }
    /// Make up to so many of those that are missing. Says whether there are more.
    pub fn more(&mut self, most: usize) -> bool {
        let missing = |w: &Wall, p: &Piece| !w.without.contains(&p.source) && !w.there.iter().any(|t| t.piece.source == p.source);
        let next: Vec<Piece> = self.wall.wanted.iter().filter(|p| missing(&self.wall, p)).take(most).cloned().collect();
        for p in next {
            match self.hung(&p) {
                Some(t) => self.wall.there.push(t),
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
        let (signs, ground) = (std::mem::take(&mut self.wall.signs), self.wall.ground.take());
        let old = std::mem::replace(&mut self.wall, Wall { signs, ground, ..Default::default() });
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
            let _ = DwmUnregisterThumbnail(h.id);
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
            let mut out = Hung { piece: p.clone(), id: plain, size: (w, h), leaf: None };
            if let Some(t) = self.tree() {
                if let Some((id, v)) = visual(t, win, source, RECT { left: 0, top: 0, right: size.cx, bottom: size.cy }) {
                    let _ = DwmUnregisterThumbnail(plain);
                    out.id = id;
                    match leaf(t, &v) {
                        Ok(l) => out.leaf = Some(l),
                        Err(_) => {
                            let _ = DwmUnregisterThumbnail(id);
                            return None;
                        }
                    }
                }
            }
            match self.arrange(&mut out) {
                Ok(()) => Some(out),
                Err(_) => {
                    self.unhang(out);
                    None
                }
            }
        }
    }
    /// Put it in its place.
    fn arrange(&mut self, h: &mut Hung) -> Result<()> {
        let q = lay(h.piece.at, h.size);
        let sign = match (&h.leaf, &h.piece.badge) {
            (Some(_), Some((b, r))) => Some((self.sign(b, r.w.round() as i32)?, *r)),
            _ => None,
        };
        let ground = match &h.leaf {
            Some(_) => Some(self.ground()?),
            None => None,
        };
        if let (Some(l), Some(t), Some(ground)) = (&mut h.leaf, &self.tree, ground) {
            let place = |v: &IDCompositionVisual2, r: Rect| unsafe {
                v.SetOffsetX2(r.x)?;
                v.SetOffsetY2(r.y)
            };
            let ((w, high), a) = (h.size, h.piece.at);
            let k = (q.w / w).max(q.h / high);
            corners(t, &l.boxes, (a.w, a.h), h.piece.radius)?;
            place(&l.all, a)?;
            let q = q.offset(-a.x, -a.y);
            unsafe {
                l.ground.SetContent(&ground)?;
                l.ground.SetTransform2(&Matrix3x2 { M11: a.w, M12: 0.0, M21: 0.0, M22: a.h, M31: 0.0, M32: 0.0 })?;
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
        let s = self.surface(side, |p| p.image_fit(b, p.area(), 1.0))?;
        self.wall.signs.push((key, s.clone()));
        Ok(s)
    }
    /// One black pixel.
    fn ground(&mut self) -> Result<IDCompositionSurface> {
        let of = self.gfx.generation();
        if let Some(s) = self.wall.ground.as_ref().filter(|g| g.0 == of) {
            return Ok(s.1.clone());
        }
        let s = self.surface(1, |p| p.fill(p.area(), 0.0, smooth_shapes::color::Color::BLACK))?;
        self.wall.ground = Some((of, s.clone()));
        Ok(s)
    }
    fn surface(&self, side: i32, draw: impl FnOnce(&mut Painter)) -> Result<IDCompositionSurface> {
        let t = self.tree.as_ref().ok_or(E_FAIL)?;
        unsafe {
            let s: IDCompositionSurface = t.dev.CreateSurfaceFactory(&self.gfx.device())?.CreateSurface(side as u32, side as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: at.x as f32, M32: at.y as f32 };
            dc.SetTransform(&base);
            dc.Clear(None);
            draw(&mut Painter::new(&dc, &self.gfx, base, 1.0, (side as f32, side as f32)));
            s.EndDraw()?;
            Ok(s)
        }
    }
}

fn leaf(t: &Tree, v: &IUnknown) -> Result<Leaf> {
    unsafe {
        let picture: IDCompositionVisual2 = v.cast()?;
        let new = || t.dev.CreateVisual();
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
                    Piece { source: h.0 as isize, at, radius: 8.0, rest: 0.86, minimized: i == 3 || i == 4, badge: Some((sign.clone(), rect(at.x + 6.0, at.bottom() - 30.0, 24.0, 24.0))) }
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
                time(0, &mut t, &|t| t.hang(list.clone(), 4));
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
            t.hang(list.clone(), 99);
            t.choose(Some(list[0].source));
            let ids = |t: &Thumbs| t.wall.there.iter().map(|h| (h.piece.source, h.id)).collect::<std::collections::BTreeMap<_, _>>();
            let before = ids(&t);
            let mut fewer = list.clone();
            fewer.remove(1);
            fewer[2].at.x += 40.0;
            t.hang(fewer, 0);
            let after = ids(&t);
            assert!(after.len() == before.len() - 1 && after.iter().all(|(k, v)| before[k] == *v));
            assert!(t.hanging().1 && t.healthy());
            t.clear_wall();
            assert_eq!(t.hanging(), (0, false));
            for h in all {
                unsafe { DestroyWindow(h).unwrap() };
            }
        }
    }
}
