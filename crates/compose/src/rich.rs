//! Text with more than one voice in it: bold, italic, letters of equal width, several colours. It is laid out once and
//! kept, painted as often as somebody likes, also only a part of it, and it knows where each of its letters stands.
//! Positions count UTF-16 units, as DirectWrite does.
use crate::painter::{mark, mix, v2, Align, Painter, Shared};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::ops::Range;
use windows::core::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;

/// How all of it is written, where nothing else is said.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub size: f32,
    pub weight: u16,
    /// From one line to the next.
    pub line: f32,
    pub align: Align,
    /// Letters of equal width.
    pub mono: bool,
}
/// Some of it that is written otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Run {
    pub from: u32,
    pub to: u32,
    pub weight: Option<u16>,
    pub italic: bool,
    pub mono: bool,
    pub under: bool,
    pub strike: bool,
    /// Which of the colours it is painted in.
    pub ink: u8,
}
/// Letters of equal width look larger than others of the same size.
const LESS: f32 = 0.92;
const BOX: f32 = 4.5;

pub struct Rich {
    layout: IDWriteTextLayout,
    /// As much room as it takes.
    pub w: f32,
    pub h: f32,
    pub line: f32,
    pub len: u32,
    inks: Vec<(u32, u32, u8)>,
    mark: u64,
}

impl Shared {
    fn mono(&self) -> HSTRING {
        ["Cascadia Mono", "Consolas"].into_iter().find(|f| self.has_family(f)).unwrap_or("Courier New").into()
    }
    /// Lay it out in lines no wider than `w`.
    pub fn rich(&self, text: &str, voice: Voice, runs: &[Run], w: f32) -> Result<Rich> {
        crate::tally::add(crate::tally::What::Text, 1);
        let utf: Vec<u16> = text.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let size = if voice.mono { voice.size * LESS } else { voice.size };
            let f = self.format(size, voice.weight, voice.align, true, false)?;
            let l = self.dwrite.CreateTextLayout(&utf, &f, w, 1e6)?;
            // The same for every line, whatever typeface a sign in it comes from.
            l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, voice.line, (voice.line / 2.0 + voice.size * 0.36).round())?;
            // A word longer than the line is broken rather than cut.
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_NONE, ..Default::default() }, None)?;
            let all = DWRITE_TEXT_RANGE { startPosition: 0, length: utf.len() as u32 };
            l.SetTypography(&self.tabular, all)?;
            let mono = if voice.mono || runs.iter().any(|r| r.mono) { self.mono() } else { HSTRING::new() };
            if voice.mono {
                l.SetFontFamilyName(&mono, all)?;
            }
            for r in runs {
                let at = DWRITE_TEXT_RANGE { startPosition: r.from, length: r.to.saturating_sub(r.from) };
                if let Some(w) = r.weight {
                    l.SetFontWeight(DWRITE_FONT_WEIGHT(w as i32), at)?;
                }
                if r.italic {
                    l.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, at)?;
                }
                if r.mono && !voice.mono {
                    l.SetFontFamilyName(&mono, at)?;
                    l.SetFontSize(size * LESS, at)?;
                    // Room for the box behind it, which belongs to its first and its last letter.
                    if let (Ok(l), true) = (l.cast::<IDWriteTextLayout1>(), at.length > 0) {
                        let one = |i| DWRITE_TEXT_RANGE { startPosition: i, length: 1 };
                        l.SetCharacterSpacing(BOX, if at.length == 1 { BOX } else { 0.0 }, 0.0, one(r.from))?;
                        if at.length > 1 {
                            l.SetCharacterSpacing(0.0, BOX, 0.0, one(r.to - 1))?;
                        }
                    }
                }
                if r.under {
                    l.SetUnderline(true, at)?;
                }
                if r.strike {
                    l.SetStrikethrough(true, at)?;
                }
            }
            l.GetMetrics(&mut m)?;
            let look = mark((voice.size.to_bits(), voice.weight, voice.line.to_bits(), voice.align, voice.mono, w.to_bits(), runs));
            let inks = runs.iter().filter(|r| r.ink != 0).map(|r| (r.from, r.to, r.ink)).collect();
            Ok(Rich { w: m.widthIncludingTrailingWhitespace, h: m.height, line: voice.line, len: utf.len() as u32, inks, mark: mix(mark(text), look), layout: l })
        }
    }
}

