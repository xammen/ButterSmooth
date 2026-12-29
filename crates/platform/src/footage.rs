// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Films and moving pictures, read and made with what Windows itself brings along: Media Foundation for the films, the picture
//! decoders for GIF and WebP. The graphics chip does the decoding and the encoding wherever it can.
//!
//! Media Foundation is missing from some editions of Windows. So it is asked for by name, and only when there is a film: then
//! the film cannot be read, and everything else is as it always was.
use crate::image::{self, Pixels};
use smooth_core::backdrop::{self as plan, Cut, Part, Round, Seen, Veil};
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::LibraryLoader::*;

/// Why nothing came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Why {
    /// It is not where it was.
    Gone,
    /// Windows cannot read it, or there is nothing in it.
    Unreadable,
    /// It could be read, but the copy could not be made.
    Unmade,
    /// Somebody has changed their mind.
    Stopped,
}
impl From<Error> for Why {
    fn from(_: Error) -> Why {
        Why::Unreadable
    }
}
type Found<T> = std::result::Result<T, Why>;

/// What a file turned out to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Info {
    /// As it is seen, turned the right way up.
    pub w: u32,
    pub h: u32,
    pub film: bool,
    /// It is made to go round by itself.
    pub round: bool,
    pub secs: f32,
    pub rate: f32,
}

// The functions of Media Foundation.

struct Mf {
    start: unsafe extern "system" fn(u32, u32) -> HRESULT,
    stop: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    kind: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT,
    buffer: unsafe extern "system" fn(u32, *mut Option<IMFMediaBuffer>) -> HRESULT,
    sample: unsafe extern "system" fn(*mut Option<IMFSample>) -> HRESULT,
    manager: unsafe extern "system" fn(*mut u32, *mut Option<IMFDXGIDeviceManager>) -> HRESULT,
    reader: unsafe extern "system" fn(PCWSTR, *mut core::ffi::c_void, *mut Option<IMFSourceReader>) -> HRESULT,
    writer: unsafe extern "system" fn(PCWSTR, *mut core::ffi::c_void, *mut core::ffi::c_void, *mut Option<IMFSinkWriter>) -> HRESULT,
}
#[allow(clippy::missing_transmute_annotations)]
fn mf() -> Result<&'static Mf> {
    static MF: std::sync::OnceLock<Option<Mf>> = std::sync::OnceLock::new();
    MF.get_or_init(|| unsafe {
        let plat = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let rw = LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        // Safety: these are the documented signatures of the functions of these names.
        macro_rules! of {
            ($d:expr, $n:literal) => {
                std::mem::transmute(GetProcAddress($d, s!($n))?)
            };
        }
        Some(Mf {
            start: of!(plat, "MFStartup"),
            stop: of!(plat, "MFShutdown"),
            attributes: of!(plat, "MFCreateAttributes"),
            kind: of!(plat, "MFCreateMediaType"),
            buffer: of!(plat, "MFCreateMemoryBuffer"),
            sample: of!(plat, "MFCreateSample"),
            manager: of!(plat, "MFCreateDXGIDeviceManager"),
            reader: of!(rw, "MFCreateSourceReaderFromURL"),
            writer: of!(rw, "MFCreateSinkWriterFromURL"),
        })
    })
    .as_ref()
    .ok_or(Error::from(E_NOTIMPL))
}
fn made<T>(f: impl FnOnce(*mut Option<T>) -> HRESULT) -> Result<T> {
    let mut v = None;
    f(&mut v).ok()?;
    v.ok_or(Error::from(E_FAIL))
}
/// Media Foundation, for as long as this is there.
struct On(&'static Mf);
impl On {
    fn new() -> Result<On> {
        let m = mf()?;
        unsafe { (m.start)(MF_VERSION, MFSTARTUP_NOSOCKET).ok()? };
        Ok(On(m))
    }
    fn attributes(&self) -> Result<IMFAttributes> {
        made(|p| unsafe { (self.0.attributes)(p, 6) })
    }
    fn kind(&self) -> Result<IMFMediaType> {
        made(|p| unsafe { (self.0.kind)(p) })
    }
}
impl Drop for On {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.0.stop)();
        }
    }
}
fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

// Reading.

