//! Reads the words in a picture with what Windows brings along. Nothing leaves the computer.
//! The approach is that of Smooth's pull request 302, by VitorAf0nso.
use crate::image::{self, Pixels};
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::Graphics::Imaging::*;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Imaging::*;

/// Why there is nothing to show.
#[derive(Debug)]
pub enum Failed {
    /// None of the user's languages has the part of Windows that reads.
    NoLanguage,
    /// What Windows answered.
    Unreadable(String),
}
impl From<Error> for Failed {
    fn from(e: Error) -> Self {
        Failed::Unreadable(e.message())
    }
}

/// The reader misses small letters, and screenshots are full of them: a picture whose longer side is shorter than this is
/// enlarged towards it, but not more than three times. All of a screen is enlarged to twice its size, which halves the mistakes.
const ENOUGH: f64 = 3200.0;
fn larger(long: u32, most: u32) -> f64 {
    let long = long.max(1) as f64;
    let k = if long <= 4000.0 { (ENOUGH / long).clamp(2.0, 3.0) } else { 1.0 };
    k.min(most as f64 / long)
}

/// For a test: Windows has nothing to read with.
pub static BLIND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// For a test: it takes so many milliseconds more.
pub static SLOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A word, and where it is in the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub at: Rect,
}
/// The words of one line, from the left.
pub type Line = Vec<Word>;

/// One line of text for each line in the picture; empty if there are none. Takes a while.
pub fn read(bytes: &[u8]) -> std::result::Result<String, Failed> {
    Ok(told(&words(&image::decode(bytes, 0)?)?))
}
/// As one text.
pub fn told(lines: &[Line]) -> String {
    lines.iter().map(|l| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\r\n")
}

/// The same with the place of each word, in pixels of the picture.
pub fn words(p: &Pixels) -> std::result::Result<Vec<Line>, Failed> {
    if BLIND.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(Failed::NoLanguage);
    }
    match SLOW.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {}
        ms => std::thread::sleep(std::time::Duration::from_millis(ms)),
    }
    // In the order of the languages in the settings of Windows. Nothing comes back when none of them can be read.
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| Failed::NoLanguage)?;
    let k = larger(p.w.max(p.h), OcrEngine::MaxImageDimension()?);
    let found = engine.RecognizeAsync(&picture(p, k)?)?.join()?;
    let word = |w: windows::Media::Ocr::OcrWord| {
        let (r, k) = (w.BoundingRect().ok()?, k as f32);
        Some(Word { text: w.Text().ok()?.to_string(), at: rect(r.X / k, r.Y / k, r.Width / k, r.Height / k) })
    };
    Ok(found.Lines()?.into_iter().filter_map(|l| Some(l.Words().ok()?.into_iter().filter_map(word).collect())).collect())
}

/// The picture as the reader wants it: `k` times as large, nothing see-through.
fn picture(p: &Pixels, k: f64) -> Result<SoftwareBitmap> {
    let (w, h) = (((p.w as f64 * k) as u32).max(1), ((p.h as f64 * k) as u32).max(1));
    // Cubic keeps small letters apart when enlarged, Fant when shrunk.
    let how = if k > 1.0 { WICBitmapInterpolationModeCubic } else { WICBitmapInterpolationModeFant };
    let mut pixels = image::scaled(p, w, h, how)?;
    flatten(&mut pixels);
    let writer = DataWriter::new()?;
    writer.WriteBytes(&pixels)?;
    SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Premultiplied)
}

/// Puts a ground behind what is see-through, dark behind light ink and white behind dark ink. Premultiplied BGRA.
fn flatten(pixels: &mut [u8]) {
    let (pixels, _) = pixels.as_chunks_mut::<4>();
    let (mut light, mut ink) = (0u64, 0u64);
    for p in pixels.iter().filter(|p| p[3] < 255) {
        light += p[0] as u64 + p[1] as u64 + p[2] as u64;
        ink += 3 * p[3] as u64;
    }
    let ground: u32 = if ink > 0 && light * 2 > ink { 32 } else { 255 };
    for p in pixels.iter_mut().filter(|p| p[3] < 255) {
        let under = ground * (255 - p[3] as u32) / 255;
        for c in &mut p[..3] {
            *c = (*c as u32 + under).min(255) as u8;
        }
        p[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    /// Windows may not have the part that reads, as on a server.
    #[test]
    fn each_word_is_where_it_stands() {
        let screen = crate::util::Monitor { id: 3, name: String::new(), x: 0, y: 0, w: 1920, h: 1080, scale: 1.0, primary: true };
        let page = crate::screen::panes(&[], std::slice::from_ref(&screen))[1];
        let p = crate::screen::alone(page.win, std::time::Duration::from_secs(1)).unwrap();
        let since = std::time::Instant::now();
        let Ok(lines) = super::words(&p) else { return };
        println!("{}x{} read in {:?}", p.w, p.h, since.elapsed());
        let all = super::told(&lines);
        assert!(all.contains("Deux jours autour du lac") && all.contains("Comptez trois heures"), "{all}");
        let w = lines.iter().flatten().find(|w| w.text == "Comptez").unwrap();
        // It was written at 24, 321.
        assert!((w.at.x - 24.0).abs() < 4.0 && (w.at.cy() - 331.0).abs() < 8.0, "{:?}", w.at);
    }
    #[test]
    fn see_through_gets_a_ground_that_shows_the_ink() {
        // Black ink on nothing, then white ink on nothing.
        let mut dark = [0, 0, 0, 0, 0, 0, 0, 255];
        super::flatten(&mut dark);
        assert_eq!(dark, [255, 255, 255, 255, 0, 0, 0, 255]);
        let mut light = [0, 0, 0, 0, 200, 200, 200, 200];
        super::flatten(&mut light);
        assert_eq!(light, [32, 32, 32, 255, 206, 206, 206, 255]);
    }
}
