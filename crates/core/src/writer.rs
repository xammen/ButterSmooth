// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! One thread that writes our files, one after the other. Whoever draws hands over what is to be there and goes on: a disk that
//! sleeps, is full or belongs to a slow computer takes seconds. Of one file only the last state is written. What fails is tried
//! again until it works or something newer takes its place, and before the program ends it waits for all of it.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

type Write = Box<dyn FnMut() -> io::Result<()> + Send>;
struct Job {
    path: PathBuf,
    write: Write,
    /// After a failure: when to try again, and how long after that.
    again: Option<Instant>,
    pause: Duration,
    /// The last call to hurry it has followed.
    hurried: u64,
}
struct State {
    waiting: Vec<Job>,
    /// What is being written now.
    now: Option<PathBuf>,
    /// How many times somebody could not wait.
    hurry: u64,
    runs: bool,
}
pub struct Writer {
    state: Mutex<State>,
    changed: Condvar,
}
/// How long after a failure it is tried again, at first and at most.
const PAUSE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });
const LONGEST: Duration = Duration::from_secs(600);

/// The one for all files of the program.
pub static DISK: Writer = Writer::new();

impl Writer {
    pub const fn new() -> Writer {
        Writer { state: Mutex::new(State { waiting: vec![], now: None, hurry: 0, runs: false }), changed: Condvar::new() }
    }
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// This is what the file is to be from now on. Whatever was still waiting to be written there is out of date.
    pub fn put(&'static self, path: PathBuf, write: impl FnMut() -> io::Result<()> + Send + 'static) {
        let mut s = self.lock();
        let hurried = s.hurry;
        let job = Job { path, write: Box::new(write), again: None, pause: PAUSE, hurried };
        match s.waiting.iter_mut().find(|j| j.path == job.path) {
            Some(j) => *j = job,
            None => s.waiting.push(job),
        }
        if !s.runs {
            s.runs = std::thread::Builder::new().name("disk".into()).spawn(|| self.run()).is_ok();
            if !s.runs {
                // Without a thread it takes as long as it takes.
                let mut job = s.waiting.pop();
                drop(s);
                if let Some(j) = &mut job {
                    let _ = (j.write)();
                }
                return;
            }
        }
        drop(s);
        self.changed.notify_all();
    }
    /// This is what the file is to say from now on.
    pub fn keep<T: serde::Serialize + Send + 'static>(&'static self, path: PathBuf, value: T) {
        self.put(path.clone(), move || crate::store::save(&path, &value));
    }
    fn run(&self) {
        let mut s = self.lock();
        loop {
            let (now, hurry) = (Instant::now(), s.hurry);
            let Some(i) = s.waiting.iter().position(|j| j.hurried < hurry || j.again.is_none_or(|t| t <= now)) else {
                // At rest nothing runs here.
                s = match s.waiting.iter().filter_map(|j| j.again).min() {
                    Some(t) => self.changed.wait_timeout(s, t.saturating_duration_since(now)).unwrap_or_else(|e| e.into_inner()).0,
                    None => self.changed.wait(s).unwrap_or_else(|e| e.into_inner()),
                };
                continue;
            };
            let mut job = s.waiting.remove(i);
            s.now = Some(job.path.clone());
            drop(s);
            // One that panics must not take the others with it.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (job.write)()));
            s = self.lock();
            s.now = None;
            if matches!(done, Ok(Err(_))) && !s.waiting.iter().any(|j| j.path == job.path) {
                (job.again, job.hurried) = (Some(Instant::now() + job.pause), hurry);
                job.pause = (job.pause * 2).min(LONGEST);
                s.waiting.push(job);
            }
            self.changed.notify_all();
        }
    }
    /// Waits until this file is as it was wanted last. `false`: not within that time, or it cannot be written now.
    pub fn settle(&self, path: &Path, time: Duration) -> bool {
        self.wait(time, |p| p == path)
    }
    /// The same for all files, before the program ends or another copy reads them.
    pub fn finish(&self, time: Duration) -> bool {
        self.wait(time, |_| true)
    }
    fn wait(&self, time: Duration, which: impl Fn(&Path) -> bool) -> bool {
        let end = Instant::now() + time;
        let mut s = self.lock();
        if s.now.is_none() && !s.waiting.iter().any(|j| which(&j.path)) {
            return true;
        }
        s.hurry += 1;
        let hurry = s.hurry;
        self.changed.notify_all();
        loop {
            let busy = s.now.as_deref().is_some_and(&which) || s.waiting.iter().any(|j| which(&j.path) && j.hurried < hurry);
            if !busy {
                return !s.waiting.iter().any(|j| which(&j.path));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            s = self.changed.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
    /// The files are another copy's from here on: what still waits would write over what that one has written.
    pub fn leave(&self) {
        self.lock().waiting.clear();
    }
}
impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
    use std::sync::{mpsc::channel, Arc};
    const LONG: Duration = Duration::from_secs(20);

    fn fresh() -> &'static Writer {
        Box::leak(Box::new(Writer::new()))
    }
    fn log() -> (Arc<Mutex<Vec<String>>>, impl Fn(&str) -> Write) {
        let all = Arc::new(Mutex::new(vec![]));
        let to = all.clone();
        (all, move |s: &str| {
            let (to, s) = (to.clone(), s.to_string());
            Box::new(move || {
                to.lock().unwrap().push(s.clone());
                Ok(())
            })
        })
    }
    #[test]
    fn whoever_draws_does_not_wait_and_only_the_last_state_is_written() {
        let w = fresh();
        let (all, says) = log();
        let (go, gate) = channel::<()>();
        // The disk sleeps.
        let (tell, begins) = channel::<()>();
        w.put("a".into(), move || {
            let _ = tell.send(());
            let _ = gate.recv();
            Ok(())
        });
        begins.recv().unwrap();
        let begun = Instant::now();
        for i in 0..1000 {
            w.put("b".into(), says(&format!("b{i}")));
            w.put("a".into(), says(&format!("a{i}")));
        }
        assert!(begun.elapsed() < Duration::from_secs(2));
        assert!(!w.finish(Duration::from_millis(20)), "it is not there yet, and that is said");
        go.send(()).unwrap();
        assert!(w.finish(LONG));
        let mut all = all.lock().unwrap().clone();
        all.sort();
        assert_eq!(all, ["a999", "b999"]);
    }
    #[test]
    fn what_fails_is_tried_again_unless_there_is_something_newer() {
        let w = fresh();
        let full = Arc::new(AtomicU32::new(0));
        let tries = full.clone();
        w.put("a".into(), move || if tries.fetch_add(1, SeqCst) < 2 { Err(io::ErrorKind::StorageFull.into()) } else { Ok(()) });
        assert!(!w.finish(LONG), "the disk is full");
        assert!(!w.settle(Path::new("a"), LONG), "it still is, and nobody waits for the pause to be over");
        assert!(w.settle(Path::new("b"), LONG), "that is no matter of this one");
        // By itself, after the pause.
        let begun = Instant::now();
        while w.lock().waiting.iter().len() > 0 {
            assert!(begun.elapsed() < LONG);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(w.finish(LONG) && full.load(SeqCst) == 3);
        let (all, says) = log();
        w.put("a".into(), || Err(io::ErrorKind::StorageFull.into()));
        assert!(!w.finish(LONG));
        w.put("a".into(), says("newer"));
        assert!(w.finish(LONG));
        assert_eq!(*all.lock().unwrap(), ["newer"]);
    }
    #[test]
    fn one_that_panics_costs_no_other() {
        let w = fresh();
        let (all, says) = log();
        w.put("a".into(), || panic!("on purpose"));
        w.put("b".into(), says("b"));
        assert!(w.finish(LONG));
        assert_eq!(*all.lock().unwrap(), ["b"]);
    }
    #[test]
    fn nothing_is_written_over_what_another_copy_has() {
        let w = fresh();
        w.put("a".into(), || Err(io::ErrorKind::StorageFull.into()));
        assert!(!w.finish(LONG));
        w.leave();
        assert!(w.finish(Duration::ZERO));
    }
}
