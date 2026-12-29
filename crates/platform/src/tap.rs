// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How loud one program is, with all processes it has started, where the meters of Windows do not know it.
//!
//! Windows lets a program hear another one alone. All that is kept of it is one number, the highest it reached; the sound itself is
//! thrown away in the same loop that reads it, and it is asked for in one channel and coarse, which is all a peak needs. It is no
//! microphone, and Windows does not show it as one.
//!
//! It hears a process with all it has started. The one that has the sound open is the right one: with a browser that is a process of
//! its own, which only does that.
use std::mem::ManuallyDrop;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VT_BLOB;

const RATE: u32 = 16_000;
/// It keeps so much for us, in hundreds of nanoseconds. Whoever asks less often misses nothing that matters.
const KEEPS: i64 = 5_000_000;
/// Windows takes one to three milliseconds to open one.
const PATIENCE: Duration = Duration::from_millis(200);

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

pub struct Tap {
    client: IAudioClient,
    channels: usize,
    out: IAudioCaptureClient,
}
impl Tap {
    pub fn on(process: u32) -> Result<Tap> {
        // One channel would be the middle of both, and a voice on one side half as loud.
        Self::with(process, RATE, 2)
    }
    pub fn with(process: u32, rate: u32, channels: u16) -> Result<Tap> {
        let what = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: process, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
            },
        };
        let mut what = Box::new(what);
        let blob = BLOB { cbSize: size_of_val(&*what) as u32, pBlobData: &mut *what as *mut _ as *mut u8 };
        // It points to what lies here, so nobody may free it.
        let ask = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob } }) },
        });
        let (tx, rx) = channel();
        unsafe {
            let done: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
            let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*ask), &done)?;
            if rx.recv_timeout(PATIENCE).is_err() {
                // Windows may still read what it was asked.
                std::mem::forget(what);
                return Err(E_FAIL.into());
            }
            let (mut how, mut client) = (E_FAIL, None);
            op.GetActivateResult(&mut how, &mut client)?;
            how.ok()?;
            let client: IAudioClient = client.ok_or(E_FAIL)?.cast()?;
            const FLOAT: u16 = 3;
            let f =
                WAVEFORMATEX { wFormatTag: FLOAT, nChannels: channels, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 4 * channels as u32, nBlockAlign: 4 * channels, wBitsPerSample: 32, cbSize: 0 };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, KEEPS, 0, &f, None)?;
            let out = client.GetService()?;
            client.Start()?;
            Ok(Tap { client, out, channels: channels as usize })
        }
    }
    /// The highest since it was asked last, 0 to 1.
    pub fn peak(&mut self) -> Result<f32> {
        let mut top = 0.0f32;
        self.read(|s| top = s.iter().fold(top, |t, v| t.max(v.abs())))?;
        Ok(if top.is_finite() { top.min(1.0) } else { 0.0 })
    }
    /// All there is since it was asked last, with the channels side by side. Silence is left out.
    pub fn read(&mut self, mut each: impl FnMut(&[f32])) -> Result<()> {
        unsafe {
            while self.out.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                self.out.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !p.is_null() {
                    each(std::slice::from_raw_parts(p as *const f32, n as usize * self.channels));
                }
                self.out.ReleaseBuffer(n)?;
            }
        }
        Ok(())
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
