// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A few seconds of sound of our own, worked out beforehand and played once.
//!
//! It is a stream like that of any other program. No volume is ever set, neither that of Windows nor our own, and if Windows is muted
//! nothing is played at all. If Windows itself lowers others during a call, this is one of the others, and stays so. `start.log` says that it plays, or why not. Whatever is handed over goes through `score::wall` as the last thing before Windows gets it.
use smooth_core::score::{fading, wall, RATE};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::Duration;
use windows::core::Result;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_core::{w, PCWSTR};

windows_core::link!("avrt.dll" "system" fn AvSetMmThreadCharacteristicsW(task: PCWSTR, index: *mut u32) -> isize);

/// How long it takes to fade away when it is cut short.
pub const FADES: Duration = Duration::from_millis(140);
/// So much is handed to Windows at a time, in 100 ns. What is there cannot be taken back, so a cut takes that much longer.
const AHEAD: i64 = 400_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Play,
    Cut,
}
/// It is played from `play` on, and fades away with `cut` or when this is dropped.
pub struct Chime {
    to: Sender<Do>,
}
impl Chime {
    /// `make` runs on a thread of its own, and nothing is heard before `play`.
    pub fn new(make: impl FnOnce() -> [Vec<f32>; 2] + Send + 'static) -> Chime {
        let (to, from) = channel();
        let _ = std::thread::Builder::new().name("chime".into()).spawn(move || match unsafe { play(Feed::new(make()), &from) } {
            Ok(None) => {}
            Ok(Some(why)) => crate::trace::late(&format!("without a sound: {why}")),
            Err(e) => crate::trace::late(&format!("without a sound: it cannot be played: {e}")),
        });
        Chime { to }
    }
    pub fn play(&self) {
        let _ = self.to.send(Do::Play);
    }
    pub fn cut(&self) {
        let _ = self.to.send(Do::Cut);
    }
}

/// What is still to be played.
struct Feed {
    sound: [Vec<f32>; 2],
    at: usize,
    /// Since which place it fades.
    cut: Option<usize>,
}
impl Feed {
    fn new(sound: [Vec<f32>; 2]) -> Feed {
        Feed { sound, at: 0, cut: None }
    }
    fn cut(&mut self) {
        self.cut.get_or_insert(self.at);
    }
    /// The next ones, left and right in turns. Says whether there is more after them.
    fn fill(&mut self, out: &mut [f32]) -> bool {
        let long = FADES.as_secs_f32() * RATE as f32;
        for two in out.as_chunks_mut::<2>().0 {
            let much = self.cut.map_or(1.0, |c| fading((self.at - c) as f32 / long));
            for (o, s) in two.iter_mut().zip(&self.sound) {
                *o = wall(s.get(self.at).copied().unwrap_or(0.0) * much);
            }
            self.at += 1;
        }
        self.at < self.sound[0].len() && self.cut.is_none_or(|c| ((self.at - c) as f32) < long)
    }
}

