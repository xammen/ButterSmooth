//! Devices shared by the whole process, and surfaces to paint on.
use crate::flick::Flicks;
use crate::painter::{Copied, Kept, Painter, Shared};
use crate::parts::Dance;
use crate::tally;
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use windows::core::*;
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::UI::Composition::*;
use windows_numerics::{Matrix3x2, Vector2};

pub struct Gfx {
    pub compositor: Compositor,
    pub factory: ID2D1Factory1,
    device: RefCell<ID2D1Device>,
    d3d: RefCell<ID3D11Device>,
    surfaces: RefCell<CompositionGraphicsDevice>,
    pub shared: Rc<Shared>,
    /// What the waves of the music go by, on all screens.
    pub dance: Dance,
    /// Another number whenever the graphics device is replaced; every surface must be painted again.
    generation: Cell<u64>,
    /// Nothing is ever painted with it; a painter wants one all the same.
    idle: RefCell<Option<ID2D1DeviceContext>>,
    /// See `cut`.
    #[allow(clippy::type_complexity)]
    pub(crate) outlines: RefCell<Vec<((u64, [u32; 4]), CompositionSurfaceBrush)>>,
    pub(crate) flicks: Flicks,
    /// The pictures that have a copy on the device.
    copies: RefCell<Vec<Weak<<Copied as std::ops::Deref>::Target>>>,
    /// What was made of drawings so far, by where they are in the program. Like the pictures it belongs to the device.
    pub(crate) drawings: RefCell<HashMap<*const u8, ID2D1SvgDocument>>,
    /// Text with symbols of several colours, painted once for each place between two pixels.
    pub(crate) symbols: RefCell<Kept>,
    /// How many surfaces there are and how many pixels they have, by the generation they were painted in.
    held: RefCell<BTreeMap<u64, (usize, u64)>>,
    /// What is on some of them, see `Layer::share`.
    known: RefCell<HashMap<u64, Weak<Sheet>>>,
}

/// Painting happens on the processor: a page is a few milliseconds of work, once, and every
/// movement after that belongs to the system compositor. A device on the graphics card paints no
/// faster and costs some 80 MB of driver memory, a dozen threads, and on laptops an awake card.
fn d3d_device() -> Result<ID3D11Device> {
    unsafe {
        let mut dev = None;
        let mut last = Error::empty();
        for kind in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
            match D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, None) {
                Ok(()) => break,
                Err(e) => last = e,
            }
        }
        dev.ok_or(last)
    }
}

/// No two devices share a number: a bitmap may outlive the one it was uploaded to, and painting with it on another fails.
fn count() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// The device takes Windows longer than all the rest, and any thread can make it.
pub struct Begun(std::thread::JoinHandle<Option<Sent>>);
struct Sent(ID3D11Device);
// Safety: it is made without `D3D11_CREATE_DEVICE_SINGLETHREADED`, so it may be used from any thread, and nobody uses it
// before it has arrived.
unsafe impl Send for Sent {}
impl Begun {
    pub fn is_ready(&self) -> bool {
        self.0.is_finished()
    }
    fn device(self) -> Option<ID3D11Device> {
        self.0.join().ok().flatten().map(|d| d.0)
    }
}

