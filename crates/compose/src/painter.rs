//! A small vocabulary for drawing interface: rounded boxes, text, icons, rings, charts.
//! All coordinates are device-independent pixels.
use crate::gfx::Gfx;
use smooth_shapes::color::{bent, Color};
use smooth_shapes::corner::outline;
use smooth_shapes::path::{Path, Seg};
use smooth_shapes::{rect, Corner, Rect};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::hash_map::{Entry, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows_numerics::{Matrix3x2, Vector2};

const ICONS: &str = "Segoe Fluent Icons";
const ICONS_FALLBACK: &str = "Segoe MDL2 Assets";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub align: Align,
    pub color: Color,
    /// Break into lines instead of ending with an ellipsis.
    pub wrap: bool,
}

type Key = (u32, u16, Align, bool, bool);

/// Fonts; the same for every device.
pub struct Shared {
    pub(crate) dwrite: IDWriteFactory,
    formats: RefCell<HashMap<Key, IDWriteTextFormat>>,
    family: RefCell<(HSTRING, HSTRING)>,
    /// The language of the texts. It decides which typeface stands in for signs that the chosen one does not have.
    locale: RefCell<HSTRING>,
    round: ID2D1StrokeStyle,
    /// Figures of equal width, so clocks and percentages do not wobble.
    pub(crate) tabular: IDWriteTypography,
    widths: RefCell<Widths>,
    heights: RefCell<HashMap<(u64, u32), (f32, f32)>>,
    /// Another number whenever the same text may look different from before.
    pub(crate) turn: Cell<u64>,
    /// Texts that did not fit where they were drawn, once somebody asked for them.
    cut: RefCell<Option<std::collections::BTreeSet<String>>>,
}

/// The size of a line of text, by its text, size and weight.
type Widths = HashMap<(String, u32, u16), (f32, f32)>;

impl Shared {
    pub(crate) fn new(factory: &ID2D1Factory1) -> Result<Self> {
        unsafe {
            let cap = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                dwrite,
                tabular,
                widths: Default::default(),
                heights: Default::default(),
                cut: Default::default(),
                formats: Default::default(),
                family: RefCell::new(("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into())),
                locale: Default::default(),
                turn: Default::default(),
                round: factory.cast::<ID2D1Factory>()?.CreateStrokeStyle(&cap, None)?,
            })
        }
    }
    /// Empty name: the system's own typeface.
    pub fn set_family(&self, name: &str) {
        let sys = name.is_empty() || !self.has_family(name);
        *self.family.borrow_mut() = if sys { ("Segoe UI Variable Text".into(), "Segoe UI Variable Display".into()) } else { (name.into(), name.into()) };
        self.turn.set(self.turn.get() + 1);
        self.formats.borrow_mut().clear();
        self.widths.borrow_mut().clear();
        self.heights.borrow_mut().clear();
    }
    /// Texts that were drawn since the last call and had to be cut. Nothing is collected before the first one.
    pub fn cut(&self) -> Vec<String> {
        self.cut.replace(Some(Default::default())).into_iter().flatten().collect()
    }
    /// A tag such as `ja-JP`.
    pub fn set_locale(&self, tag: &str) {
        if *self.locale.borrow() != tag {
            *self.locale.borrow_mut() = tag.into();
            self.turn.set(self.turn.get() + 1);
            self.formats.borrow_mut().clear();
            self.widths.borrow_mut().clear();
            self.heights.borrow_mut().clear();
        }
    }
    pub fn has_family(&self, name: &str) -> bool {
        unsafe {
            let mut c = None;
            let (mut i, mut ok) = (0, BOOL(0));
            self.dwrite.GetSystemFontCollection(&mut c, false).is_ok() && c.is_some_and(|c: IDWriteFontCollection| c.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).is_ok()) && ok.as_bool()
        }
    }
    pub(crate) fn format(&self, size: f32, weight: u16, align: Align, wrap: bool, icon: bool) -> Result<IDWriteTextFormat> {
        let key = ((size * 100.0) as u32, weight, align, wrap, icon);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        unsafe {
            let fam = self.family.borrow();
            let name = if icon {
                HSTRING::from(if self.has_family(ICONS) { ICONS } else { ICONS_FALLBACK })
            } else if size >= 18.0 {
                fam.1.clone()
            } else {
                fam.0.clone()
            };
            let f = self.dwrite.CreateTextFormat(&name, None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &*self.locale.borrow())?;
            f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if !icon {
                let dots = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }
    fn layout(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.format(size, weight, Align::Left, wrap.is_some(), false)?;
            let l = self.dwrite.CreateTextLayout(&text.encode_utf16().collect::<Vec<_>>(), &f, wrap.unwrap_or(1e5), 1e5)?;
            l.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: u32::MAX })?;
            Ok(l)
        }
    }
    /// Width and height of one line, or of a wrapped paragraph.
    pub fn measure(&self, text: &str, size: f32, weight: u16, wrap: Option<f32>) -> (f32, f32) {
        let key = (text.to_string(), (size * 100.0) as u32, weight);
        if let Some(m) = self.widths.borrow().get(&key).filter(|_| wrap.is_none()) {
            return *m;
        }
        // Long texts by their mark: a page of them is laid out several times before it is painted.
        let long = wrap.map(|w| (mark((text, key.1, weight)), w.to_bits()));
        if let Some(m) = long.and_then(|l| self.heights.borrow().get(&l).copied()) {
            return m;
        }
        crate::tally::add(crate::tally::What::Text, 1);
        let mut m = DWRITE_TEXT_METRICS::default();
        let Ok(()) = self.layout(text, size, weight, wrap).and_then(|l| unsafe { l.GetMetrics(&mut m) }) else { return (0.0, 0.0) };
        let out = (m.widthIncludingTrailingWhitespace, m.height);
        if wrap.is_none() {
            let mut w = self.widths.borrow_mut();
            if w.len() > 2000 {
                w.clear();
            }
            w.insert(key, out);
        }
        if let Some(l) = long {
            let mut h = self.heights.borrow_mut();
            if h.len() > 1000 {
                h.clear();
            }
            h.insert(l, out);
        }
        out
    }
    /// The beginning of a line of text that is worth painting where there is so much room for it, and a little more, so that the
    /// end that is cut looks as it would. The system paints symbols of several colours also where nobody can see them, a
    /// millisecond each, and the name of a film can have hundreds.
    fn reach<'t>(&self, text: &'t str, size: f32, weight: u16, w: f32) -> &'t str {
        /// Nobody has to look at less than that.
        const FEW: usize = 200;
        // What is written from right to left does not show its beginning there.
        let back = |c: char| matches!(c, '\u{590}'..='\u{8ff}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}');
        if text.len() <= FEW || text.contains(back) || self.measure(text, size, weight, None).0 <= w * 2.0 + size * 8.0 {
            return text;
        }
        let n = self.char_at(text, size, weight, w + size * 4.0);
        // A symbol can be made of a dozen characters. Whatever is cut in two is beyond the edge.
        let end = text.char_indices().nth(n + 24).map_or(text.len(), |c| c.0);
        &text[..end]
    }
    /// The sizes of texts are kept together with the texts. After one that is nobody's business any more, none of them are.
    pub fn forget_texts(&self) {
        self.widths.borrow_mut().clear();
    }
    /// Where each character of a line begins, and where the last one ends.
    pub fn edges(&self, text: &str, size: f32, weight: u16) -> Vec<f32> {
        crate::tally::add(crate::tally::What::Text, 1);
        let Ok(l) = self.layout(text, size, weight, None) else { return vec![] };
        let (mut at, mut out) = (0, vec![]);
        for n in text.chars().map(char::len_utf16).chain([0]) {
            let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            let _ = unsafe { l.HitTestTextPosition(at, false, &mut x, &mut y, &mut m) };
            out.push(x);
            at += n as u32;
        }
        out
    }
    /// Which character is at `x`.
    pub fn char_at(&self, text: &str, size: f32, weight: u16, x: f32) -> usize {
        unsafe {
            let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
            let Ok(l) = self.layout(text, size, weight, None) else { return 0 };
            if l.HitTestPoint(x, 1.0, &mut trail, &mut inside, &mut m).is_err() {
                return 0;
            }
            let u16s = m.textPosition as usize + if trail.as_bool() { m.length as usize } else { 0 };
            let mut n = 0;
            text.chars()
                .take_while(|c| {
                    n += c.len_utf16();
                    n <= u16s
                })
                .count()
        }
    }
}

