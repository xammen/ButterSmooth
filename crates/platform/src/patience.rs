// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Asking Windows for something that another process answers, with an end to the waiting. If that process hangs, only the thread
//! that asks for us does so too, and whoever draws goes on after a moment.
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::*;

type Job = Box<dyn FnOnce() + Send>;
/// One thread for one kind of question. It begins with the first of them, and stays.
pub struct Asker {
    name: &'static str,
    to: Mutex<Option<Sender<Job>>>,
    /// The last question has no answer yet.
    busy: AtomicBool,
}
impl Asker {
    pub const fn new(name: &'static str) -> Asker {
        Asker { name, to: Mutex::new(None), busy: AtomicBool::new(false) }
    }
    /// `None`: not within that time, or the question before this one still has no answer. What it does it does anyway, a little
    /// later, so whatever is to be known then has to be kept by the question itself.
    pub fn ask<T: Send + 'static>(&'static self, time: Duration, question: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        if self.busy.swap(true, SeqCst) {
            return None;
        }
        let (tx, rx) = sync_channel(1);
        self.hand_over(Box::new(move || {
            let answer = question();
            self.busy.store(false, SeqCst);
            let _ = tx.send(answer);
        }));
        rx.recv_timeout(time).ok()
    }
    /// For a thread with windows, and what comes too late is not lost: then `late` gets it, on the thread that asked, together with
    /// `more`. In time it is handed back here, and so is `more`. While the question before this one has no answer nobody waits.
    pub fn ask_or<T: Send + 'static, M: Send + 'static>(
        &'static self,
        time: Duration,
        question: impl FnOnce() -> T + Send + 'static,
        more: M,
        late: impl FnOnce(T, M) + Send + 'static,
    ) -> Option<(T, M)> {
        let free = !self.busy.swap(true, SeqCst);
        let (job, answer) = question_or(question, more, late);
        self.hand_over(Box::new(move || {
            job();
            if free {
                self.busy.store(false, SeqCst);
            }
        }));
        answer.within(if free { time } else { Duration::ZERO })
    }
    /// Nobody waits for this one. It has its turn after those before it.
    pub fn tell(&'static self, what: impl FnOnce() + Send + 'static) {
        self.hand_over(Box::new(what));
    }
    fn hand_over(&self, job: Job) {
        let mut to = self.to.lock().unwrap_or_else(|e| e.into_inner());
        let to = to.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            crate::util::urgent_thread(self.name, move || rx.into_iter().for_each(|job| job()));
            tx
        });
        let _ = to.send(job);
    }
}

/// The same with a thread for this one question, for what may hang without anything after it having to wait.
pub fn ask_or<T: Send + 'static, M: Send + 'static>(name: &str, time: Duration, question: impl FnOnce() -> T + Send + 'static, more: M, late: impl FnOnce(T, M) + Send + 'static) -> Option<(T, M)> {
    let (job, answer) = question_or(question, more, late);
    crate::util::urgent_thread(name, job);
    answer.within(time)
}
struct Answer<A> {
    rx: Receiver<A>,
    /// Nobody waits any more.
    over: Arc<Mutex<bool>>,
}
fn question_or<T: Send + 'static, M: Send + 'static>(
    question: impl FnOnce() -> T + Send + 'static,
    more: M,
    late: impl FnOnce(T, M) + Send + 'static,
) -> (impl FnOnce() + Send + 'static, Answer<(T, M)>) {
    let ((tx, rx), over) = (sync_channel(1), Arc::new(Mutex::new(false)));
    let too_late = over.clone();
    let job = move || {
        let answer = question();
        // Either whoever waits still gets it, or has said that it is too late: nothing in between.
        let over = too_late.lock().unwrap_or_else(|e| e.into_inner());
        if *over {
            drop(over);
            late(answer, more);
        } else {
            let _ = tx.send((answer, more));
        }
    };
    (job, Answer { rx, over })
}
impl<A> Answer<A> {
    fn within(self, time: Duration) -> Option<A> {
        let since = Instant::now();
        loop {
            let left = time.saturating_sub(since.elapsed());
            match self.rx.recv_timeout(left.min(Duration::from_millis(1))) {
                Ok(a) => return Some(a),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if left.is_zero() => {
                    let mut over = self.over.lock().unwrap_or_else(|e| e.into_inner());
                    *over = true;
                    return self.rx.try_recv().ok();
                }
                // Whoever is asked may be waiting for one of our windows itself. This lets it answer, and nothing else.
                Err(RecvTimeoutError::Timeout) => _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Every answer arrives exactly once, wherever the end of the waiting falls.
    #[test]
    fn what_comes_too_late_is_not_lost() {
        static A: Asker = Asker::new("late");
        let (tx, rx) = std::sync::mpsc::channel();
        let mut here = 0;
        for n in 0..400u64 {
            // Nobody waits for one that is asked before the last has its answer. On a busy computer that would be all of them.
            while n % 8 == 0 && A.busy.load(SeqCst) {
                std::thread::yield_now();
            }
            let tx = tx.clone();
            let question = move || {
                std::thread::sleep(Duration::from_micros(n % 40 * 100));
                n
            };
            // The first one is certainly in time, however busy the computer is.
            let time = if n == 0 { Duration::from_secs(10) } else { Duration::from_millis(2) };
            if let Some((a, m)) = A.ask_or(time, question, n * 2, move |a, m| tx.send((a, m)).unwrap()) {
                assert_eq!((a, m), (n, n * 2));
                here += 1;
            }
        }
        drop(tx);
        let late: Vec<(u64, u64)> = rx.iter().collect();
        assert!(late.is_sorted() && late.iter().all(|(a, m)| a * 2 == *m), "in the order they were asked");
        assert_eq!(here + late.len(), 400);
        assert!(here > 0 && !late.is_empty(), "{here} in time");
    }
    #[test]
    fn whoever_hangs_is_waited_for_once_and_not_for_long() {
        static A: Asker = Asker::new("hangs");
        const SHORT: Duration = Duration::from_millis(30);
        assert_eq!(A.ask(Duration::from_secs(10), || 1), Some(1));
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let since = Instant::now();
        assert_eq!(A.ask(SHORT, move || wait.recv().is_ok()), None);
        assert!(since.elapsed() >= SHORT);
        let since = Instant::now();
        (0..100).for_each(|_| assert_eq!(A.ask(Duration::from_secs(10), || 2), None));
        assert!(since.elapsed() < Duration::from_secs(5), "each of them has waited");
        go.send(()).unwrap();
        while A.busy.load(SeqCst) {
            std::thread::yield_now();
        }
        assert_eq!(A.ask(Duration::from_secs(10), || 3), Some(3));
    }
}