/// A film that is read from front to back.
pub(crate) struct Film {
    dev: Option<ID3D11Device>,
    r: IMFSourceReader,
    /// How the pictures arrive. They are upright already, whichever way the camera was held.
    w: u32,
    h: u32,
    stride: i32,
    // What it needs until the end, last.
    _manager: Option<IMFDXGIDeviceManager>,
    _on: On,
}
/// Quarter turns to the right that somebody holding the camera upright expects.
fn quarters(t: &IMFMediaType) -> u32 {
    unsafe { t.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) / 90 % 4 }
}
impl Film {
    fn open(path: &str, on_chip: bool) -> Result<(Film, Info)> {
        unsafe {
            let on = On::new()?;
            let a = on.attributes()?;
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let (manager, dev) = if on_chip { chip(&on).ok() } else { None }.unzip();
            if let Some(m) = &manager {
                a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, m)?;
            }
            let name = HSTRING::from(path);
            let r: IMFSourceReader = made(|p| (on.0.reader)(PCWSTR(name.as_ptr()), a.as_raw(), p))?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            r.SetStreamSelection(VIDEO, true)?;
            let t = r.GetNativeMediaType(VIDEO, 0)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (mut w, mut h) = ((size >> 32) as u32, size as u32);
            let rate = t.GetUINT64(&MF_MT_FRAME_RATE).ok().filter(|r| *r as u32 > 0).map_or(30.0, |r| (r >> 32) as f32 / r as u32 as f32);
            // Some films have pixels that are not square.
            if let Some(p) = t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).ok().filter(|p| *p as u32 > 0 && *p >> 32 > 0 && *p >> 32 != *p & 0xffff_ffff) {
                w = (w as f64 * (p >> 32) as f64 / (p as u32) as f64).round() as u32;
            }
            let turned = quarters(&t) % 2 == 1;
            if w == 0 || h == 0 {
                return Err(E_FAIL.into());
            }
            let v = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok();
            let secs = v.and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f32 / 1e7;
            if turned {
                (w, h) = (h, w);
            }
            Ok((Film { dev, r, w, h, stride: 0, _manager: manager, _on: on }, Info { w, h, film: true, round: false, secs, rate }))
        }
    }
    /// For the screen: its pictures stay with the graphics chip, in a way that can be put on a surface as it is.
    pub(crate) fn to_show(path: &str, w: u32, h: u32) -> Result<Film> {
        let (mut f, _) = Film::open(path, true)?;
        f.arrive(w, h, &MFVideoFormat_ARGB32)?;
        Ok(f)
    }
    pub(crate) fn device(&self) -> Option<&ID3D11Device> {
        self.dev.as_ref()
    }
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
    /// The pictures come in this size, whole ones.
    fn sized(&mut self, w: u32, h: u32) -> Result<()> {
        self.arrive(w, h, &MFVideoFormat_RGB32)
    }
    fn arrive(&mut self, w: u32, h: u32, how: &GUID) -> Result<()> {
        unsafe {
            let set = |w: u32, h: u32, sub: &GUID| {
                let t = self._on.kind()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                self.r.SetCurrentMediaType(VIDEO, None, &t)
            };
            let even = |v: u32| (v.max(16) + 1) & !1;
            set(even(w), even(h), how).or_else(|_| set(even(self.w), even(self.h), how))?;
            self.settle()
        }
    }
    fn settle(&mut self) -> Result<()> {
        unsafe {
            let t = self.r.GetCurrentMediaType(VIDEO)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            (self.w, self.h) = ((size >> 32) as u32, size as u32);
            self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(self.w as i32 * 4, |s| s as i32);
            Ok(())
        }
    }
    pub(crate) fn seek(&self, secs: f32) -> Result<()> {
        unsafe { self.r.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from((secs.max(0.0) as f64 * 1e7) as i64)) }
    }
    /// The next one, still where the chip has put it, and when it is shown.
    pub(crate) fn next(&mut self) -> Result<Option<(f32, IMFSample)>> {
        loop {
            let (mut flags, mut at, mut s) = (0u32, 0i64, None);
            unsafe { self.r.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut s))? };
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.settle()?;
            }
            if let Some(s) = s {
                return Ok(Some((at as f32 / 1e7, s)));
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                return Ok(None);
            }
        }
    }
    /// How many pictures a second there really are. Some files say something else than they do.
    fn pace(&mut self, said: f32) -> Result<f32> {
        let mut at = vec![];
        while at.len() < 7 {
            let Some((t, _)) = self.next()? else { break };
            at.push(t);
        }
        let (n, span) = (at.len() as f32 - 1.0, at.last().unwrap_or(&0.0) - at.first().unwrap_or(&0.0));
        Ok(if n >= 2.0 && span > 0.0 { (n / span).round() } else { said })
    }
    fn pixels(&self, s: &IMFSample) -> Result<Pixels> {
        unsafe {
            let b = s.ConvertToContiguousBuffer()?;
            let (row, h) = (self.w as usize * 4, self.h as usize);
            let mut bgra = vec![0u8; row * h];
            let mut take = |p: *const u8, pitch: isize| {
                for (y, line) in bgra.chunks_exact_mut(row).enumerate() {
                    // Safety: the buffer has `h` rows of at least `row` bytes, `pitch` apart.
                    line.copy_from_slice(std::slice::from_raw_parts(p.offset(y as isize * pitch), row));
                }
            };
            if let Ok(b2) = b.cast::<IMF2DBuffer>() {
                let (mut p, mut pitch) = (std::ptr::null_mut(), 0);
                b2.Lock2D(&mut p, &mut pitch)?;
                take(p, pitch as isize);
                b2.Unlock2D()?;
            } else {
                let (mut p, mut len) = (std::ptr::null_mut(), 0);
                b.Lock(&mut p, None, Some(&mut len))?;
                let pitch = self.stride.unsigned_abs() as usize;
                if len as usize >= pitch * (h - 1) + row {
                    if self.stride < 0 {
                        take(p.add(pitch * (h - 1)), -(pitch as isize));
                    } else {
                        take(p, pitch as isize);
                    }
                }
                b.Unlock()?;
            }
            bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
            Ok(Pixels { w: self.w, h: self.h, bgra })
        }
    }
}
/// The graphics chip, only for this film.
fn chip(on: &On) -> Result<(IMFDXGIDeviceManager, ID3D11Device)> {
    unsafe {
        let mut dev = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        D3D11CreateDevice(None::<&IDXGIAdapter>, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
        let dev: ID3D11Device = dev.ok_or(Error::from(E_FAIL))?;
        let _ = dev.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let mut token = 0;
        let m: IMFDXGIDeviceManager = made(|p| (on.0.manager)(&mut token, p))?;
        m.ResetDevice(&dev, token)?;
        Ok((m, dev))
    }
}

/// A GIF or a WebP that moves. Each of its pictures is only what has changed, laid over the ones before.
struct Moving {
    f: IWICImagingFactory,
    d: IWICBitmapDecoder,
    webp: bool,
    canvas: Pixels,
    /// As it was before the last one, for those that ask to be taken away again.
    before: Option<Vec<u8>>,
    /// Which part is cleared before the next one.
    clear: Option<(u32, u32, u32, u32)>,
    next: u32,
    count: u32,
    at: f32,
}
fn number(m: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u32> {
    unsafe {
        let mut v = PROPVARIANT::default();
        m.GetMetadataByName(name, &mut v).ok()?;
        u32::try_from(&v).ok().or_else(|| v.to_string().parse().ok())
    }
}
/// What everybody plays instead of times that are no times.
fn lasting(hundredths: f32) -> f32 {
    if hundredths < 1.5 {
        0.1
    } else {
        hundredths / 100.0
    }
}
impl Moving {
    /// Only if there is more than one picture in it.
    fn open(path: &str) -> Result<Option<Moving>> {
        unsafe {
            let f = image::wic()?;
            let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let kind = d.GetContainerFormat()?;
            let webp = kind == GUID_ContainerFormatWebp;
            let count = d.GetFrameCount()?;
            if !(webp || kind == GUID_ContainerFormatGif) || count < 2 {
                return Ok(None);
            }
            let (mut w, mut h) = (0, 0);
            d.GetFrame(0)?.GetSize(&mut w, &mut h)?;
            if !webp {
                if let Ok(m) = d.GetMetadataQueryReader() {
                    w = number(&m, w!("/logscrdesc/Width")).filter(|v| *v > 0).unwrap_or(w);
                    h = number(&m, w!("/logscrdesc/Height")).filter(|v| *v > 0).unwrap_or(h);
                }
            }
            if w == 0 || h == 0 || w as u64 * h as u64 > 64_000_000 {
                return Err(E_FAIL.into());
            }
            let canvas = Pixels { w, h, bgra: vec![0; (w * h * 4) as usize] };
            Ok(Some(Moving { f, d, webp, canvas, before: None, clear: None, next: 0, count, at: 0.0 }))
        }
    }
    fn lasts(&self, i: u32) -> f32 {
        let m = unsafe { self.d.GetFrame(i).and_then(|f| f.GetMetadataQueryReader()) };
        let Ok(m) = m else { return 0.1 };
        if self.webp {
            number(&m, w!("/ANMF/FrameDuration")).or_else(|| number(&m, w!("/{ushort=1}"))).map_or(0.1, |ms| lasting(ms as f32 / 10.0))
        } else {
            lasting(number(&m, w!("/grctlext/Delay")).unwrap_or(0) as f32)
        }
    }
    fn info(&self) -> Info {
        let secs: f32 = (0..self.count).map(|i| self.lasts(i)).sum();
        Info { w: self.canvas.w, h: self.canvas.h, film: true, round: true, secs, rate: self.count as f32 / secs.max(0.01) }
    }
    /// The next one is on the canvas, and when it is shown.
    fn next(&mut self) -> Result<Option<f32>> {
        if self.next >= self.count {
            return Ok(None);
        }
        let i = self.next;
        self.next += 1;
        let at = self.at;
        self.at += self.lasts(i);
        unsafe {
            let fr = self.d.GetFrame(i)?;
            let p = image::copy_out(&self.f, &fr.cast()?, 0)?;
            let (cw, ch) = (self.canvas.w, self.canvas.h);
            if self.webp && (p.w, p.h) == (cw, ch) {
                // Windows has laid them over each other already.
                self.canvas = p;
                return Ok(Some(at));
            }
            if let Some(b) = self.before.take() {
                self.canvas.bgra = b;
            }
            if let Some((x, y, w, h)) = self.clear.take() {
                for row in y..(y + h).min(ch) {
                    let a = ((row * cw + x.min(cw)) * 4) as usize;
                    self.canvas.bgra[a..a + ((x + w).min(cw).saturating_sub(x) * 4) as usize].fill(0);
                }
            }
            let m = fr.GetMetadataQueryReader().ok();
            let of = |n: PCWSTR| m.as_ref().and_then(|m| number(m, n)).unwrap_or(0);
            let (x, y) = (of(w!("/imgdesc/Left")).min(cw), of(w!("/imgdesc/Top")).min(ch));
            match of(w!("/grctlext/Disposal")) {
                2 => self.clear = Some((x, y, p.w, p.h)),
                3 => self.before = Some(self.canvas.bgra.clone()),
                _ => {}
            }
            for row in 0..p.h.min(ch - y) {
                let n = p.w.min(cw - x) as usize;
                let from = &p.bgra[(row * p.w * 4) as usize..][..n * 4];
                let to = &mut self.canvas.bgra[(((y + row) * cw + x) * 4) as usize..][..n * 4];
                for (a, b) in to.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0) {
                    if b[3] > 127 {
                        *a = *b;
                    }
                }
            }
            Ok(Some(at))
        }
    }
}

// Writing.

/// A small silent film: H.264, by the graphics chip if it can.
struct Writer {
    w: usize,
    h: usize,
    rate: f32,
    n: i64,
    out: IMFSinkWriter,
    on: On,
}
impl Writer {
    fn new(path: &Path, w: u32, h: u32, rate: f32, on_chip: bool) -> Result<Writer> {
        unsafe {
            let on = On::new()?;
            let a = on.attributes()?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, on_chip as u32)?;
            a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let name = HSTRING::from(path.as_os_str());
            let out: IMFSinkWriter = made(|p| (on.0.writer)(PCWSTR(name.as_ptr()), std::ptr::null_mut(), a.as_raw(), p))?;
            let kind = |sub: &GUID| {
                let t = on.kind()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair((rate * 1000.0).round() as u32, 1000))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok::<_, Error>(t)
            };
            let t = kind(&MFVideoFormat_H264)?;
            t.SetUINT32(&MF_MT_AVG_BITRATE, ((w * h) as f32 * rate * 0.25).max(800_000.0) as u32)?;
            t.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            out.AddStream(&t)?;
            let t = kind(&MFVideoFormat_NV12)?;
            t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
            out.SetInputMediaType(0, &t, None)?;
            out.BeginWriting()?;
            Ok(Writer { w: w as usize, h: h as usize, rate, n: 0, out, on })
        }
    }
    fn add(&mut self, bgra: &[u8]) -> Result<()> {
        let size = self.w * self.h * 3 / 2;
        unsafe {
            let b: IMFMediaBuffer = made(|p| (self.on.0.buffer)(size as u32, p))?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            // Safety: the buffer was made with this size, and is locked.
            nv12(bgra, self.w, self.h, std::slice::from_raw_parts_mut(p, size));
            b.Unlock()?;
            b.SetCurrentLength(size as u32)?;
            let s: IMFSample = made(|p| (self.on.0.sample)(p))?;
            s.AddBuffer(&b)?;
            let at = |n: i64| (n as f64 * 1e7 / self.rate as f64).round() as i64;
            s.SetSampleTime(at(self.n))?;
            s.SetSampleDuration(at(self.n + 1) - at(self.n))?;
            self.n += 1;
            self.out.WriteSample(0, &s)
        }
    }
    fn done(self) -> Result<()> {
        unsafe { self.out.Finalize() }
    }
}
/// BT.709, as films have it.
fn nv12(bgra: &[u8], w: usize, h: usize, out: &mut [u8]) {
    let (luma, chroma) = out.split_at_mut(w * h);
    for (o, p) in luma.iter_mut().zip(bgra.as_chunks::<4>().0) {
        *o = ((p[2] as i32 * 11966 + p[1] as i32 * 40254 + p[0] as i32 * 4064 + (16 << 16) + 32768) >> 16) as u8;
    }
    let px = bgra.as_chunks::<4>().0;
    for (y, row) in chroma.chunks_exact_mut(w).enumerate().take(h / 2) {
        for x in 0..w / 2 {
            let at = y * 2 * w + x * 2;
            let four = [px[at], px[at + 1], px[at + w], px[at + w + 1]];
            let [b, g, r] = [0, 1, 2].map(|c| four.iter().map(|p| p[c] as i32).sum::<i32>());
            row[x * 2] = ((b * 28784 - r * 6596 - g * 22188 + (512 << 16) + (2 << 16)) >> 18).clamp(16, 240) as u8;
            row[x * 2 + 1] = ((r * 28784 - g * 26145 - b * 2639 + (512 << 16) + (2 << 16)) >> 18).clamp(16, 240) as u8;
        }
    }
}

