// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The microphone, for dictation and nothing else. It is open for as long as a `Mic` lives, and Windows shows that it is.
//!
//! What it hears is handed on in memory and forgotten. None of it is ever written anywhere.
use smooth_core::dictation::Deaf;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;

/// What the engine wants: one channel, so many numbers a second.
pub const RATE: u32 = 16_000;

/// Where the sound comes from. In a test it is a file.
pub trait Source {
    /// From now on it hears. Until then nothing does, however long it took to get here.
    fn start(&mut self) -> std::result::Result<(), Deaf> {
        Ok(())
    }
    /// Wait a moment for more, and add it. It returns within some twenty milliseconds, so that nobody waits for it to stop.
    fn read(&mut self, to: &mut Vec<f32>) -> std::result::Result<(), Deaf>;
}

struct Closed(HANDLE);
impl Drop for Closed {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Mic {
    client: IAudioClient,
    sound: IAudioCaptureClient,
    comes: Closed,
}
impl Mic {
    /// The one Windows uses by default, ready to be started. Nothing else in this program opens one.
    pub fn open() -> std::result::Result<Mic, Deaf> {
        // The microphone belongs to whoever sits here. No test may ever hear them, not even by mistake.
        if cfg!(test) || crate::util::testing() {
            return Err(Deaf::None);
        }
        Self::begin().map_err(|e| why(&e, false))
    }
    fn begin() -> Result<Mic> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = all.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
            const FLOAT: u16 = 3;
            let f = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
            // Whatever the microphone gives, Windows makes this of it. It keeps a second for us, should we be late.
            let how = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 10_000_000, 0, &f, None)?;
            let comes = Closed(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(comes.0)?;
            let sound = client.GetService()?;
            Ok(Mic { client, sound, comes })
        }
    }
    fn next(&mut self, to: &mut Vec<f32>) -> Result<()> {
        unsafe {
            WaitForSingleObject(self.comes.0, 20);
            while self.sound.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                self.sound.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                // Silence counts as well: it is by that the engine knows where a sentence ends.
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                    to.resize(to.len() + n as usize, 0.0);
                } else {
                    to.extend(std::slice::from_raw_parts(p as *const f32, n as usize).iter().map(|v| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 }));
                }
                self.sound.ReleaseBuffer(n)?;
            }
            Ok(())
        }
    }
}
impl Source for Mic {
    fn start(&mut self) -> std::result::Result<(), Deaf> {
        unsafe { self.client.Start() }.map_err(|e| why(&e, false))
    }
    fn read(&mut self, to: &mut Vec<f32>) -> std::result::Result<(), Deaf> {
        self.next(to).map_err(|e| why(&e, true))
    }
}
impl Drop for Mic {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// `open`: it has worked until now.
fn why(e: &Error, open: bool) -> Deaf {
    const NOT_FOUND: HRESULT = ERROR_NOT_FOUND.to_hresult();
    match e.code() {
        E_ACCESSDENIED => Deaf::Refused,
        _ if open => Deaf::Unplugged,
        NOT_FOUND | AUDCLNT_E_DEVICE_INVALIDATED => Deaf::None,
        _ => Deaf::Busy,
    }
}

/// A recording, as fast as somebody would say it: one channel at 16 kHz. It is followed by silence, as a room is.
pub struct Recording {
    sound: Vec<f32>,
    at: usize,
    since: std::time::Instant,
    /// After so much of it, somebody pulls the plug.
    pub ends: Option<usize>,
}
impl Recording {
    pub fn new(sound: Vec<f32>) -> Recording {
        Recording { sound, at: 0, since: std::time::Instant::now(), ends: None }
    }
    pub fn seconds(&self) -> f64 {
        self.sound.len() as f64 / RATE as f64
    }
    /// From a WAV file, with whole numbers or fractions.
    pub fn open(path: &std::path::Path) -> Option<Recording> {
        Some(Self::new(wav(&std::fs::read(path).ok()?)?))
    }
}
impl Source for Recording {
    fn read(&mut self, to: &mut Vec<f32>) -> std::result::Result<(), Deaf> {
        std::thread::sleep(Duration::from_millis(10));
        let due = (self.since.elapsed().as_secs_f64() * RATE as f64) as usize;
        if self.ends.is_some_and(|e| due > e) {
            return Err(Deaf::Unplugged);
        }
        to.extend((self.at..due).map(|i| self.sound.get(i).copied().unwrap_or(0.0)));
        self.at = due;
        Ok(())
    }
}
pub fn wav(b: &[u8]) -> Option<Vec<f32>> {
    let (mut at, mut form) = (12, None);
    loop {
        let head = b.get(at..at + 8)?;
        let n = u32::from_le_bytes(head[4..].try_into().ok()?) as usize;
        let part = &b[at + 8..(at + 8 + n).min(b.len())];
        match &head[..4] {
            b"fmt " => {
                let two = |i: usize| Some(u16::from_le_bytes([*part.get(i)?, *part.get(i + 1)?]));
                form = Some((two(2)?, two(4)?, two(14)?));
            }
            b"data" => {
                return match form? {
                    (1, 16_000, 16) => Some(part.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect()),
                    (1, 16_000, 32) => Some(part.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()),
                    _ => None,
                }
            }
            _ => {}
        }
        at += 8 + n + (n & 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_test_ever_opens_the_microphone() {
        assert_eq!(Mic::open().err(), Some(Deaf::None));
    }
    #[test]
    fn each_trouble_has_its_reason() {
        let of = |c: HRESULT, open| why(&Error::from_hresult(c), open);
        assert_eq!(of(ERROR_NOT_FOUND.to_hresult(), false), Deaf::None);
        assert_eq!((of(E_ACCESSDENIED, false), of(E_ACCESSDENIED, true)), (Deaf::Refused, Deaf::Refused));
        assert_eq!(of(AUDCLNT_E_DEVICE_INVALIDATED, true), Deaf::Unplugged);
        assert_eq!(of(AUDCLNT_E_DEVICE_IN_USE, false), Deaf::Busy);
    }
}