impl Gfx {
    /// Something for `with`, made while the caller does something else.
    pub fn begin() -> Begun {
        Begun(std::thread::spawn(|| d3d_device().ok().map(Sent)))
    }
    pub fn new() -> Result<Rc<Gfx>> {
        Self::with(Self::begin())
    }
    /// The calling thread needs a dispatcher queue.
    pub fn with(begun: Begun) -> Result<Rc<Gfx>> {
        unsafe {
            let compositor = Compositor::new()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d3d = begun.device().map_or_else(d3d_device, Ok)?;
            let device = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let surfaces = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)?;
            Ok(Rc::new(Gfx {
                shared: Rc::new(Shared::new(&factory)?),
                dance: Dance::new(&compositor)?,
                compositor,
                factory,
                device: RefCell::new(device),
                d3d: RefCell::new(d3d),
                surfaces: RefCell::new(surfaces),
                generation: Cell::new(count()),
                idle: RefCell::new(None),
                outlines: RefCell::default(),
                flicks: RefCell::default(),
                copies: RefCell::default(),
                drawings: RefCell::default(),
                symbols: RefCell::default(),
                held: RefCell::default(),
                known: RefCell::default(),
            }))
        }
    }
    /// Only what is needed to measure text. Mostly for tests, whose threads have not set up COM: they would share that of another thread and
    /// lose it in the middle of something when that one ends. So it is kept for good.
    pub fn fonts() -> Result<Shared> {
        unsafe {
            let _ = windows::Win32::System::Com::CoIncrementMTAUsage();
            Shared::new(&D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?)
        }
    }
    /// For surfaces that another compositor shows.
    pub(crate) fn device(&self) -> ID2D1Device {
        self.device.borrow().clone()
    }
    pub fn generation(&self) -> u64 {
        self.generation.get()
    }
    /// Call when the display changes or painting fails. Returns true when everything must be repainted.
    pub fn recover(&self) -> bool {
        unsafe {
            if self.d3d.borrow().GetDeviceRemovedReason().is_ok() {
                return false;
            }
            let made = (|| -> Result<()> {
                let d3d = d3d_device()?;
                let device = self.factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
                self.surfaces.borrow().cast::<ICompositionGraphicsDeviceInterop>()?.SetRenderingDevice(&device)?;
                *self.d3d.borrow_mut() = d3d;
                *self.device.borrow_mut() = device;
                Ok(())
            })();
            if made.is_ok() {
                self.drawings.take();
                self.generation.set(count());
            }
            made.is_ok()
        }
    }
    /// Go on with another device, and paint everything again: until then what is on show stays as it is, on the one before.
    /// Surfaces lie on sheets of several megabytes, and one that is still in use keeps its whole sheet. The parts of the bar
    /// are among them, painted at one time or another while something large was open, so nothing but this empties the sheets.
    pub fn renew(&self, begun: Begun) -> Result<()> {
        let d3d = begun.device().map_or_else(d3d_device, Ok)?;
        unsafe {
            let device = self.factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let surfaces = self.compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)?;
            (*self.surfaces.borrow_mut(), *self.device.borrow_mut(), *self.d3d.borrow_mut()) = (surfaces, device, d3d);
        }
        self.outlines.take();
        self.generation.set(count());
        self.trim();
        Ok(())
    }
    /// This picture has a copy on the device now.
    pub(crate) fn uploaded(&self, c: &Copied) {
        let mut all = self.copies.borrow_mut();
        if all.len() == all.capacity() {
            all.retain(|c| c.strong_count() > 0);
        }
        all.push(Rc::downgrade(c));
    }
    /// A surface of so many pixels, painted in this generation, takes the place of another one.
    fn count(&self, was: Option<(u64, u64)>, now: Option<(u64, u64)>) {
        let mut all = self.held.borrow_mut();
        if let Some((generation, size)) = was {
            let h = all.entry(generation).or_default();
            *h = (h.0 - 1, h.1 - size);
        }
        if let Some((generation, size)) = now {
            let h = all.entry(generation).or_default();
            *h = (h.0 + 1, h.1 + size);
        }
        all.retain(|_, h| h.0 > 0);
    }
    /// The surfaces that are there, and their pixels: those of this device, and those left on one before.
    pub fn held(&self) -> [(usize, u64); 2] {
        let sum = |now: bool| self.held.borrow().iter().filter(|h| (*h.0 == self.generation()) == now).fold((0, 0), |s, h| (s.0 + h.1 .0, s.1 + h.1 .1));
        [sum(true), sum(false)]
    }
    /// Give back memory kept for speed; called when nothing is open and nothing moves. What is painted next makes it again.
    pub fn trim(&self) {
        // The device paints on the processor, so a copy of a picture costs as much memory as the picture, and next to nothing
        // to make.
        for c in self.copies.take() {
            if let Some(c) = c.upgrade() {
                c.replace(None);
            }
        }
        self.flicks.borrow().iter().filter_map(Weak::upgrade).for_each(|f| f.trim());
        self.known.borrow_mut().retain(|_, s| s.strong_count() > 0);
        self.drawings.take();
        self.symbols.take();
        self.idle.replace(None);
        // Whole sheets of its own, on which what was closed long ago had its place.
        let _ = self.surfaces.borrow().Trim();
        unsafe {
            self.device.borrow().ClearResources(0);
            // What was let go is only gone once the device has come to it.
            if let Ok(c) = self.d3d.borrow().GetImmediateContext() {
                c.Flush();
            }
            if let Ok(d) = self.d3d.borrow().cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
    /// Something is new that no rehearsal knows of: nobody shares what was painted before this.
    pub fn forget(&self) {
        self.known.borrow_mut().clear();
    }
    pub fn layer(self: &Rc<Self>) -> Result<Layer> {
        Ok(Layer { visual: self.compositor.CreateSpriteVisual()?, brush: self.compositor.CreateSurfaceBrush()?, gfx: self.clone(), sheet: RefCell::new(None), dressed: Cell::new(false) })
    }
    /// Go through the motions of painting without a pixel, to learn what would be there. See `Marks`. Whatever returns the same
    /// number looks the same, down to the pixel; see `Layer::holds`.
    pub fn rehearse(&self, w: f32, h: f32, scale: f32, seen: Rect, draw: impl FnOnce(&mut Painter)) -> Result<u64> {
        let mut slot = self.idle.borrow_mut();
        if slot.is_none() {
            *slot = Some(unsafe { self.device.borrow().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? }.cast()?);
        }
        let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
        let mut p = Painter::new(slot.as_ref().unwrap(), self, base, scale, (w, h));
        let notes = p.dry(seen);
        draw(&mut p);
        Ok(notes.all())
    }
    /// Paint into memory instead of on screen. Pixels are premultiplied BGRA.
    pub fn offscreen(&self, w: u32, h: u32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<Vec<u8>> {
        unsafe {
            let dc = self.device.borrow().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let mut props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let size = D2D_SIZE_U { width: w, height: h };
            let target = dc.CreateBitmap(size, None, 0, &props)?;
            props.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let read = dc.CreateBitmap(size, None, 0, &props)?;
            dc.SetTarget(&target);
            dc.BeginDraw();
            dc.Clear(None);
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
            draw(&mut Painter::new(&dc, self, base, scale, (w as f32 / scale, h as f32 / scale)));
            dc.EndDraw(None, None)?;
            read.CopyFromBitmap(None, &target, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                out.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w as usize * 4));
            }
            read.Unmap()?;
            Ok(out)
        }
    }
}

