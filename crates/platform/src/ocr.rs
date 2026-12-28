//! Reads the words in a picture with what Windows brings along. Nothing leaves the computer.
//! The approach is that of Smooth's pull request 302, by VitorAf0nso.
use windows::core::*;
use windows::Graphics::Imaging::*;
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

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
/// enlarged towards it, but not more than three times.
const ENOUGH: f64 = 3200.0;

/// One line of text for each line in the picture; empty if there are none. Takes a while.
pub fn read(path: &str) -> std::result::Result<String, Failed> {
    // In the order of the languages in the settings of Windows. Nothing comes back when none of them can be read.
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| Failed::NoLanguage)?;
    let bytes = std::fs::read(path).map_err(|e| Failed::Unreadable(e.to_string()))?;
    let found = engine.RecognizeAsync(&picture(&bytes, OcrEngine::MaxImageDimension()?)?)?.join()?;
    let lines: Vec<String> = found.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string()).collect();
    Ok(lines.join("\r\n"))
}

/// The picture as the reader wants it: no longer a side than it takes, small ones enlarged, nothing see-through.
fn picture(bytes: &[u8], most: u32) -> Result<SoftwareBitmap> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    let long = w.max(h).max(1);
    let k = (ENOUGH / long as f64).clamp(1.0, 3.0).min(most as f64 / long as f64);
    let (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
    let size = BitmapTransform::new()?;
    size.SetScaledWidth(w)?;
    size.SetScaledHeight(h)?;
    // Cubic keeps small letters apart when enlarged, Fant when shrunk.
    size.SetInterpolationMode(if k > 1.0 { BitmapInterpolationMode::Cubic } else { BitmapInterpolationMode::Fant })?;
    let data = decoder
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &size, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?
        .join()?;
    let mut pixels = data.DetachPixelData()?.to_vec();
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