/// What is painted, as two numbers instead of pixels. With this a page can be compared with the one before it without
/// painting either. Positions count from `from`, so the same thing in another place leaves the same marks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    /// Only what is written.
    pub words: u64,
    pub ink: u64,
    /// Something out of sight was left out.
    pub unsure: bool,
    pub from: (f32, f32),
}
/// What a rehearsal leaves behind.
#[derive(Default)]
pub(crate) struct Notes {
    part: Cell<Marks>,
    /// Everything that decides a pixel, from the first stroke to the last. Unlike `Marks` it forgives nothing: a hair's breadth is
    /// another number.
    all: Cell<u64>,
}
impl Notes {
    pub(crate) fn all(&self) -> u64 {
        self.all.get()
    }
}
pub fn mix(h: u64, v: u64) -> u64 {
    (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95)
}
pub fn mark(v: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// An image in main memory; uploaded once per device.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    /// Premultiplied BGRA.
    pub bgra: Vec<u8>,
    /// The same on the device, from the first time it is painted until `Gfx::trim`.
    gpu: Copied,
    /// When it was asked for last, for whoever has to choose which ones to keep. Any number that grows will do.
    pub asked: Cell<u64>,
    is: OnceCell<u64>,
    /// It once more, halved so many times.
    less: RefCell<Vec<(u32, Rc<Bitmap>)>>,
    /// Its own as long as the program runs. Where it lies in memory another one may lie tomorrow.
    id: u64,
}
fn next_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}
/// Which device it is on, and the copy there.
pub(crate) type Copied = Rc<RefCell<Option<(u64, ID2D1Bitmap1)>>>;

/// Each pixel of the smaller picture is the middle of all that it stands for.
fn averaged(from: &[u8], (w, h): (u32, u32), (to_w, to_h): (u32, u32)) -> Vec<u8> {
    // Which pixels one of them covers, and how much of the first and the last.
    let covers = |i: u32, of: u32, n: u32| {
        let (a, b) = (i as f32 * of as f32 / n as f32, (i + 1) as f32 * of as f32 / n as f32);
        (a as u32..(b.ceil() as u32).min(of)).map(move |p| (p, (b.min(p as f32 + 1.0) - a.max(p as f32)).max(0.0)))
    };
    let mut out = Vec::with_capacity((to_w * to_h * 4) as usize);
    for y in 0..to_h {
        for x in 0..to_w {
            let (mut sum, mut all) = ([0.0f32; 4], 0.0);
            for (py, ky) in covers(y, h, to_h) {
                for (px, kx) in covers(x, w, to_w) {
                    let i = ((py * w + px) * 4) as usize;
                    sum.iter_mut().zip(&from[i..i + 4]).for_each(|(s, v)| *s += *v as f32 * kx * ky);
                    all += kx * ky;
                }
            }
            out.extend(sum.map(|v| (v / all).round() as u8));
        }
    }
    out
}

impl Bitmap {
    pub fn new(w: u32, h: u32, bgra: Vec<u8>) -> Rc<Bitmap> {
        assert_eq!(bgra.len(), (w * h * 4) as usize);
        Rc::new(Bitmap { w, h, bgra, gpu: Rc::default(), asked: Cell::new(0), is: OnceCell::new(), id: next_id(), less: RefCell::default() })
    }
    /// A smaller one to paint from, if it is seen `k` times as large as it is. The fewer pixels are left of a picture the longer the
    /// system takes: an icon in a drawing of the bar, two pixels wide, takes longer than on the bar itself.
    fn less(&self, k: f32) -> Option<Rc<Bitmap>> {
        /// So many times as large as it is seen it stays, and nobody can tell the difference.
        const FINER: f32 = 4.0;
        let n = (1.0 / (k * FINER)).log2().floor();
        if !(1.0..16.0).contains(&n) {
            return None;
        }
        let n = n as u32;
        if let Some((_, b)) = self.less.borrow().iter().find(|l| l.0 == n) {
            return Some(b.clone());
        }
        let size = |v: u32| (v >> n).max(1);
        let b = Bitmap::new(size(self.w), size(self.h), averaged(&self.bgra, (self.w, self.h), (size(self.w), size(self.h))));
        self.less.borrow_mut().push((n, b.clone()));
        Some(b)
    }
    /// Two that look the same have the same number.
    pub fn is(&self) -> u64 {
        *self.is.get_or_init(|| mark((self.w, &self.bgra)))
    }
}

/// A drawing in an SVG file: painted as its maker drew it, and sharp at every size. The outermost element has a `viewBox`
/// and no size of its own.
pub struct Drawing {
    svg: &'static [u8],
}
impl Drawing {
    pub const fn new(svg: &'static [u8]) -> Drawing {
        Drawing { svg }
    }
}

/// What was painted of text with symbols in it. What nobody has asked for the longest goes first.
#[derive(Default)]
pub(crate) struct Kept {
    all: HashMap<u64, Rc<Bitmap>>,
    /// How much memory they take, and how often one was asked for.
    bytes: usize,
    asked: u64,
}
impl Kept {
    /// Enough for all that two full lists show. As much again is on the device.
    const MOST: usize = 8 << 20;
    fn get(&mut self, key: u64) -> Option<Rc<Bitmap>> {
        self.asked += 1;
        self.all.get(&key).inspect(|b| b.asked.set(self.asked)).cloned()
    }
    fn put(&mut self, key: u64, b: Rc<Bitmap>) {
        b.asked.set(self.asked);
        self.bytes += b.bgra.len();
        self.bytes -= self.all.insert(key, b).map_or(0, |b| b.bgra.len());
        while self.bytes > Self::MOST {
            let Some(oldest) = self.all.iter().min_by_key(|b| b.1.asked.get()).map(|b| *b.0) else { return };
            self.bytes -= self.all.remove(&oldest).map_or(0, |b| b.bgra.len());
        }
    }
}
/// Whether there may be some with colours of their own among it.
fn has_symbols(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{231a}'..='\u{23ff}' | '\u{25aa}'..='\u{27bf}' | '\u{2934}'..='\u{2b55}' | '\u{fe0f}' | '\u{1f000}'..='\u{1fbff}'))
}
/// Whether this is one symbol, which mostly has colours of its own.
fn is_symbol(s: &str) -> bool {
    let mut all = s.chars();
    all.next().is_some_and(|c| matches!(c, '\u{2600}'..='\u{27bf}' | '\u{1f300}'..='\u{1faff}')) && matches!(all.next(), None | Some('\u{fe0f}')) && all.next().is_none()
}

pub struct Painter<'a> {
    pub(crate) dc: &'a ID2D1DeviceContext,
    gfx: &'a Gfx,
    base: Matrix3x2,
    pub scale: f32,
    pub size: (f32, f32),
    /// What can be seen of the area; anything outside is not worth drawing.
    seen: Rect,
    clips: Vec<Rect>,
    /// How much rounder than they are told all boxes are, see `smooth_shapes::color::bent`.
    pub bend: f32,
    /// Nothing is painted, only written down.
    marks: Option<Rc<Notes>>,
}