/// What layers are painted on. Those that show the same share one.
struct Sheet {
    surface: CompositionDrawingSurface,
    gfx: Rc<Gfx>,
    size: Cell<(i32, i32)>,
    /// The generation it was made in, and whether anything is on it.
    of: u64,
    painted: Cell<bool>,
    /// What `Gfx::held` knows of it: the generation and the pixels.
    counted: Cell<Option<(u64, u64)>>,
    /// What is on it, as the number of its rehearsal, if somebody has said so since it was painted last.
    holds: Cell<Option<u64>>,
    /// Somebody may still show it who is no longer among those that share it.
    left: Cell<bool>,
}
impl Drop for Sheet {
    fn drop(&mut self) {
        self.gfx.count(self.counted.take(), None);
    }
}

/// A piece of painted content: one visual, one surface.
pub struct Layer {
    pub visual: SpriteVisual,
    brush: CompositionSurfaceBrush,
    gfx: Rc<Gfx>,
    sheet: RefCell<Option<Rc<Sheet>>>,
    /// The visual has its brush. Later it may lie behind a mask.
    dressed: Cell<bool>,
}

impl Layer {
    /// Paint `w`×`h` DIPs at `scale`. The surface is reused while the size stays the same.
    pub fn paint(&self, w: f32, h: f32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let px = ((w * scale).ceil().max(1.0) as i32, (h * scale).ceil().max(1.0) as i32);
        tally::add(tally::What::Paint, 1);
        tally::add(tally::What::Pixels, px.0 as u64 * px.1 as u64);
        let s = self.lay(px)?;
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = s.surface.cast()?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: at.x as f32, M32: at.y as f32 };
            dc.SetTransform(&base);
            dc.Clear(None);
            draw(&mut Painter::new(&dc, &self.gfx, base, scale, (w, h)));
            interop.EndDraw()?;
            s.painted.set(true);
            Ok(())
        }
    }
    /// Keep room for a picture of this size that is painted later. Whoever shows it already sees nothing until then.
    pub fn room(&self, w: f32, h: f32, scale: f32) -> Result<()> {
        self.lay(((w * scale).ceil().max(1.0) as i32, (h * scale).ceil().max(1.0) as i32)).map(|_| ())
    }
    /// A sheet of this size to paint on.
    fn lay(&self, px: (i32, i32)) -> Result<Rc<Sheet>> {
        let of = self.gfx.generation();
        // It may be on a device of which nothing else is left, or somebody else goes on showing what is on it.
        let mine = self.sheet.borrow().as_ref().filter(|s| s.of == of && Rc::strong_count(s) == 1 && !s.left.get()).cloned();
        let s = match mine {
            Some(s) => s,
            None => {
                self.sheet.replace(None);
                tally::add(tally::What::Surface, 1);
                let surface =
                    self.gfx.surfaces.borrow().CreateDrawingSurface(Size { Width: px.0 as f32, Height: px.1 as f32 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
                Rc::new(Sheet { surface, gfx: self.gfx.clone(), size: Cell::new(px), of, painted: Cell::new(false), counted: Cell::new(None), holds: Cell::new(None), left: Cell::new(false) })
            }
        };
        self.show(&s)?;
        s.holds.set(None);
        if s.size.get() != px {
            unsafe { s.surface.cast::<ICompositionDrawingSurfaceInterop>()?.Resize(windows::Win32::Foundation::SIZE { cx: px.0, cy: px.1 })? };
            s.size.set(px);
        }
        self.visual.SetSize(Vector2 { X: px.0 as f32, Y: px.1 as f32 })?;
        let now = Some((of, px.0 as u64 * px.1 as u64));
        self.gfx.count(s.counted.replace(now), now);
        Ok(s)
    }
    /// This is the sheet from now on.
    fn show(&self, s: &Rc<Sheet>) -> Result<()> {
        let mut slot = self.sheet.borrow_mut();
        if slot.as_ref().is_some_and(|o| Rc::ptr_eq(o, s)) {
            return Ok(());
        }
        self.brush.SetSurface(&s.surface)?;
        self.brush.SetStretch(CompositionStretch::None)?;
        self.brush.SetHorizontalAlignmentRatio(0.0)?;
        self.brush.SetVerticalAlignmentRatio(0.0)?;
        if !self.dressed.replace(true) {
            self.visual.SetBrush(&self.brush)?;
        }
        *slot = Some(s.clone());
        Ok(())
    }
    /// Somebody else has painted exactly this and shows it: then show the same. Three screens have three bars, and mostly they
    /// say the same.
    pub fn share(&self, told: u64) -> Result<bool> {
        // Whoever shows the room that was kept waits for something to be painted there.
        if self.sheet.borrow().as_ref().is_some_and(|s| !s.painted.get()) {
            return Ok(false);
        }
        let Some(s) = self.gfx.known.borrow().get(&told).and_then(Weak::upgrade) else { return Ok(false) };
        if s.holds.get() != Some(told) || s.of != self.gfx.generation() {
            return Ok(false);
        }
        self.show(&s)?;
        let (w, h) = s.size.get();
        self.visual.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
        Ok(true)
    }
    /// Paint only what lies in `part` again, on what was painted last. `draw` has the coordinates of the whole layer. Whoever shares
    /// it shows that as well: a second goes by on all screens.
    pub fn touch(&self, part: Rect, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let slot = self.sheet.borrow();
        let Some(s) = slot.as_ref() else { return Ok(()) };
        let (w, h) = s.size.get();
        if self.stale() {
            // What lies around the part is on another device, so all of it has to be painted.
            return Err(Error::empty());
        }
        let px = RECT {
            left: ((part.x * scale).floor() as i32).clamp(0, w),
            top: ((part.y * scale).floor() as i32).clamp(0, h),
            right: ((part.right() * scale).ceil() as i32).clamp(0, w),
            bottom: ((part.bottom() * scale).ceil() as i32).clamp(0, h),
        };
        if px.right <= px.left || px.bottom <= px.top {
            return Ok(());
        }
        tally::add(tally::What::Paint, 1);
        tally::add(tally::What::Pixels, (px.right - px.left) as u64 * (px.bottom - px.top) as u64);
        s.holds.set(None);
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = s.surface.cast()?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(Some(&px), &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: (at.x - px.left) as f32, M32: (at.y - px.top) as f32 };
            let of = |v: i32| v as f32 / scale;
            let mut p = Painter::new(&dc, &self.gfx, base, scale, (of(w), of(h)));
            // Beside it on the same surface may be something else.
            p.clip(rect(of(px.left), of(px.top), of(px.right - px.left), of(px.bottom - px.top)));
            dc.Clear(None);
            draw(&mut p);
            p.unclip();
            drop(p);
            interop.EndDraw()
        }
    }
    /// Pixels that scale with the visual, for things that get magnified.
    pub fn stretch(&self) -> Result<()> {
        self.brush.SetStretch(CompositionStretch::Fill)
    }
    /// The device was replaced since this was painted, or it was not painted at all.
    pub fn stale(&self) -> bool {
        self.sheet.borrow().as_ref().is_none_or(|s| s.of != self.gfx.generation() || !s.painted.get())
    }
    /// It was just painted, and that is what `Gfx::rehearse` returned for it.
    pub fn is_now(&self, told: u64) {
        if let Some(s) = &*self.sheet.borrow() {
            s.holds.set(Some(told));
            let mut known = self.gfx.known.borrow_mut();
            if known.len() == known.capacity() {
                known.retain(|told, s| s.upgrade().is_some_and(|s| s.holds.get() == Some(*told)));
            }
            known.insert(told, Rc::downgrade(s));
        }
    }
    /// Exactly this is on it already, so painting it would change nothing.
    pub fn holds(&self, told: u64) -> bool {
        self.sheet.borrow().as_ref().is_some_and(|s| s.holds.get() == Some(told)) && !self.stale()
    }
    /// Whatever is on it, the next time it is painted.
    pub fn forget(&self) {
        if let Some(s) = &*self.sheet.borrow() {
            s.holds.set(None);
        }
    }
    /// What was painted, to be shown elsewhere as well. It stays as it is once this layer has begun `afresh`.
    pub fn picture(&self) -> Option<CompositionDrawingSurface> {
        self.sheet.borrow().as_ref().map(|s| s.surface.clone())
    }
    /// Paint on something new the next time, and leave the picture to whoever still shows it.
    pub fn afresh(&self) {
        if let Some(s) = self.sheet.take() {
            s.left.set(true);
        }
    }
    pub fn brush(&self) -> &CompositionSurfaceBrush {
        &self.brush
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        self.afresh();
    }
}
