// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Emojis as pictures, drawn with the typeface of Windows. One of them takes some 4 ms, so it is drawn once and kept in a file.
use crate::image::{decode, png, Pixels};
use std::collections::HashMap;
use std::fs::{create_dir_all, File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

const FACE: PCWSTR = w!("Segoe UI Emoji");
/// How large the letters are in their square.
const FILLS: f32 = 0.7;

/// Unpack what `tools/emoji.mjs` made.
pub fn unpack(packed: &[u8]) -> Option<String> {
    let mut out = String::new();
    ruzstd::decoding::StreamingDecoder::new(packed).ok()?.read_to_string(&mut out).ok()?;
    Some(out)
}

pub struct Pen {
    write: IDWriteFactory,
    look: IDWriteTextFormat,
    font: IDWriteFont,
    on: ID2D1RenderTarget,
    ink: ID2D1SolidColorBrush,
    sheet: IWICBitmap,
    side: u32,
    kept: Option<Kept>,
}
impl Pen {
    /// `side`: how large the pictures are, in pixels. `kept`: the folder for those that are drawn.
    pub fn new(side: u32, kept: Option<&Path>) -> Result<Pen> {
        unsafe {
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut all = None;
            write.GetSystemFontCollection(&mut all, false)?;
            let (all, mut n, mut there) = (all.ok_or(Error::from(E_FAIL))?, 0, BOOL(0));
            all.FindFamilyName(FACE, &mut n, &mut there)?;
            if !there.as_bool() {
                return Err(E_FAIL.into());
            }
            let font = all.GetFontFamily(n)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?;
            let look = write.CreateTextFormat(FACE, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, side as f32 * FILLS, w!(""))?;
            look.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            look.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            look.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let sheet = wic.CreateBitmap(side, side, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let on = d2d.CreateWicBitmapRenderTarget(
                &sheet,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )?;
            on.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let ink = on.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, None)?;
            let kept = kept.and_then(|dir| Kept::open(dir, side, stamp(&font).unwrap_or(0)));
            Ok(Pen { write, look, font, on, ink, sheet, side, kept })
        }
    }
    fn lay(&self, s: &str) -> Result<IDWriteTextLayout> {
        let side = self.side as f32;
        unsafe { self.write.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), &self.look, side, side) }
    }
    /// Whether the typeface has it, as one sign.
    pub fn has(&self, s: &str) -> bool {
        let known = s.chars().filter(|c| !matches!(c, '\u{fe0f}' | '\u{200d}')).all(|c| unsafe { self.font.HasCharacter(c as u32) }.is_ok_and(|b| b.as_bool()));
        let mut m = DWRITE_TEXT_METRICS::default();
        // Of a pair that it does not know as one it would show both.
        known && self.lay(s).and_then(|l| unsafe { l.GetMetrics(&mut m) }).is_ok() && m.width < self.side as f32 * FILLS * 1.7
    }
    /// It is in the file already.
    pub fn is_kept(&self, s: &str) -> bool {
        self.kept.as_ref().is_some_and(|k| k.all.contains_key(s))
    }
    /// From the file, or drawn and put there.
    pub fn picture(&mut self, s: &str) -> Option<Pixels> {
        let side = self.side;
        let kept = self.kept.as_mut().and_then(|k| k.get(s)).and_then(|b| decode(&b, 0).ok()).filter(|p| (p.w, p.h) == (side, side));
        if kept.is_some() {
            return kept;
        }
        let p = self.draw(s).ok()?;
        if let Some(k) = &mut self.kept {
            if let Ok(b) = png(&p) {
                k.add(s, &b);
            }
        }
        Some(p)
    }
    fn draw(&self, s: &str) -> Result<Pixels> {
        let l = self.lay(s)?;
        unsafe {
            self.on.BeginDraw();
            self.on.Clear(None);
            self.on.DrawTextLayout(Default::default(), &l, &self.ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            self.on.EndDraw(None, None)?;
            let mut bgra = vec![0; (self.side * self.side * 4) as usize];
            self.sheet.CopyPixels(std::ptr::null(), self.side * 4, &mut bgra)?;
            Ok(Pixels { w: self.side, h: self.side, bgra })
        }
    }
}
/// Another version of the typeface may draw them in another way.
fn stamp(font: &IDWriteFont) -> Result<u64> {
    unsafe {
        let (mut n, mut file) = (1, None);
        font.CreateFontFace()?.GetFiles(&mut n, Some(&mut file))?;
        let file = file.ok_or(Error::from(E_FAIL))?;
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size)?;
        let from = file.GetLoader()?.CreateStreamFromKey(key, size)?;
        Ok(from.GetFileSize()?.rotate_left(20) ^ from.GetLastWriteTime()?)
    }
}