// What the rest of the program asks for.

fn there(path: &str) -> Found<()> {
    if Path::new(path).is_file() {
        Ok(())
    } else {
        Err(Why::Gone)
    }
}
enum Any {
    Film(Box<Film>, Info),
    Moving(Box<Moving>, Info),
    Picture(Info),
}
fn open(path: &str) -> Found<Any> {
    there(path)?;
    // Whatever Windows can open as a picture is one. Films are none of these.
    match Moving::open(path) {
        Ok(Some(m)) => {
            let i = m.info();
            Ok(Any::Moving(Box::new(m), i))
        }
        Ok(None) => {
            let (w, h) = image::size(path)?;
            Ok(Any::Picture(Info { w, h, ..Default::default() }))
        }
        Err(_) => {
            let (f, i) = Film::open(path, true).or_else(|_| Film::open(path, false))?;
            if i.secs < 0.05 {
                return Err(Why::Unreadable);
            }
            Ok(Any::Film(Box::new(f), i))
        }
    }
}
/// What it is, and a picture of it, the first one of a film, whose longer side has `max` pixels at most.
pub fn look(path: &str, max: u32) -> Found<(Info, Pixels)> {
    let fits = |i: &Info| {
        let k = (max as f32 / i.w.max(i.h) as f32).min(1.0);
        ((i.w as f32 * k) as u32, (i.h as f32 * k) as u32)
    };
    match open(path)? {
        Any::Picture(i) => Ok((i, opaque(image::upright(path, max)?))),
        Any::Moving(mut m, i) => {
            m.next()?.ok_or(Why::Unreadable)?;
            let (w, h) = fits(&i);
            Ok((i, opaque(fit(&m.canvas, (0, 0, i.w, i.h), w.max(1), h.max(1)))))
        }
        Any::Film(mut f, i) => {
            let (w, h) = fits(&i);
            f.sized(w, h)?;
            let (_, s) = f.next()?.ok_or(Why::Unreadable)?;
            Ok((i, f.pixels(&s)?))
        }
    }
}
/// `n` pictures of a film from its beginning to its end, each as high as this. One after the other, as they are found.
pub fn strip(path: &str, n: usize, h: u32, mut each: impl FnMut(usize, Pixels) -> bool) -> Found<()> {
    match open(path)? {
        Any::Picture(_) => {}
        Any::Moving(mut m, i) => {
            let w = (h * i.w / i.h).max(1);
            let mut k = 0;
            while let Some(at) = m.next()? {
                while k < n && at + m.lasts(m.next - 1) > i.secs * (k as f32 + 0.5) / n as f32 {
                    if !each(k, opaque(fit(&m.canvas, (0, 0, i.w, i.h), w, h))) {
                        return Err(Why::Stopped);
                    }
                    k += 1;
                }
            }
        }
        Any::Film(mut f, i) => {
            f.sized(h * i.w / i.h, h)?;
            for k in 0..n {
                // The nearest whole picture before that is near enough, and there at once.
                f.seek(i.secs * (k as f32 + 0.5) / n as f32)?;
                if let Some((_, s)) = f.next()? {
                    if !each(k, f.pixels(&s)?) {
                        return Err(Why::Stopped);
                    }
                }
            }
        }
    }
    Ok(())
}
fn opaque(mut p: Pixels) -> Pixels {
    p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    p
}
/// This part of it in this size. Every pixel is the mean of what it stands for, and between pixels it goes over softly.
pub fn fit(p: &Pixels, (x, y, w, h): (u32, u32, u32, u32), ow: u32, oh: u32) -> Pixels {
    if (w, h) == (ow, oh) {
        return p.crop((x, y, w, h));
    }
    /// Which pixels count, and how much, for each one along a line.
    fn weights(from: u32, len: u32, all: u32, out: u32) -> Vec<(usize, Vec<f32>)> {
        let step = len as f32 / out as f32;
        let reach = step.max(1.0);
        (0..out)
            .map(|i| {
                let mid = from as f32 + (i as f32 + 0.5) * step - 0.5;
                let (a, b) = ((mid - reach).ceil().max(from as f32) as usize, ((mid + reach).floor() as usize).min((from + len).min(all) as usize - 1));
                let mut v: Vec<f32> = (a..=b.max(a)).map(|s| (1.0 - (s as f32 - mid).abs() / reach).max(0.0) + 1e-6).collect();
                let sum: f32 = v.iter().sum();
                v.iter_mut().for_each(|v| *v /= sum);
                (a, v)
            })
            .collect()
    }
    let (cols, rows) = (weights(x, w, p.w, ow), weights(y, h, p.h, oh));
    let first = rows.first().map_or(0, |r| r.0);
    let last = rows.last().map_or(0, |r| r.0 + r.1.len());
    let line = |sy: usize| {
        let row = &p.bgra[sy * p.w as usize * 4..][..p.w as usize * 4];
        cols.iter()
            .map(|(a, v)| v.iter().zip(row[a * 4..].as_chunks::<4>().0).fold([0.0f32; 4], |s, (k, q)| [s[0] + k * q[0] as f32, s[1] + k * q[1] as f32, s[2] + k * q[2] as f32, s[3] + k * q[3] as f32]))
            .collect::<Vec<_>>()
    };
    let lines: Vec<Vec<[f32; 4]>> = (first..last).map(line).collect();
    let mut bgra = Vec::with_capacity((ow * oh * 4) as usize);
    for (a, v) in &rows {
        #[allow(clippy::needless_range_loop)]
        for i in 0..ow as usize {
            let s = v.iter().enumerate().fold([0.0f32; 4], |s, (j, k)| {
                let q = lines[a - first + j][i];
                [s[0] + k * q[0], s[1] + k * q[1], s[2] + k * q[2], s[3] + k * q[3]]
            });
            bgra.extend(s.map(|v| (v + 0.5) as u8));
        }
    }
    Pixels { w: ow, h: oh, bgra }
}

