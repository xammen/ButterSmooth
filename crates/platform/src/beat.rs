// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! When Windows begins the next picture. A mouse reports up to eight thousand times a second and a screen shows 60 to 240
//! pictures, so whatever follows the pointer takes one step in each of them, and not one for every message.
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// The slowest screen there is waits no longer than this. With all of them off there are no pictures at all.
const SLOWEST: u32 = 34;
type Wait = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;

/// Says when the next picture begins, but only when asked. Its thread sleeps the rest of the time.
pub struct Beat(Sender<()>);
impl Beat {
    pub fn new(post: Post<()>) -> Beat {
        let (tx, rx) = channel();
        crate::util::thread("beat", move || {
            // Keeps the pace of the fastest screen. It came with Windows 11.
            let clock = unsafe {
                let dll = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok();
                dll.and_then(|d| GetProcAddress(d, s!("DCompositionWaitForCompositorClock"))).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Wait>(f))
            };
            while rx.recv().is_ok() {
                let kept = unsafe {
                    match clock {
                        Some(f) => f(0, std::ptr::null(), SLOWEST) != u32::MAX,
                        None => DwmFlush().is_ok(),
                    }
                };
                if !kept {
                    std::thread::sleep(Duration::from_millis(8));
                }
                post(());
            }
        });
        Beat(tx)
    }
    pub fn ask(&self) {
        let _ = self.0.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    #[test]
    fn it_answers_each_question_once_and_in_good_time() {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let beat = Beat::new(Arc::new(move |()| tx.lock().unwrap().send(Instant::now()).unwrap()));
        assert!(rx.recv_timeout(Duration::from_millis(60)).is_err(), "nobody has asked");
        for _ in 0..5 {
            beat.ask();
            rx.recv_timeout(Duration::from_secs(2)).expect("no answer");
        }
        assert!(rx.recv_timeout(Duration::from_millis(60)).is_err(), "one answer each");
    }
}