fn pair(a: f32, b: f32) -> u64 {
    (a.to_bits() as u64) << 32 | b.to_bits() as u64
}
fn c(v: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: v.r, g: v.g, b: v.b, a: v.a }
}
fn r(v: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: v.x, top: v.y, right: v.right(), bottom: v.bottom() }
}
pub(crate) fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl<'a> Painter<'a> {
    pub(crate) fn new(dc: &'a ID2D1DeviceContext, gfx: &'a Gfx, base: Matrix3x2, scale: f32, size: (f32, f32)) -> Self {
        unsafe {
            dc.SetTransform(&base);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Self { dc, gfx, base, scale, size, seen: rect(0.0, 0.0, size.0, size.1), clips: vec![], bend: 0.0, marks: None }
    }
    /// From now on only write down what would be painted. `seen` is what there is to see of the area.
    pub(crate) fn dry(&mut self, seen: Rect) -> Rc<Notes> {
        let notes = Rc::<Notes>::default();
        self.marks = Some(notes.clone());
        self.seen = seen;
        self.exactly([self.gfx.shared.turn.get(), pair(self.size.0, self.size.1), self.scale.to_bits() as u64]);
        notes
    }
    /// The marks since the last `swap_marks`, if this painter only leaves marks.
    pub fn swap_marks(&self, next: Marks) -> Option<Marks> {
        self.marks.as_ref().map(|m| m.part.replace(next))
    }
    pub fn is_dry(&self) -> bool {
        self.marks.is_some()
    }
    /// Where the area begins on the page, for painters inside of others.
    pub fn origin(&self) -> (f32, f32) {
        (self.base.M31 / self.scale, self.base.M32 / self.scale)
    }
    /// Write something down instead of painting it, if that is what this painter is for.
    pub(crate) fn notes(&self, kind: u64, a: Rect, col: Color, more: u64) -> bool {
        let Some(m) = &self.marks else { return false };
        let (t, s) = (&self.base, &self.seen);
        self.exactly([kind, more, pair(col.r, col.g), pair(col.b, col.a), pair(a.x, a.y), pair(a.w, a.h)]);
        self.exactly([pair(t.M11, t.M12), pair(t.M21, t.M22), pair(t.M31, t.M32), pair(s.x, s.y), pair(s.w, s.h), self.bend.to_bits() as u64]);
        let (mut v, o) = (m.part.get(), self.origin());
        let q = |x: f32| (x * 8.0).round() as i64 as u64;
        let at = [q(a.x + o.0 - v.from.0), q(a.y + o.1 - v.from.1), q(a.w), q(a.h)];
        v.ink = [kind, more, col.r.to_bits() as u64, col.g.to_bits() as u64, col.b.to_bits() as u64, col.a.to_bits() as u64].into_iter().chain(at).fold(v.ink, mix);
        m.part.set(v);
        true
    }
    /// What decides how it looks, and makes no difference to whether it is the same thing as before.
    pub(crate) fn exactly(&self, all: impl IntoIterator<Item = u64>) {
        if let Some(m) = &self.marks {
            m.all.set(all.into_iter().fold(m.all.get(), mix));
        }
    }
    pub(crate) fn spoke(&self, said: u64) {
        if let Some(m) = &self.marks {
            m.part.set(Marks { words: mix(m.part.get().words, said), ..m.part.get() });
        }
    }
    pub fn shared(&self) -> &'a Shared {
        &self.gfx.shared
    }
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.size.0, self.size.1)
    }
    /// Whether any of `a` shows.
    pub fn sees(&self, a: Rect) -> bool {
        let yes = a.x < self.seen.right() && a.right() > self.seen.x && a.y < self.seen.bottom() && a.bottom() > self.seen.y;
        if let Some(m) = self.marks.as_ref().filter(|_| !yes) {
            m.part.set(Marks { unsure: true, ..m.part.get() });
        }
        yes
    }
    /// The same picture beside itself, each time more blurred: `steps` are the deviations in pixels, and one is as large as `cell`, in
    /// pixels too. It is painted once.
    pub fn softer(&self, cell: (u32, u32), steps: &[f32], draw: impl FnOnce(&mut Painter)) -> Result<()> {
        unsafe {
            let dc = self.gfx.context()?;
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let sharp = dc.CreateBitmap(D2D_SIZE_U { width: cell.0, height: cell.1 }, None, 0, &props)?;
            dc.SetTarget(&sharp);
            dc.BeginDraw();
            dc.Clear(None);
            let (k, m) = (self.scale, &self.base);
            draw(&mut Painter::new(&dc, self.gfx, Matrix3x2 { M11: k, M22: k, ..Default::default() }, k, (cell.0 as f32 / k, cell.1 as f32 / k)));
            dc.EndDraw(None, None)?;
            dc.SetTarget(None);
            for (i, sigma) in steps.iter().enumerate() {
                let at = v2(m.M31 + (i as u32 * cell.0) as f32, m.M32);
                self.dc.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
                self.dc.PushAxisAlignedClip(&r(rect(at.X, at.Y, cell.0 as f32, cell.1 as f32)), D2D1_ANTIALIAS_MODE_ALIASED);
                if *sigma > 0.0 {
                    let blur = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                    blur.SetInput(0, &sharp, true);
                    blur.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_ne_bytes())?;
                    self.dc.DrawImage(&blur.GetOutput()?, Some(&at), None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                } else {
                    self.dc.DrawImage(&sharp, Some(&at), None, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                }
                self.dc.PopAxisAlignedClip();
                self.dc.SetTransform(m);
            }
            Ok(())
        }
    }
    pub(crate) fn brush(&self, col: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c(col), None).ok() }
    }
    fn gradient(&self, stops: &[(f32, Color)], a: (f32, f32), b: (f32, f32)) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let s: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
            let col = self.dc.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            self.dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(a.0, a.1), endPoint: v2(b.0, b.1) }, None, &col).ok()
        }
    }
    /// The outline with smooth corners, where they can be told from round ones.
    fn smooth(&self, a: Rect, radius: f32) -> Option<ID2D1PathGeometry1> {
        let c = Corner::new(a.w, a.h, radius);
        // As far as the two are apart at most, in pixels.
        if 0.034 * c.smooth * c.smooth * c.radius * self.scale < 0.05 {
            return None;
        }
        let o = outline(a, radius);
        let p = |p: (f32, f32)| v2(p.0, p.1);
        self.path(|s| unsafe {
            s.BeginFigure(p(o[0][0][0]), D2D1_FIGURE_BEGIN_FILLED);
            for (i, corner) in o.iter().enumerate() {
                if i > 0 {
                    s.AddLine(p(corner[0][0]));
                }
                for [_, a, b, to] in corner {
                    s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(*a), point2: p(*b), point3: p(*to) });
                }
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        })
    }
    fn fill_with(&self, a: Rect, radius: f32, b: &ID2D1Brush) {
        let q = bent(radius, self.bend, a.w, a.h).min(a.w / 2.0).min(a.h / 2.0);
        unsafe {
            match self.smooth(a, q) {
                Some(g) => self.dc.FillGeometry(&g, b, None),
                None => self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, b),
            }
        }
    }
    pub fn fill(&self, a: Rect, radius: f32, col: Color) {
        if self.notes(1, a, col, radius.to_bits() as u64) {
            return;
        }
        if col.a <= 0.0 || a.w <= 0.0 || a.h <= 0.0 || !self.sees(a) {
            return;
        }
        if let Some(b) = self.brush(col) {
            self.fill_with(a, radius, &b)
        }
    }
    pub fn fill_gradient(&self, a: Rect, radius: f32, stops: &[(f32, Color)], horizontal: bool) {
        if self.is_dry() {
            self.exactly([radius.to_bits() as u64]);
            for (at, col) in stops {
                self.notes(2, a, *col, mix(at.to_bits() as u64, horizontal as u64));
            }
            return;
        }
        let end = if horizontal { (a.right(), a.y) } else { (a.x, a.bottom()) };
        if let Some(b) = self.gradient(stops, (a.x, a.y), end) {
            self.fill_with(a, radius, &b)
        }
    }
    pub fn stroke(&self, a: Rect, radius: f32, width: f32, col: Color) {
        if self.notes(3, a, col, mix(radius.to_bits() as u64, width.to_bits() as u64)) {
            return;
        }
        let radius = bent(radius, self.bend, a.w, a.h);
        let a = a.inset(width / 2.0, width / 2.0);
        let q = (radius - width / 2.0).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        let Some(b) = self.brush(col) else { return };
        unsafe {
            match self.smooth(a, q) {
                Some(g) => self.dc.DrawGeometry(&g, &b, width, None),
                None => self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }, &b, width, None),
            }
        }
    }
    /// A line with round ends.
    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, col: Color) {
        self.exactly([pair(from.0, from.1), pair(to.0, to.1)]);
        if self.notes(13, rect(from.0.min(to.0), from.1.min(to.1), (to.0 - from.0).abs(), (to.1 - from.1).abs()), col, width.to_bits() as u64) {
            return;
        }
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.DrawLine(v2(from.0, from.1), v2(to.0, to.1), &b, width, &self.gfx.shared.round) }
        }
    }
    /// A line through many points in one piece, so a colour one can see through is as strong everywhere. `round`: at its ends.
    pub fn trace(&self, points: &[(f32, f32)], width: f32, round: bool, col: Color) {
        let Some(first) = points.first() else { return };
        let more = points.iter().fold(width.to_bits() as u64, |h, p| mix(mix(h, p.0.to_bits() as u64), p.1.to_bits() as u64));
        if self.notes(18, rect(first.0, first.1, 0.0, 0.0), col, more) {
            return;
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(first.0, first.1), D2D1_FIGURE_BEGIN_HOLLOW);
            points[1..].iter().for_each(|p| s.AddLine(v2(p.0, p.1)));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, if round { Some(&self.gfx.shared.round) } else { None }) }
        }
    }
    /// The same, going over from one colour to the next between two points.
    pub fn trace_fading(&self, points: &[(f32, f32)], width: f32, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) {
        let Some(first) = points.first() else { return };
        if self.is_dry() {
            let more = points.iter().fold(width.to_bits() as u64, |h, p| mix(mix(h, p.0.to_bits() as u64), p.1.to_bits() as u64));
            stops.iter().for_each(|s| _ = self.notes(21, rect(from.0, from.1, to.0, to.1), s.1, mix(more, s.0.to_bits() as u64)));
            return;
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(first.0, first.1), D2D1_FIGURE_BEGIN_HOLLOW);
            points[1..].iter().for_each(|p| s.AddLine(v2(p.0, p.1)));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.gradient(stops, from, to)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// All that lies between these points.
    pub fn area_of(&self, points: &[(f32, f32)], col: Color) {
        let Some(first) = points.first() else { return };
        let more = points.iter().fold(0, |h, p| mix(mix(h, p.0.to_bits() as u64), p.1.to_bits() as u64));
        if self.notes(19, rect(first.0, first.1, 0.0, 0.0), col, more) {
            return;
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED);
            points[1..].iter().for_each(|p| s.AddLine(v2(p.0, p.1)));
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.FillGeometry(&g, &b, None) }
        }
    }
    /// The same, going over from one colour to the next on its way.
    pub fn line_fading(&self, from: (f32, f32), to: (f32, f32), width: f32, stops: &[(f32, Color)]) {
        if self.is_dry() {
            let a = rect(from.0.min(to.0), from.1.min(to.1), (to.0 - from.0).abs(), (to.1 - from.1).abs());
            self.exactly([pair(from.0, from.1), pair(to.0, to.1)]);
            for (at, col) in stops {
                self.notes(16, a, *col, mix(at.to_bits() as u64, width.to_bits() as u64));
            }
            return;
        }
        if let Some(b) = self.gradient(stops, from, to) {
            unsafe { self.dc.DrawLine(v2(from.0, from.1), v2(to.0, to.1), &b, width, &self.gfx.shared.round) }
        }
    }
    /// A round light, from its middle to its edge.
    pub fn glow(&self, x: f32, y: f32, radius: f32, stops: &[(f32, Color)]) {
        if self.is_dry() {
            for (at, col) in stops {
                self.notes(17, rect(x, y, radius, radius), *col, at.to_bits() as u64);
            }
            return;
        }
        let s: Vec<_> = stops.iter().map(|s| D2D1_GRADIENT_STOP { position: s.0, color: c(s.1) }).collect();
        unsafe {
            let brush = || {
                let col = self.dc.cast::<ID2D1RenderTarget>().ok()?.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
                let at = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v2(x, y), gradientOriginOffset: v2(0.0, 0.0), radiusX: radius, radiusY: radius };
                self.dc.CreateRadialGradientBrush(&at, None, &col).ok()
            };
            if let Some(b) = brush() {
                self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b)
            }
        }
    }
    pub fn circle(&self, x: f32, y: f32, radius: f32, col: Color) {
        if self.notes(4, rect(x, y, radius, radius), col, 0) {
            return;
        }
        if let Some(b) = self.brush(col) {
            unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b) }
        }
    }
    fn path(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let g = self.gfx.factory.CreatePathGeometry().ok()?;
            let s = g.Open().ok()?;
            build(&s);
            s.Close().ok()?;
            Some(g)
        }
    }
    /// The line of `swing::Half`, both halves of it, with waves as they are at some moment.
    pub fn swing(&self, a: Rect, levels: [f32; 2], colors: [[Color; 2]; 2]) {
        let more = colors.iter().flatten().flat_map(|c| [c.r, c.g, c.b, c.a]).chain(levels).fold(0, |h, v| mix(h, v.to_bits() as u64));
        if self.notes(15, a, colors[0][0], more) {
            return;
        }
        let (k, w) = (self.scale, a.w / 2.0);
        let (thick, middle) = crate::swing::sharp((a.h * k).round(), k);
        for (i, right) in [false, true].into_iter().enumerate() {
            let x = a.x + i as f32 * w;
            let p = crate::swing::wave(w, crate::swing::REACH * levels[i], right, 0.0);
            let g = self.path(|s| crate::swing::curve(s, &p, v2(x, a.y + middle / k), 1.0));
            if let (Some(g), Some(b)) = (g, self.gradient(&crate::swing::stops(right, colors[i]), (x, 0.0), (x + w, 0.0))) {
                unsafe { self.dc.DrawGeometry(&g, &b, thick / k, None) }
            }
        }
    }
    /// An outline that was drawn in a square of `side`, as large as fits into the middle of `a`. `shape` has to stay where
    /// it is in memory: that is how it is known.
    pub fn shape(&self, shape: &Path, side: f32, a: Rect, col: Color) {
        self.exactly([side.to_bits() as u64]);
        if self.notes(12, a, col, shape as *const Path as u64) || col.a <= 0.0 || !self.sees(a) {
            return;
        }
        let k = a.w.min(a.h) / side;
        let from = (a.cx() - k * side / 2.0, a.cy() - k * side / 2.0);
        let p = |p: (f32, f32)| v2(from.0 + p.0 * k, from.1 + p.1 * k);
        let g = self.path(|s| unsafe {
            s.SetFillMode(if shape.even_odd { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
            let (mut open, mut start) = (false, (0.0, 0.0));
            for seg in &shape.segs {
                if matches!(seg, Seg::Move(_) | Seg::Close) {
                    if open {
                        s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    }
                    open = false;
                    if let Seg::Move(to) = seg {
                        start = *to;
                    }
                    continue;
                }
                if !open {
                    s.BeginFigure(p(start), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                match *seg {
                    Seg::Line(to) => s.AddLine(p(to)),
                    Seg::Quad(b, to) => s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(b), point2: p(to) }),
                    Seg::Cubic(b, c, to) => s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(b), point2: p(c), point3: p(to) }),
                    Seg::Arc(radii, turned, long, clockwise, to) => s.AddArc(&D2D1_ARC_SEGMENT {
                        point: p(to),
                        size: D2D_SIZE_F { width: radii.0 * k, height: radii.1 * k },
                        rotationAngle: turned,
                        sweepDirection: if clockwise { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if long { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    }),
                    Seg::Move(_) | Seg::Close => {}
                }
            }
            if open {
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.FillGeometry(&g, &b, None) }
        }
    }
    /// An arc from twelve o'clock, clockwise; `from` and `to` in 0..=1.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, to: f32, col: Color) {
        if self.notes(5, rect(x, y, radius, width), col, mix(from.to_bits() as u64, to.to_bits() as u64)) {
            return;
        }
        let len = (to - from).clamp(0.0, 1.0);
        if len <= 0.002 {
            return;
        }
        if len >= 0.999 {
            if let Some(b) = self.brush(col) {
                unsafe { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: radius, radiusY: radius }, &b, width, None) }
            }
            return;
        }
        let at = |t: f32| {
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            v2(x + radius * s, y - radius * c)
        };
        let g = self.path(|s| unsafe {
            s.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + len),
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if len > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn ring(&self, x: f32, y: f32, radius: f32, width: f32, value: f32, col: Color, track: Color) {
        self.arc(x, y, radius, width, 0.0, 1.0, track);
        self.arc(x, y, radius, width, 0.0, value.clamp(0.0, 1.0), col);
    }
    /// A smooth line through `values` (0..=1, left to right), optionally with a soft fill below.
    pub fn chart(&self, a: Rect, values: &[f32], width: f32, col: Color, fill: bool) {
        self.exactly([width.to_bits() as u64]);
        if self.notes(6, a, col, values.iter().fold(fill as u64, |h, v| mix(h, v.to_bits() as u64))) || values.len() < 2 {
            return;
        }
        let step = a.w / (values.len() - 1) as f32;
        let p = |i: usize| (a.x + i as f32 * step, a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
        let curve = |s: &ID2D1GeometrySink| unsafe {
            for i in 1..values.len() {
                let (p0, p1) = (p(i - 1), p(i));
                let mx = (p0.0 + p1.0) / 2.0;
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(mx, p0.1), point2: v2(mx, p1.1), point3: v2(p1.0, p1.1) });
            }
        };
        if fill {
            let g = self.path(|s| unsafe {
                s.BeginFigure(v2(a.x, a.bottom()), D2D1_FIGURE_BEGIN_FILLED);
                s.AddLine(v2(p(0).0, p(0).1));
                curve(s);
                s.AddLine(v2(a.right(), a.bottom()));
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
            });
            if let (Some(g), Some(b)) = (g, self.gradient(&[(0.0, col.alpha(col.a * 0.35)), (1.0, col.alpha(0.0))], (a.x, a.y), (a.x, a.bottom()))) {
                unsafe { self.dc.FillGeometry(&g, &b, None) }
            }
        }
        let g = self.path(|s| unsafe {
            s.BeginFigure(v2(p(0).0, p(0).1), D2D1_FIGURE_BEGIN_HOLLOW);
            curve(s);
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        if let (Some(g), Some(b)) = (g, self.brush(col)) {
            unsafe { self.dc.DrawGeometry(&g, &b, width, &self.gfx.shared.round) }
        }
    }
    /// One line, vertically centred in `a`, ending with an ellipsis when it does not fit.
    pub fn text(&self, s: &str, a: Rect, t: TextStyle) {
        if self.is_dry() {
            if s.is_empty() || a.w <= 0.0 {
                return;
            }
            let said = mark((s, t.size.to_bits(), t.align, t.wrap));
            self.notes(7, a, t.color, mix(said, t.weight as u64));
            return self.spoke(said);
        }
        if let Some(cut) = self.gfx.shared.cut.borrow_mut().as_mut() {
            let (w, h) = self.gfx.shared.measure(s, t.size, t.weight, t.wrap.then_some(a.w));
            if a.w > 0.0 && if t.wrap { h > a.h + 0.5 } else { w > a.w + 0.5 } {
                cut.insert(s.to_string());
            }
        }
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) || has_symbols(s) && self.symbols(s, a, t, 0, |p, a| p.letters(s, a, t)).is_some() {
            return;
        }
        self.letters(s, a, t);
    }
    /// The system puts a symbol of several colours together from its shapes each time it is painted, which takes as long as
    /// fifteen words. So text with some of them is painted once for every size and every place between two pixels, and it looks
    /// the same. `more`: whatever else its look depends on.
    fn symbols(&self, s: &str, a: Rect, t: TextStyle, more: u64, draw: impl Fn(&Painter, Rect)) -> Option<()> {
        /// Nothing larger is kept.
        const MOST: u32 = 512 * 1024;
        let m = self.base;
        if m.M12 != 0.0 || m.M21 != 0.0 {
            return None;
        }
        // The box may be a lot larger than what is in it. A line that does not begin at its left stands where its width says, though.
        let long = if is_symbol(s) { 0.0 } else { self.measure(s, t.size, t.weight) };
        let (w, h) = match t.wrap {
            true => (a.w, a.h),
            false if is_symbol(s) || t.align == Align::Left => (a.w.min(long + t.size * 2.0), a.h.min(t.size * 2.0)),
            false => (a.w, a.h.min(t.size * 2.0)),
        };
        let x = match t.align {
            Align::Left => a.x,
            Align::Center => a.cx() - w / 2.0,
            Align::Right => a.right() - w,
        };
        let at = (m.M31 + x * m.M11, m.M32 + (a.cy() - h / 2.0) * m.M22);
        let whole = (at.0.floor(), at.1.floor());
        let part = (at.0 - whole.0, at.1 - whole.1);
        let size = ((part.0 + w * m.M11).ceil() as u32 + 1, (part.1 + h * m.M22).ceil() as u32 + 1);
        if size.0.saturating_mul(size.1).saturating_mul(4) > MOST {
            return None;
        }
        let looks =
            [pair(w, h), pair(m.M11, m.M22), pair((part.0 * 256.0).round(), (part.1 * 256.0).round()), pair(t.color.r, t.color.g), pair(t.color.b, t.color.a), pair(t.size, t.weight as f32), more];
        let key = mark((s, t.align, t.wrap, self.gfx.shared.turn.get(), looks));
        let known = self.gfx.symbols.borrow_mut().get(key);
        let b = match known {
            Some(b) => b,
            None => {
                let base = Matrix3x2 { M31: part.0, M32: part.1, ..m };
                let made = self.gfx.offscreen(size.0, size.1, 1.0, |p| draw(&Painter::new(p.dc, p.gfx, base, self.scale, (w, h)), rect(0.0, 0.0, w, h)));
                let b = Bitmap::new(size.0, size.1, made.ok()?);
                self.gfx.symbols.borrow_mut().put(key, b.clone());
                b
            }
        };
        let img = self.upload(&b)?;
        let to = r(rect(whole.0, whole.1, size.0 as f32, size.1 as f32));
        unsafe {
            self.dc.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
            self.dc.DrawBitmap(&img, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.dc.SetTransform(&self.base);
        }
        Some(())
    }
    fn letters(&self, s: &str, a: Rect, t: TextStyle) {
        let Some(b) = self.brush(t.color) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let Ok(f) = sh.format(t.size, t.weight, t.align, t.wrap, false) else { return };
            let s = if t.wrap { s } else { sh.reach(s, t.size, t.weight, a.w) };
            let utf: Vec<u16> = s.encode_utf16().collect();
            let Ok(l) = sh.dwrite.CreateTextLayout(&utf, &f, a.w, a.h) else { return };
            let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
            self.dc.DrawTextLayout(v2(a.x, a.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    /// One line in the middle of `a` that goes over from one colour at the top of its letters to another at their foot, as light
    /// falls on something that stands. For large letters only.
    pub fn text_lit(&self, s: &str, a: Rect, t: TextStyle, foot: Color) {
        if self.is_dry() {
            self.exactly([24]);
            self.text(s, a, t);
            return self.text(s, a, TextStyle { color: foot, ..t });
        }
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) {
            return;
        }
        let Some(b) = self.gradient(&[(0.0, t.color), (1.0, foot)], (a.x, a.cy() - t.size * 0.4), (a.x, a.cy() + t.size * 0.4)) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let Ok(f) = sh.format(t.size, t.weight, t.align, false, false) else { return };
            let utf: Vec<u16> = s.encode_utf16().collect();
            let Ok(l) = sh.dwrite.CreateTextLayout(&utf, &f, a.w, a.h) else { return };
            let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
            self.dc.DrawTextLayout(v2(a.x, a.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    /// Text, or one of the glyphs of the icon font if that is all there is.
    pub fn words(&self, s: &str, a: Rect, t: TextStyle) {
        match s.chars().next().filter(|c| ('\u{e000}'..='\u{f8ff}').contains(c)) {
            Some(glyph) => self.icon(glyph, a, t.size, t.color),
            None => self.text(s, a, t),
        }
    }
    /// One line that fades out at the end of `a` when it does not fit, over a length of `fade`.
    pub fn text_fading(&self, s: &str, a: Rect, t: TextStyle, fade: f32) {
        self.exactly([25, fade.to_bits() as u64]);
        if self.is_dry() || self.measure(s, t.size, t.weight) <= a.w {
            return self.text(s, a, t);
        }
        if s.is_empty() || a.w <= 0.0 || !self.sees(a) {
            return;
        }
        if has_symbols(s) && self.symbols(s, a, t, 1 + fade.to_bits() as u64, |p, a| p.fading(s, a, t, fade)).is_some() {
            return;
        }
        self.fading(s, a, t, fade);
    }
    fn fading(&self, s: &str, a: Rect, t: TextStyle, fade: f32) {
        let (from, none) = ((1.0 - fade / a.w).max(0.0), t.color.alpha(0.0));
        let Some(b) = self.gradient(&[(from, t.color), (1.0, none)], (a.x, a.y), (a.right(), a.y)) else { return };
        unsafe {
            let sh = &self.gfx.shared;
            let Ok(f) = sh.format(t.size, t.weight, Align::Left, false, false) else { return };
            let part = sh.reach(s, t.size, t.weight, a.w);
            let utf: Vec<u16> = part.encode_utf16().collect();
            let Ok(l) = sh.dwrite.CreateTextLayout(&utf, &f, a.w, a.h) else { return };
            let _ = l.SetTypography(&sh.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 });
            // Where the beginning cannot be told from the end the system leaves out what is beyond the edge, whole letters at a time.
            let granularity = if part.len() > 1000 { DWRITE_TRIMMING_GRANULARITY_CHARACTER } else { DWRITE_TRIMMING_GRANULARITY_NONE };
            let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity, ..Default::default() }, None);
            self.dc.DrawTextLayout(v2(a.x, a.y), &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    pub fn measure(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.gfx.shared.measure(s, size, weight, None).0
    }
    /// How high the text gets when it is broken into lines of this width.
    pub fn height(&self, s: &str, size: f32, weight: u16, w: f32) -> f32 {
        self.gfx.shared.measure(s, size, weight, Some(w)).1
    }
    /// A glyph from the system icon font, centred in `a`.
    pub fn icon(&self, glyph: char, a: Rect, size: f32, col: Color) {
        if self.notes(8, a, col, mix(glyph as u64, size.to_bits() as u64)) {
            return;
        }
        if !self.sees(a) {
            return;
        }
        let Some(b) = self.brush(col) else { return };
        unsafe {
            let Ok(f) = self.gfx.shared.format(size, 400, Align::Center, false, true) else { return };
            let mut buf = [0u16; 2];
            let grow = a.inset(-size, -size);
            self.dc.DrawText(glyph.encode_utf16(&mut buf), &f, &r(grow), &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    /// How many pixels there are for a unit, in the direction that has more of them.
    fn finest(&self) -> f32 {
        let m = &self.base;
        m.M11.hypot(m.M12).max(m.M21.hypot(m.M22))
    }
    fn upload(&self, b: &Bitmap) -> Option<ID2D1Bitmap1> {
        let gen = self.gfx.generation();
        if let Some((g, x)) = b.gpu.borrow().as_ref() {
            if *g == gen {
                return Some(x.clone());
            }
        }
        let made = unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: b.w, height: b.h },
                Some(b.bgra.as_ptr() as _),
                b.w * 4,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )
        }
        .ok()?;
        *b.gpu.borrow_mut() = Some((gen, made.clone()));
        self.gfx.uploaded(&b.gpu);
        Some(made)
    }
    /// The image covering `a` (cropped, never stretched), with rounded corners.
    pub fn image(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32) {
        if self.notes(9, a, Color::WHITE.alpha(opacity), mix(b.id, radius.to_bits() as u64)) {
            return;
        }
        if !self.sees(a) {
            return;
        }
        if let Some(br) = self.filling(b, a, opacity) {
            self.fill_with(a, radius, &br);
        }
    }
    /// The same, with an end that is not seen: from `from` on, a part of its height, there is less and less of it, and at
    /// `to` there is none.
    pub fn image_ending(&self, b: &Bitmap, a: Rect, radius: f32, opacity: f32, (from, to): (f32, f32)) {
        let end = mix(from.to_bits() as u64, to.to_bits() as u64);
        if self.notes(14, a, Color::WHITE.alpha(opacity), mix(mix(b.id, radius.to_bits() as u64), end)) || !self.sees(a) {
            return;
        }
        let Some(br) = self.filling(b, a, opacity) else { return };
        // Along a curve that begins and ends flat: a straight one shows where it begins.
        let stops: Vec<_> = (0..=8).map(|i| i as f32 / 8.0).map(|t| (from + (to - from) * t, Color::BLACK.alpha(1.0 - t * t * (3.0 - 2.0 * t)))).collect();
        let Some(mask) = self.gradient(&stops, (a.x, a.y), (a.x, a.bottom())) else { return };
        // Its lower corners lie where nothing is left of it, or they would show.
        let a = rect(a.x, a.y, a.w, a.h + 2.0 * radius);
        let q = bent(radius, self.bend, a.w, a.h).min(a.w / 2.0).min(a.h / 2.0);
        unsafe {
            let rounded = || self.gfx.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }).ok()?.cast::<ID2D1Geometry>().ok();
            let shape = self.smooth(a, q).and_then(|g| g.cast::<ID2D1Geometry>().ok()).or_else(rounded);
            if let Some(g) = shape {
                self.dc.FillGeometry(&g, &br, &mask);
            }
        }
    }
    /// The image as a brush that fills `a`, cut off where it is too long.
    fn filling(&self, b: &Bitmap, a: Rect, opacity: f32) -> Option<ID2D1BitmapBrush1> {
        let k = (a.w / b.w as f32).max(a.h / b.h as f32);
        let (w, h) = (b.w as f32 * k, b.h as f32 * k);
        let less = b.less(k * self.finest());
        let b = less.as_deref().unwrap_or(b);
        let img = self.upload(b)?;
        let m = Matrix3x2 { M11: w / b.w as f32, M12: 0.0, M21: 0.0, M22: h / b.h as f32, M31: a.cx() - w / 2.0, M32: a.cy() - h / 2.0 };
        unsafe {
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let bp = D2D1_BRUSH_PROPERTIES { opacity, transform: m };
            self.dc.CreateBitmapBrush(&img, Some(&props), Some(&bp)).ok()
        }
    }
    /// The whole image inside `a`, keeping its shape.
    pub fn image_fit(&self, b: &Bitmap, a: Rect, opacity: f32) {
        if self.notes(10, a, Color::WHITE.alpha(opacity), b.id) {
            return;
        }
        if !self.sees(a) {
            return;
        }
        let k = (a.w / b.w as f32).min(a.h / b.h as f32);
        let to = r(a.center(b.w as f32 * k, b.h as f32 * k));
        let less = b.less(k * self.finest());
        let Some(img) = self.upload(less.as_deref().unwrap_or(b)) else { return };
        unsafe { self.dc.DrawBitmap(&img, Some(&to), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// One square of `side` pixels out of a sheet of many: number `n`, line by line. On the device every bitmap takes 64 KB at
    /// least, however small it is.
    pub fn image_of(&self, sheet: &Bitmap, side: u32, n: u32, a: Rect) {
        if self.notes(10, a, Color::WHITE, sheet.id ^ (n as u64 + 1) << 40) || !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(sheet) else { return };
        let cols = (sheet.w / side).max(1);
        let from = r(rect((n % cols * side) as f32, (n / cols * side) as f32, side as f32, side as f32));
        // Pixel for pixel there is nothing to work out.
        let same = (a.w * self.finest() - side as f32).abs() < 0.01;
        let how = if same { D2D1_INTERPOLATION_MODE_LINEAR } else { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
        unsafe { self.dc.DrawBitmap(&img, Some(&r(a)), 1.0, how, Some(&from), None) }
    }
    /// The whole drawing in the middle of `a`. Returns whether there is anything to see: a file that cannot be read leaves
    /// the place empty.
    pub fn drawing(&self, d: &Drawing, a: Rect) -> bool {
        if self.notes(12, a, Color::WHITE, d.svg.as_ptr() as u64) || !self.sees(a) {
            return true;
        }
        self.drawn(d, a).is_some() || self.draws(d, a)
    }
    /// The same painted once for its size and its place between two pixels: from its shapes it takes some milliseconds each time.
    fn drawn(&self, d: &Drawing, a: Rect) -> Option<()> {
        const MOST: f32 = 256.0;
        let m = self.base;
        let at = (m.M31 + a.x * m.M11, m.M32 + a.y * m.M22);
        if m.M12 != 0.0 || m.M21 != 0.0 || a.w * m.M11 > MOST || a.h * m.M22 > MOST {
            return None;
        }
        let (whole, part) = ((at.0.floor(), at.1.floor()), (at.0.fract(), at.1.fract()));
        let size = ((part.0 + a.w * m.M11).ceil() as u32 + 1, (part.1 + a.h * m.M22).ceil() as u32 + 1);
        let key = mark((d.svg.as_ptr() as usize, [pair(a.w, a.h), pair(m.M11, m.M22), pair((part.0 * 256.0).round(), (part.1 * 256.0).round())]));
        let known = self.gfx.symbols.borrow_mut().get(key);
        let b = match known {
            Some(b) => b,
            None => {
                let (base, mut seen) = (Matrix3x2 { M31: part.0, M32: part.1, ..m }, false);
                let made = self.gfx.offscreen(size.0, size.1, 1.0, |p| seen = Painter::new(p.dc, p.gfx, base, self.scale, (a.w, a.h)).draws(d, rect(0.0, 0.0, a.w, a.h)));
                let b = Bitmap::new(size.0, size.1, made.ok().filter(|_| seen)?);
                self.gfx.symbols.borrow_mut().put(key, b.clone());
                b
            }
        };
        let img = self.upload(&b)?;
        let to = r(rect(whole.0, whole.1, size.0 as f32, size.1 as f32));
        unsafe {
            self.dc.SetTransform(&Matrix3x2 { M11: 1.0, M22: 1.0, ..Default::default() });
            self.dc.DrawBitmap(&img, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.dc.SetTransform(&self.base);
        }
        Some(())
    }
    fn draws(&self, d: &Drawing, a: Rect) -> bool {
        let size = D2D_SIZE_F { width: a.w, height: a.h };
        let made = || unsafe {
            let dc = self.dc.cast::<ID2D1DeviceContext5>().ok()?;
            let mut known = self.gfx.drawings.borrow_mut();
            let doc = match known.entry(d.svg.as_ptr()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(dc.CreateSvgDocument(&SHCreateMemStream(Some(d.svg))?, size).ok()?),
            };
            doc.SetViewportSize(size).ok()?;
            let at = Matrix3x2 { M31: self.base.M31 + a.x * self.base.M11, M32: self.base.M32 + a.y * self.base.M22, ..self.base };
            dc.SetTransform(&at);
            dc.DrawSvgDocument(&*doc);
            dc.SetTransform(&self.base);
            Some(())
        };
        made().is_some()
    }
    /// Draw inside `r` as if it were a painter of its own.
    pub fn gfx(&self) -> &Gfx {
        self.gfx
    }
    pub fn inner(&mut self, r: Rect, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale, (r.w, r.h));
        // Things may stick out of `r`, so only the outer limits count.
        p.seen = self.seen.offset(-r.x, -r.y);
        p.bend = self.bend;
        p.marks.clone_from(&self.marks);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// The same, but `k` times as large as everything else: what is `1.0` in there is `k` out here.
    pub fn small(&mut self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M11: self.base.M11 * k, M22: self.base.M22 * k, M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale * k, (r.w / k, r.h / k));
        let s = self.seen;
        p.seen = rect((s.x - r.x) / k, (s.y - r.y) / k, s.w / k, s.h / k);
        p.marks.clone_from(&self.marks);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// The same, drawn out in height by `k`: letters become taller and not wider.
    pub fn taller(&mut self, r: Rect, k: f32, draw: impl FnOnce(&mut Painter)) {
        let base = Matrix3x2 { M22: self.base.M22 * k, M31: self.base.M31 + r.x * self.scale, M32: self.base.M32 + r.y * self.scale, ..self.base };
        let mut p = Painter::new(self.dc, self.gfx, base, self.scale, (r.w, r.h / k));
        let s = self.seen;
        p.seen = rect(s.x - r.x, (s.y - r.y) / k, s.w, s.h / k);
        p.marks.clone_from(&self.marks);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    /// The same for something that leans to the right by so many degrees, around its middle.
    pub fn leaning(&mut self, r: Rect, degrees: f32, draw: impl FnOnce(&mut Painter)) {
        let ((sin, cos), k) = (degrees.to_radians().sin_cos(), self.scale);
        let (x, y) = (self.base.M31 + (r.x + r.w / 2.0) * k, self.base.M32 + (r.y + r.h / 2.0) * k);
        let (w, h) = (r.w / 2.0 * k, r.h / 2.0 * k);
        let base = Matrix3x2 { M11: cos * k, M12: sin * k, M21: -sin * k, M22: cos * k, M31: x - cos * w + sin * h, M32: y - sin * w - cos * h };
        let mut p = Painter::new(self.dc, self.gfx, base, k, (r.w, r.h));
        p.seen = p.area().inset(-r.w, -r.h);
        p.marks.clone_from(&self.marks);
        draw(&mut p);
        drop(p);
        unsafe { self.dc.SetTransform(&self.base) }
    }
    pub fn clip(&mut self, a: Rect) {
        if !self.is_dry() {
            unsafe { self.dc.PushAxisAlignedClip(&r(a), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
        }
        self.clips.push(self.seen);
        let s = self.seen;
        let (x, y) = (s.x.max(a.x), s.y.max(a.y));
        self.seen = rect(x, y, (s.right().min(a.right()) - x).max(0.0), (s.bottom().min(a.bottom()) - y).max(0.0));
    }
    pub fn unclip(&mut self) {
        if let Some(s) = self.clips.pop() {
            self.seen = s;
            if !self.is_dry() {
                unsafe { self.dc.PopAxisAlignedClip() }
            }
        }
    }
    /// Until `out` everything is only painted within these corners.
    pub fn within(&self, a: Rect, radius: f32) {
        if self.notes(22, a, Color::WHITE, radius.to_bits() as u64) {
            return;
        }
        let q = bent(radius, self.bend, a.w, a.h);
        let rounded = || unsafe { self.gfx.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r(a), radiusX: q, radiusY: q }).ok()?.cast::<ID2D1Geometry>().ok() };
        let shape = self.smooth(a, q).and_then(|g| g.cast::<ID2D1Geometry>().ok()).or_else(rounded);
        let how = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r(a),
            geometricMask: std::mem::ManuallyDrop::new(shape),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe { self.dc.PushLayer(&how, None) };
        drop(std::mem::ManuallyDrop::into_inner(how.geometricMask));
    }
    pub fn out(&self) {
        self.exactly([26]);
        if !self.is_dry() {
            unsafe { self.dc.PopLayer() }
        }
    }
    /// Whatever `draw` paints ends without an edge: from `from` on, a part of the width of `a`, there is less and less of
    /// it, and at the right end none.
    pub fn ending(&self, a: Rect, from: f32, draw: impl FnOnce(&Painter)) {
        if self.notes(20, a, Color::WHITE, from.to_bits() as u64) {
            draw(self);
            return self.exactly([27]);
        }
        let stops: Vec<_> = (0..=8).map(|i| i as f32 / 8.0).map(|t| (from + (1.0 - from) * t, Color::BLACK.alpha(1.0 - t * t * (3.0 - 2.0 * t)))).collect();
        let Some(b) = self.gradient(&stops, (a.x, a.y), (a.right(), a.y)) else { return draw(self) };
        let how = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r(a),
            geometricMask: std::mem::ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(b.cast().ok()),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.dc.PushLayer(&how, None);
            draw(self);
            self.dc.PopLayer();
            drop(std::mem::ManuallyDrop::into_inner(how.opacityBrush));
        }
    }
    /// Pixel art in the middle of `a`: every pixel of `b` becomes `times` by `times` whole pixels of the surface.
    pub fn pixels(&self, b: &Bitmap, a: Rect, times: u32) {
        if self.notes(11, a, Color::WHITE, mix(b.id, times as u64)) || !self.sees(a) {
            return;
        }
        let Some(img) = self.upload(b) else { return };
        let (w, h) = ((b.w * times) as f32, (b.h * times) as f32);
        // On whole pixels of the surface, wherever this painter begins on it.
        let at = |from: f32, mid: f32, len: f32| ((from + mid * self.scale - len / 2.0).round() - from) / self.scale;
        let to = rect(at(self.base.M31, a.cx(), w), at(self.base.M32, a.cy(), h), w / self.scale, h / self.scale);
        unsafe { self.dc.DrawBitmap(&img, Some(&r(to)), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
    }
    /// Black pixels of a rounded, blurred box: the shadow texture.
    pub fn raw(&self, w: u32, h: u32, bgra: &[u8]) {
        let b = Bitmap { w, h, bgra: bgra.to_vec(), gpu: Rc::default(), asked: Cell::new(0), is: OnceCell::new(), id: next_id(), less: RefCell::default() };
        if let Some(img) = self.upload(&b) {
            unsafe { self.dc.DrawBitmap(&img, Some(&r(rect(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale))), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) }
        }
    }
}

impl Drop for Painter<'_> {
    fn drop(&mut self) {
        while !self.clips.is_empty() {
            self.unclip();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;

    fn queue() -> windows::System::DispatcherQueueController {
        unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        }
    }

    /// Another language has another typeface stand in for the same signs, and its lines are not as high.
    #[test]
    fn a_text_is_as_high_as_it_is_in_this_language() {
        let shared = || Shared::new(&unsafe { D2D1CreateFactory::<ID2D1Factory1>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap()).unwrap();
        let high = |s: &Shared, tag: &str| {
            s.set_locale(tag);
            s.measure("漢字と骨 直", 40.0, 400, Some(90.0))
        };
        let one = shared();
        for tag in ["ja-JP", "zh-CN", "ko-KR", "zh-TW"] {
            assert_eq!(high(&one, tag), high(&shared(), tag), "{tag}");
        }
    }
    #[test]
    fn a_symbol_looks_the_same_the_second_time() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        for (k, stretch) in [(1.0, 1.0), (1.25, 1.0), (1.5, 1.2), (0.13, 1.0)] {
            for (n, (s, size)) in [("⛅", 14.0), ("🌙", 42.0), ("☀️", 17.0), ("❄", 15.0), ("☁️", 13.0)].into_iter().enumerate() {
                for align in [Align::Left, Align::Center, Align::Right] {
                    let a = rect(20.0 / k + 0.37 * n as f32, 11.3 / k, 130.0, 60.0);
                    let color = Color { a: if n == 3 { 0.6 } else { 1.0 }, ..Color::WHITE };
                    let t = TextStyle { size, weight: 400, align, color, wrap: false };
                    let paint = |kept: bool| {
                        let draw = |p: &mut Painter| {
                            p.fill(p.area(), 0.0, Color { r: 0.2, g: 0.4, b: 0.7, a: 0.8 });
                            let p = Painter::new(p.dc, p.gfx, Matrix3x2 { M11: k, M22: k * stretch, ..Default::default() }, k, (260.0 / k, 160.0 / k));
                            if kept {
                                p.text(s, a, t)
                            } else {
                                p.letters(s, a, t)
                            }
                        };
                        gfx.offscreen(260, 160, 1.0, draw).unwrap()
                    };
                    let (direct, first, again) = (paint(false), paint(true), paint(true));
                    let most = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                    assert!(direct.chunks(4).any(|p| p != &direct[..4]), "{s} is not there");
                    assert_eq!(most(&first, &again), 0);
                    assert!(most(&direct, &first) <= 1, "{s} at {k}: {} apart", most(&direct, &first));
                }
            }
        }
        assert!(!gfx.symbols.borrow().all.is_empty());
    }
    #[test]
    fn a_line_with_symbols_looks_the_same_the_second_time() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let long = "Your order 📦 from the shop on the corner is on its way 🚀";
        for (n, s) in ["🎄 Merry Christmas", "Ça marche ✅ 👩‍👩‍👧‍👦 gy", "مرحبا 🔥 a", long].into_iter().enumerate() {
            for (align, wrap, fade, k) in [
                (Align::Left, false, 0.0, 1.0),
                (Align::Center, false, 0.0, 1.5),
                (Align::Right, false, 0.0, 1.25),
                (Align::Left, true, 0.0, 1.5),
                (Align::Center, true, 0.0, 1.0),
                (Align::Left, false, 24.0, 1.5),
            ] {
                let a = rect(9.0 + 0.37 * n as f32, 7.3, 170.0, 60.0);
                let t = TextStyle { size: 14.0, weight: 600, align, color: Color::WHITE.alpha(0.8), wrap };
                let paint = |kept: bool| {
                    let draw = |p: &mut Painter| {
                        p.fill(p.area(), 0.0, Color { r: 0.2, g: 0.4, b: 0.7, a: 0.8 });
                        let p = Painter::new(p.dc, p.gfx, Matrix3x2 { M11: k, M22: k, ..Default::default() }, k, (300.0 / k, 160.0 / k));
                        match (kept, fade > 0.0 && p.measure(s, t.size, t.weight) > a.w) {
                            (true, _) if fade > 0.0 => p.text_fading(s, a, t, fade),
                            (true, _) => p.text(s, a, t),
                            (false, true) => p.fading(s, a, t, fade),
                            (false, false) => p.letters(s, a, t),
                        }
                    };
                    gfx.offscreen(300, 160, 1.0, draw).unwrap()
                };
                let (direct, first, again) = (paint(false), paint(true), paint(true));
                let most = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(direct.chunks(4).any(|p| p != &direct[..4]) && first == again);
                assert!(most(&direct, &first) <= 2, "{s} {align:?} {wrap} {fade}: {} apart", most(&direct, &first));
            }
        }
        // However many there are, they do not take more than they may.
        for n in 0..400 {
            let t = TextStyle { size: 14.0, weight: 400, align: Align::Left, color: Color::WHITE, wrap: false };
            gfx.offscreen(400, 40, 1.0, |p| p.text(&format!("☁ {n} and some more words for a line"), rect(0.0, 0.0, 400.0, 30.0), t)).unwrap();
        }
        let kept = gfx.symbols.borrow();
        assert_eq!(kept.bytes, kept.all.values().map(|b| b.bgra.len()).sum::<usize>());
        assert!(kept.bytes <= Kept::MOST && kept.all.len() > 50 && kept.all.len() < 400, "{} of {} bytes", kept.all.len(), kept.bytes);
    }
    /// How long this thread has worked. A clock would also count while it waits for its turn on a busy computer.
    fn worked() -> std::time::Duration {
        use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        let mut t = [windows::Win32::Foundation::FILETIME::default(); 4];
        let [a, b, kernel, user] = &mut t;
        unsafe { GetThreadTimes(GetCurrentThread(), a, b, kernel, user) }.unwrap();
        let ns = |t: &windows::Win32::Foundation::FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) * 100;
        std::time::Duration::from_nanos(ns(&t[2]) + ns(&t[3]))
    }
    /// The system paints symbols of several colours also where nobody can see them, a millisecond each. A film can be called whatever
    /// its maker likes, and its name is in the bar.
    #[test]
    fn a_name_without_an_end_costs_no_more_than_what_is_seen_of_it() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let a = rect(10.0, 5.0, 300.0, 30.0);
        let t = TextStyle { size: 14.0, weight: 400, align: Align::Left, color: Color::WHITE, wrap: false };
        let paint = |s: &str, fades: bool| gfx.offscreen(320, 40, 1.0, |p| if fades { p.text_fading(s, a, t, 24.0) } else { p.text(s, a, t) }).unwrap();
        for one in ["👩‍👩‍👧‍👦🏳️‍🌈", "🔥a", "e\u{301}\u{302}x", "Wort ", "مرحبا ", "a שלום 🔥"] {
            for fades in [true, false] {
                // So long is what a browser hands on of the title of a page.
                let (seen, all) = (one.repeat(400 / one.chars().count()), one.repeat(4096 / one.chars().count()));
                paint(&seen, fades);
                let took = |s: &str| {
                    let at = worked();
                    (paint(s, fades), worked() - at)
                };
                let ((few, short), (many, long)) = (took(&seen), took(&all));
                println!("{one:?} {fades}: {short:?}, {long:?}");
                assert!(long < short * 4 + std::time::Duration::from_millis(1500), "{one}: {short:?}, {long:?}");
                // What is written from right to left shows its end there.
                if !one.contains(|c| ('\u{590}'..'\u{900}').contains(&c)) {
                    assert!(few == many, "{one}: it looks different");
                }
            }
        }
    }
    /// A list of letters whose subjects have symbols in them, painted as while somebody goes through it, and the same without.
    /// `cargo test --workspace --profile fast what_symbols_in_a_list_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures"]
    fn what_symbols_in_a_list_cost() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        let signs = ["🎄", "🔥", "🎁", "👩‍👩‍👧‍👦", "🏳️‍🌈", "✅", "🚀", "❤️", "😂", "👍🏽", "📦", "🧈"];
        for (name, per_row, different) in [("none", 0, 1), ("one in each row", 1, 12), ("three in each row", 3, 12), ("three, all the same", 3, 1)] {
            let rows: Vec<String> = (0..14)
                .map(|n| {
                    let own: String = (0..per_row).map(|i| signs[(n * per_row + i) % different]).collect();
                    format!("{own} Your order number {n} is on its way to you")
                })
                .collect();
            let mut took: Vec<f64> = (0..12)
                .map(|round| {
                    let at = std::time::Instant::now();
                    let draw = |p: &mut Painter| {
                        for (n, row) in rows.iter().enumerate() {
                            let t = TextStyle { size: 14.0, weight: 600, align: Align::Left, color: Color::WHITE, wrap: false };
                            p.text(row, rect(16.0, n as f32 * 52.0 + (round % 4) as f32 * 0.5, 380.0, 24.0), t);
                        }
                    };
                    gfx.offscreen(660, 1200, 1.5, draw).unwrap();
                    at.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            let first = took.remove(0);
            took.sort_by(f64::total_cmp);
            println!("{name}: first {first:.1} ms, then median {:.1}, worst {:.1}", took[5], took[10]);
        }
    }
    #[test]
    fn every_pixel_counts_in_a_smaller_picture() {
        let one = |v: u8| [v, v, v, 255];
        let from: Vec<u8> = [0, 100, 200, 60, 20, 40].into_iter().flat_map(one).collect();
        assert_eq!(averaged(&from, (3, 2), (1, 1)), one(70));
        // The one in the middle belongs to both sides.
        assert_eq!(averaged(&from[..12], (3, 1), (2, 1)), [one(33), one(167)].concat());
        assert_eq!(averaged(&from, (3, 2), (3, 2)), from);
    }
    #[test]
    fn a_picture_made_smaller_before_looks_as_it_did() {
        let _queue = queue();
        let gfx = Gfx::new().unwrap();
        // A round icon with a mark in it, as they are.
        let icon = |n: u32| {
            let at = |i: u32| {
                let (x, y) = ((i % n) as f32 / n as f32 - 0.5, (i / n) as f32 / n as f32 - 0.5);
                match x.hypot(y) {
                    d if d > 0.48 => [0; 4],
                    _ if x.abs() < 0.08 || (x - y).abs() < 0.06 => [250, 250, 250, 255],
                    _ => [(200.0 + 100.0 * y) as u8, (90.0 - 100.0 * x) as u8, 40, 255],
                }
            };
            Bitmap::new(n, n, (0..n * n).flat_map(at).collect())
        };
        for n in [64, 57, 256] {
            let b = icon(n);
            for size in [1.0f32, 2.0, 3.3, 5.0, 7.0, 12.0, 14.0, 40.0] {
                let paint = |direct: bool| {
                    let draw = |p: &mut Painter| {
                        let a = rect(4.0, 4.0, size, size);
                        if direct {
                            let img = p.upload(&b).unwrap();
                            unsafe { p.dc.DrawBitmap(&img, Some(&r(a)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
                        } else {
                            p.image_fit(&b, a, 1.0);
                        }
                    };
                    gfx.offscreen(60, 60, 1.0, draw).unwrap()
                };
                let (was, now) = (paint(true), paint(false));
                if size * 8.0 > n as f32 {
                    assert!(was == now, "{n} to {size} is painted as it always was");
                    continue;
                }
                // The system's own way is off by a hundred for the last pixel of a large one.
                let middle = |v: &[u8], n: f32| -> [f32; 4] { std::array::from_fn(|c| v.iter().skip(c).step_by(4).map(|v| *v as f32).sum::<f32>() / n) };
                let (all, seen) = (middle(&b.bgra, (n * n) as f32), middle(&now, size * size));
                assert!(all.iter().zip(seen).all(|(a, b)| (a - b).abs() < 14.0), "{n} to {size}: {seen:?} for {all:?}");
            }
        }
    }
    #[test]
    fn a_word_is_no_symbol() {
        assert!(["⛅", "☁️", "🌙"].iter().all(|s| is_symbol(s)));
        assert!(["", "a", "18°", "⛅ 18°", "🌙🌙", "é"].iter().all(|s| !is_symbol(s)));
        assert!(["⛅ 18°", "a 🧈", "❤️", "1️⃣", "⌚"].iter().all(|s| has_symbols(s)) && ["", "18° – “é” … • → 漢字", "мир"].iter().all(|s| !has_symbols(s)));
    }
}