impl Rich {
    /// The letter at a point, or the nearest one: where a caret would go.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        let (mut trail, mut inside, mut m) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        match unsafe { self.layout.HitTestPoint(x, y.clamp(0.0, (self.h - 1.0).max(0.0)), &mut trail, &mut inside, &mut m) } {
            Ok(()) => (m.textPosition + if trail.as_bool() { m.length } else { 0 }).min(self.len),
            Err(_) => 0,
        }
    }
    /// Where a caret stands before this letter: its left, top and height.
    pub fn caret(&self, at: u32) -> (f32, f32, f32) {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let _ = unsafe { self.layout.HitTestTextPosition(at, false, &mut x, &mut y, &mut m) };
        (x, m.top, m.height)
    }
    /// The places of some of it, one for each line at least.
    pub fn rects(&self, r: Range<u32>) -> Vec<Rect> {
        let r = r.start..r.end.min(self.len);
        if r.is_empty() {
            return vec![];
        }
        let mut n = 0;
        let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); 8];
        unsafe {
            if self.layout.HitTestTextRange(r.start, r.end - r.start, 0.0, 0.0, Some(&mut v), &mut n).is_err() {
                v.resize(n as usize, Default::default());
                if self.layout.HitTestTextRange(r.start, r.end - r.start, 0.0, 0.0, Some(&mut v), &mut n).is_err() {
                    return vec![];
                }
            }
        }
        v.truncate(n as usize);
        v.iter().map(|m| rect(m.left, m.top, m.width, m.height)).collect()
    }
    /// How narrow it can be without breaking a word.
    pub fn least(&self) -> f32 {
        unsafe { self.layout.DetermineMinWidth() }.unwrap_or(0.0)
    }
}

impl Painter<'_> {
    /// `only`: nothing but this part of it. `inks`: the first is for all that has no other.
    pub fn rich(&self, t: &Rich, at: (f32, f32), inks: &[Color], only: Option<Range<u32>>) {
        let Some(first) = inks.first().copied() else { return };
        let a = rect(at.0, at.1, t.w, t.h);
        if self.is_dry() {
            let part = only.map_or(0, |r| mix(r.start as u64, r.end as u64));
            self.exactly(inks.iter().flat_map(|c| [c.r, c.g, c.b, c.a]).map(|v| v.to_bits() as u64));
            return self.said(a, first, mix(t.mark, part));
        }
        if !self.sees(a) {
            return;
        }
        let brush = |c: Color| self.brush(c);
        let (Some(b), Some(none)) = (brush(first), brush(first.alpha(0.0))) else { return };
        unsafe {
            let set = |from: u32, to: u32, b: Option<&ID2D1SolidColorBrush>| {
                if from < to {
                    let b = b.and_then(|b| b.cast::<IUnknown>().ok());
                    let _ = t.layout.SetDrawingEffect(b.as_ref(), DWRITE_TEXT_RANGE { startPosition: from, length: to - from });
                }
            };
            for (i, c) in inks.iter().enumerate().skip(1) {
                let mut mine = t.inks.iter().filter(|r| r.2 as usize == i).peekable();
                if mine.peek().is_some() {
                    let b = brush(*c);
                    mine.for_each(|r| set(r.0, r.1.min(t.len), b.as_ref()));
                }
            }
            if let Some(r) = only {
                set(0, r.start.min(t.len), Some(&none));
                set(r.end, t.len, Some(&none));
            }
            self.dc.DrawTextLayout(v2(at.0, at.1), &t.layout, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            // The text outlives its page, and a brush the whole device it is from.
            set(0, t.len, None);
        }
    }
    fn said(&self, a: Rect, c: Color, more: u64) {
        self.notes(14, a, c, more);
        self.spoke(more);
    }
}