/// Why nobody would hear it, although nothing speaks against it.
fn unheard(muted: bool, level: f32) -> Option<&'static str> {
    match () {
        _ if muted => Some("the sound of Windows is muted"),
        _ if level <= 0.0 => Some("the volume of Windows is at 0"),
        _ => None,
    }
}
/// Returns why nothing was played, if nothing was.
unsafe fn play(mut feed: Feed, from: &Receiver<Do>) -> Result<Option<&'static str>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut index = 0;
        // Whatever else goes on in this program, this must not wait for it.
        AvSetMmThreadCharacteristicsW(w!("Audio"), &mut index);
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        // Only asked, never set.
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
        let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let rate = RATE as u32;
        // 3: numbers with a point.
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        let how = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_NOPERSIST;
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, how, AHEAD, 0, &f, None)?;
        // All that takes time is done: from here on it goes along with what is seen.
        if from.recv() != Ok(Do::Play) {
            return Ok(Some("it was over before it began"));
        }
        if let Some(why) = unheard(v.GetMute()?.as_bool(), v.GetMasterVolumeLevelScalar()?) {
            return Ok(Some(why));
        }
        let event = CreateEventW(None, false, false, None)?;
        let done = stream(&c, event, &mut feed, from);
        let _ = c.Stop();
        let _ = CloseHandle(event);
        done.map(|_| None)
    }
}
unsafe fn stream(c: &IAudioClient, event: windows::Win32::Foundation::HANDLE, feed: &mut Feed, from: &Receiver<Do>) -> Result<()> {
    unsafe {
        c.SetEventHandle(event)?;
        let (all, out): (u32, IAudioRenderClient) = (c.GetBufferSize()?, c.GetService()?);
        let mut more = true;
        let mut begun = false;
        while more {
            // Whoever holds the other end is gone, or wants it to end.
            if matches!(from.try_recv(), Ok(Do::Cut) | Err(TryRecvError::Disconnected)) {
                feed.cut();
            }
            let n = all - c.GetCurrentPadding()?;
            if n > 0 {
                let to = out.GetBuffer(n)?;
                more = feed.fill(std::slice::from_raw_parts_mut(to.cast::<f32>(), n as usize * 2));
                out.ReleaseBuffer(n, 0)?;
            }
            if !begun {
                c.Start()?;
                begun = true;
                crate::trace::late("with its music");
            }
            if WaitForSingleObject(event, 500) != WAIT_OBJECT_0 {
                // The output is gone. Nobody misses a sound that belongs to a moment that is over.
                return Ok(());
            }
        }
        // What is still on its way there.
        let _: std::result::Result<Do, RecvTimeoutError> = from.recv_timeout(Duration::from_nanos(AHEAD as u64 * 100));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::score::{PEAK, WALL};
    fn all(mut f: Feed, cut: Option<usize>) -> Vec<f32> {
        let mut v = vec![];
        for i in 0.. {
            if Some(i) == cut {
                f.cut();
                f.cut();
            }
            let mut some = [0.0; 960];
            let more = f.fill(&mut some);
            v.extend(some);
            if !more {
                break;
            }
        }
        v
    }
    #[test]
    fn muted_is_a_reason_and_quiet_is_none() {
        assert_eq!((unheard(true, 0.5), unheard(false, 0.0)), (Some("the sound of Windows is muted"), Some("the volume of Windows is at 0")));
        assert_eq!(unheard(false, 0.01), None);
    }
    /// All the way through the device that is there, with nothing but zeros: nothing is heard.
    #[test]
    #[ignore = "needs an output for sound"]
    fn the_output_takes_it() {
        let (to, from) = channel();
        to.send(Do::Play).unwrap();
        let since = std::time::Instant::now();
        let why = unsafe { play(Feed::new([vec![0.0; RATE / 2], vec![0.0; RATE / 2]]), &from) }.unwrap();
        println!("{why:?} after {:?}", since.elapsed());
        assert!(why.is_some() || since.elapsed() >= Duration::from_millis(450));
    }
    #[test]
    fn it_ends_by_itself_and_when_it_is_cut() {
        let tone = || [vec![PEAK; RATE], vec![-PEAK; RATE]];
        let v = all(Feed::new(tone()), None);
        assert!(v.len() == RATE * 2 && v.iter().all(|x| x.abs() == PEAK));
        // Cut after 200 ms: without a jump, and silent in time.
        let v = all(Feed::new(tone()), Some(20));
        let left: Vec<f32> = v.iter().step_by(2).copied().collect();
        assert!(left.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < PEAK * 0.001));
        assert!(*left.last().unwrap() < 1e-5 && left.len() <= 20 * 480 + RATE * 15 / 100, "{}", left.len());
        // With what Windows already has it is over within the 200 ms there are for skipping.
        assert!(FADES + Duration::from_nanos(AHEAD as u64 * 100) < Duration::from_millis(200));
    }
    /// Whatever it is given, and also while it fades.
    #[test]
    fn nothing_gets_over_the_wall() {
        for cut in [None, Some(3)] {
            let v = all(Feed::new([vec![9.0; 48_000], vec![f32::NAN; 48_000]]), cut);
            assert!(v.iter().all(|x| x.abs() <= WALL));
        }
    }
}