/// What is to be made of it.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    pub cut: Cut,
    pub part: Part,
    /// How wide the band is on the finest of the screens, in pixels.
    pub wide: u32,
}
impl Order {
    fn size(&self, i: &Info) -> (u32, u32) {
        // Nothing gets better by being larger than it was.
        let (_, _, cw, _) = self.cut.pixels(i.w, i.h);
        let w = self.wide.min(cw.max(plan::W as u32)).max(64) & !1;
        (w, ((w as f32 * plan::H / plan::W).round() as u32 + 1) & !1)
    }
    /// How large all of it has to be so that the cut has enough pixels, never larger than it is.
    fn whole(&self, i: &Info, w: u32) -> (u32, u32) {
        let (_, _, cw, _) = self.cut.pixels(i.w, i.h);
        let k = (w as f32 / cw as f32).min(1.0);
        (((i.w as f32 * k).ceil() as u32).max(16), ((i.h as f32 * k).ceil() as u32).max(16))
    }
}
/// The copy that Start shows: cut, small, and going round without an end. `told` hears how much is done, and says whether to
/// go on. Nothing is left behind if it does not work out.
pub fn make(path: &str, order: &Order, still: &Path, film: &Path, told: &mut dyn FnMut(f32) -> bool) -> Found<(Info, Veil)> {
    let r = make_it(path, order, still, film, true, told).or_else(|e| if e == Why::Unmade { make_it(path, order, still, film, false, told) } else { Err(e) });
    if r.is_err() {
        let _ = (std::fs::remove_file(still), std::fs::remove_file(film));
    }
    r
}
fn make_it(path: &str, order: &Order, still: &Path, film: &Path, on_chip: bool, told: &mut dyn FnMut(f32) -> bool) -> Found<(Info, Veil)> {
    let unmade = |_: Error| Why::Unmade;
    let mut seen = Seen::default();
    let mut source = open(path)?;
    let i = match &source {
        Any::Picture(i) | Any::Moving(_, i) | Any::Film(_, i) => *i,
    };
    let (w, h) = order.size(&i);
    let whole = order.whole(&i, w);
    if let Any::Picture(_) = source {
        let p = image::upright(path, whole.0.max(whole.1))?;
        let p = opaque(fit(&p, order.cut.pixels(p.w, p.h), w, h));
        seen.add(&p.bgra, w as usize, h as usize);
        image::save_jpg(still, &p, 0.92).map_err(unmade)?;
        return Ok((i, seen.veil()));
    }
    let part = order.part.kept(i.secs);
    let all = i.round && part.from <= 0.01 && part.to >= i.secs - 0.01;
    let mut rate = i.rate;
    if let Any::Film(f, _) = &mut source {
        f.sized(whole.0, whole.1)?;
        if rate < 24.0 {
            rate = f.pace(rate)?;
        }
        f.seek(part.from)?;
    }
    let round = Round::new(part, rate, all);
    let total = round.count + round.fade;
    let mut out = Writer::new(film, w, h, round.rate, on_chip).map_err(unmade)?;
    let (mut begin, mut last): (Vec<Vec<u8>>, Option<Vec<u8>>) = (vec![], None);
    let mut done = 0;
    // Every picture of the part, in its order, at the pace of the copy.
    let mut take = |p: Vec<u8>, times: usize| -> Found<bool> {
        for _ in 0..times {
            if done < round.fade {
                begin.push(p.clone());
            } else {
                let mut p = p.clone();
                let n = done - round.fade;
                if let Some((j, much)) = round.at(n).1 {
                    plan::blend(&mut p, &begin[j], much);
                }
                if n == 0 {
                    let first = Pixels { w, h, bgra: p.clone() };
                    image::save_jpg(still, &first, 0.92).map_err(unmade)?;
                }
                seen.add(&p, w as usize, h as usize);
                out.add(&p).map_err(unmade)?;
            }
            done += 1;
        }
        if !told(done as f32 / total as f32) {
            return Err(Why::Stopped);
        }
        Ok(done < total)
    };
    // How many of the copy's pictures come before this moment.
    let until = |at: f32| (((at - part.from) * round.rate - 0.05).ceil().max(0.0) as usize).min(total);
    let mut given = 0;
    match &mut source {
        Any::Film(f, _) => {
            // A picture is shown until the next one comes.
            let mut held: Option<IMFSample> = None;
            let cut = |f: &Film, s: &IMFSample| -> Found<Vec<u8>> {
                let p = f.pixels(s)?;
                Ok(fit(&p, order.cut.pixels(p.w, p.h), w, h).bgra)
            };
            while let Some((at, s)) = f.next()? {
                let n = until(at);
                if n > given {
                    let times = n - given;
                    given = n;
                    // One that comes late is also the one before it.
                    let p = cut(f, held.as_ref().unwrap_or(&s))?;
                    let more = take(p.clone(), times)?;
                    last = Some(p);
                    if !more {
                        break;
                    }
                }
                held = Some(s);
            }
            if let Some(s) = held.filter(|_| given < total) {
                last = Some(cut(f, &s)?);
            }
        }
        Any::Moving(m, _) => {
            let mut held: Option<Vec<u8>> = None;
            while let Some(at) = m.next()? {
                let n = until(at);
                if let Some(p) = held.take().filter(|_| n > given) {
                    if !take(p, n - given)? {
                        given = n;
                        break;
                    }
                    given = n;
                }
                let end = at + m.lasts(m.next - 1);
                if end >= part.from {
                    held = Some(opaque(fit(&m.canvas, order.cut.pixels(i.w, i.h), w, h)).bgra);
                }
            }
            last = held.or(last);
        }
        Any::Picture(_) => {}
    }
    // The last one stays until the end.
    if given < total {
        take(last.ok_or(Why::Unreadable)?, total - given)?;
    }
    out.done().map_err(unmade)?;
    Ok((i, seen.veil()))
}
/// All of a GIF or a WebP as a film, since only a film can be played while somebody cuts it.
pub fn playable(path: &str, to: &Path, max: u32, told: &mut dyn FnMut(f32) -> bool) -> Found<()> {
    let Any::Moving(mut m, i) = open(path)? else { return Err(Why::Unreadable) };
    let k = (max as f32 / i.w.max(i.h) as f32).min(1.0);
    let even = |v: u32| (((v as f32 * k) as u32).max(64) + 1) & !1;
    let (w, h) = (even(i.w), even(i.h));
    let rate = i.rate.clamp(5.0, plan::RATE);
    let mut out = Writer::new(to, w, h, rate, true).or_else(|_| Writer::new(to, w, h, rate, false)).map_err(|_| Why::Unmade)?;
    let mut n = 0;
    while let Some(at) = m.next()? {
        let p = opaque(fit(&m.canvas, (0, 0, i.w, i.h), w, h));
        let end = ((at + m.lasts(m.next - 1)) * rate).round() as usize;
        while n < end {
            out.add(&p.bgra).map_err(|_| Why::Unmade)?;
            n += 1;
        }
        if !told(at / i.secs) {
            drop(out);
            let _ = std::fs::remove_file(to);
            return Err(Why::Stopped);
        }
    }
    out.done().map_err(|_| Why::Unmade)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::save_png;
    use crate::projector::{ask, Ask, Say, HERE};
    use smooth_core::backdrop::{Cut, H, W};
    use std::path::PathBuf;
    use std::sync::atomic::Ordering::Relaxed;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buttersmooth-footage-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn hear(a: Ask) -> Vec<Say> {
        HERE.store(true, Relaxed);
        let mut all = vec![];
        ask(a, &mut |s, _| {
            all.push(s);
            true
        });
        all
    }
    #[test]
    fn what_cannot_be_read_says_so() {
        let dir = place("broken");
        for name in ["a.jpg", "a.gif", "a.webp", "a.mp4", "a.mkv", "a.txt", "empty.png"] {
            let path = dir.join(name);
            std::fs::write(&path, if name.starts_with('a') { &b"this is neither a picture nor a film"[..] } else { &[] }).unwrap();
            let look = Ask::Look { path: path.to_string_lossy().into(), max: 800, strip: 4, high: 40, film: dir.join("f.mp4") };
            assert!(matches!(hear(look)[..], [Say::Not { why: Why::Unreadable }]), "{name}");
        }
        let gone = dir.join("gone.jpg").to_string_lossy().into_owned();
        let look = Ask::Look { path: gone.clone(), max: 800, strip: 4, high: 40, film: dir.join("f.mp4") };
        assert!(matches!(hear(look)[..], [Say::Not { why: Why::Gone }]));
        // The same when the source goes away between the two.
        let make = Ask::Make { path: gone, cut: Cut::default(), part: Part::default(), wide: 720, still: dir.join("s.jpg"), film: dir.join("s.mp4") };
        assert!(matches!(hear(make)[..], [Say::Not { why: Why::Gone }]) && !dir.join("s.jpg").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
    /// The left half is red and the right one blue; of a picture this wide only the part that was chosen is kept.
    #[test]
    fn the_copy_is_the_part_that_was_chosen() {
        // Alone it stands on a thread nobody has started COM on.
        _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let dir = place("copy");
        let (w, h) = (2000u32, 300u32);
        let bgra = (0..w * h).flat_map(|i| if i % w < w / 2 { [0, 0, 220, 255] } else { [220, 0, 0, 255] }).collect();
        let path = dir.join("wide.png");
        save_png(&path, &Pixels { w, h, bgra }).unwrap();
        for (x, red) in [(0.0, true), (1.0, false)] {
            let cut = Cut { x, ..Cut::default() }.kept((w as f32, h as f32));
            let still = dir.join("still.jpg");
            let all = hear(Ask::Make { path: path.to_string_lossy().into(), cut, part: Part::default(), wide: 720, still: still.clone(), film: dir.join("still.mp4") });
            assert!(matches!(all.last(), Some(Say::Made { info, .. }) if !info.film));
            let p = crate::image::load(&still.to_string_lossy(), 0).unwrap();
            assert_eq!((p.w, p.h), (W as u32, H as u32));
            assert!(p.bgra.as_chunks::<4>().0.iter().all(|q| (q[2] > 150) == red && (q[0] > 150) != red), "{x}");
        }
        assert!(!dir.join("still.mp4").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