/// What was drawn, one after the other: how long its name and its picture are, and then both.
struct Kept {
    f: File,
    all: HashMap<String, (u64, u32)>,
    end: u64,
}
/// Before them: what this is, and for which typeface.
const HEAD: u64 = 16;
impl Kept {
    /// Only one program at a time has it. Another one draws what it needs.
    fn open(dir: &Path, side: u32, font: u64) -> Option<Kept> {
        create_dir_all(dir).ok()?;
        let f = OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(dir.join(format!("{side}.bin"))).ok()?;
        let head: Vec<u8> = b"EMOJIS 1".iter().copied().chain(font.to_le_bytes()).collect();
        let len = f.metadata().ok()?.len();
        let mut k = Kept { f, all: HashMap::new(), end: HEAD };
        let mut r = BufReader::with_capacity(1 << 16, &k.f);
        let mut there = [0u8; HEAD as usize];
        if r.read_exact(&mut there).is_ok() && there[..] == head[..] {
            loop {
                let (mut n, mut name) = ([0u8; 6], [0u8; 64]);
                if r.read_exact(&mut n).is_err() {
                    break;
                }
                let (a, b) = (u16::from_le_bytes([n[0], n[1]]) as usize, u32::from_le_bytes([n[2], n[3], n[4], n[5]]));
                let at = k.end + 6 + a as u64;
                // The end of it may be missing if the computer went off just then.
                if a > name.len() || at + b as u64 > len || r.read_exact(&mut name[..a]).is_err() || r.seek_relative(b as i64).is_err() {
                    break;
                }
                let Ok(s) = std::str::from_utf8(&name[..a]) else { break };
                k.all.insert(s.into(), (at, b));
                k.end = at + b as u64;
            }
        } else {
            k.f.set_len(0).ok()?;
            k.f.seek(SeekFrom::Start(0)).ok()?;
            k.f.write_all(&head).ok()?;
        }
        Some(k)
    }
    fn get(&mut self, s: &str) -> Option<Vec<u8>> {
        let (at, n) = *self.all.get(s)?;
        let mut b = vec![0; n as usize];
        self.f.seek(SeekFrom::Start(at)).ok()?;
        self.f.read_exact(&mut b).ok()?;
        Some(b)
    }
    fn add(&mut self, s: &str, png: &[u8]) {
        let b: Vec<u8> = (s.len() as u16).to_le_bytes().into_iter().chain((png.len() as u32).to_le_bytes()).chain(s.bytes()).chain(png.iter().copied()).collect();
        // What fails is drawn again another time.
        if self.f.seek(SeekFrom::Start(self.end)).is_ok() && self.f.write_all(&b).is_ok() {
            self.all.insert(s.into(), (self.end + 6 + s.len() as u64, png.len() as u32));
            self.end += b.len() as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    /// On a thread of its own, as in the program.
    fn aside<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = channel();
        crate::util::urgent_thread("emoji", move || tx.send(f()).unwrap());
        rx.recv().unwrap()
    }
    #[test]
    fn they_are_drawn_in_colour_once_and_kept() {
        aside(|| {
            let dir = std::env::temp_dir().join(format!("smooth-emoji-{}", std::process::id()));
            let Ok(mut pen) = Pen::new(54, Some(&dir)) else { return println!("no such typeface here") };
            let p = pen.picture("❤️").unwrap();
            let c = &p.bgra[(27 * 54 + 27) * 4..][..4];
            assert!(c[2] > 150 && c[0] < 120 && c[3] == 255, "a red heart: {c:?}");
            assert!(p.bgra[..54 * 4].iter().all(|b| *b == 0), "nothing touches its edge");
            // A second program has no file while the first is there, and draws the same.
            let mut other = Pen::new(54, Some(&dir)).unwrap();
            assert!(other.kept.is_none() && other.picture("❤️").unwrap() == p);
            assert!(pen.picture("👋🏽").unwrap() != pen.picture("👋").unwrap());
            drop(pen);
            // The computer went off in the middle of the last one.
            let file = dir.join("54.bin");
            let f = OpenOptions::new().write(true).open(&file).unwrap();
            f.set_len(f.metadata().unwrap().len() - 9).unwrap();
            drop(f);
            let mut pen = Pen::new(54, Some(&dir)).unwrap();
            assert!(pen.is_kept("❤️") && pen.is_kept("👋🏽") && !pen.is_kept("👋"));
            // At its soft edges a file rounds in its own way.
            let again = pen.picture("❤️").unwrap();
            assert!(again.bgra.iter().zip(&p.bgra).all(|(a, b)| a.abs_diff(*b) <= 3));
            assert!(pen.picture("👋").is_some() && pen.is_kept("👋"));
            drop(pen);
            // Another typeface, or something else altogether: begun anew.
            std::fs::write(&file, b"EMOJIS 1 of some other one, and more").unwrap();
            assert!(!Pen::new(54, Some(&dir)).unwrap().is_kept("❤️"));
            let _ = std::fs::remove_dir_all(&dir);
        })
    }
    #[test]
    fn what_the_typeface_lacks_is_known() {
        aside(|| {
            let Ok(pen) = Pen::new(54, None) else { return };
            assert!(pen.has("👩🏽‍❤️‍👨🏽") && pen.has("❤️") && pen.has("😀"));
            assert!(!pen.has("\u{1faff}\u{1faff}") && !pen.has("😀😀"), "nothing that looks like two");
        })
    }
    #[test]
    #[ignore = "draws all of them"]
    fn all_of_them_have_room() {
        aside(|| {
            let mut pen = Pen::new(54, None).unwrap();
            let all = unpack(include_bytes!("../../shell/res/emoji/emoji.zst")).unwrap();
            let all: Vec<&str> = all.lines().filter_map(|l| l.split_once('\t')).map(|l| l.0).filter(|s| pen.has(s)).collect();
            let cut = |p: &Pixels| p.bgra.as_chunks::<4>().0.iter().enumerate().any(|(i, c)| c[3] > 40 && (i % 54 == 0 || i % 54 == 53 || i / 54 == 0 || i / 54 == 53));
            let bad: Vec<&str> = all.iter().copied().filter(|s| cut(&pen.picture(s).unwrap())).collect();
            println!("{} of {}: {bad:?}", bad.len(), all.len());
            assert!(bad.is_empty());
        })
    }
    #[test]
    fn what_is_packed_comes_out() {
        let all = unpack(include_bytes!("../../shell/res/emoji/emoji.zst")).unwrap();
        assert!(all.starts_with("#\n😀\t") && all.lines().count() > 1500);
        assert!(unpack(b"nothing").is_none());
    }
}
