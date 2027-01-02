// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Dictation: from the microphone to words, on this computer and nowhere else.
//!
//! Two threads, and only while somebody dictates. One has the microphone and does nothing else, so the wave follows the voice and
//! nothing is lost while the other one thinks. That one has the engine; it keeps it for a minute after the last word, for whoever goes on,
//! and then lets go of it and ends. Neither the sound nor the words are written down or told to anybody but `tell`.
use crate::mic::{Mic, Recording, Source};
use crate::util::{sha256_of, thread};
use crate::Post;
use smooth_core::dictation::{self, Deaf, Heard, Limits, Talk, Word};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::SeqCst};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Tell {
    /// The microphone is open from now on.
    Listens,
    /// How loud it is, 0 to 1.
    Loud(f32),
    /// All that was said until now, and how many characters of it will hardly change.
    Text(String, usize),
    /// The microphone is closed. If nobody has asked for that, this is why; nothing of the text is lost.
    Closed(Option<Deaf>),
    /// The text as it stays. Nothing comes after it.
    Done(String),
}

/// The files of a language, as they lie on the disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub words: PathBuf,
    pub ear: PathBuf,
    /// What their SHA-256 has to be, in the same order.
    pub sums: [&'static str; 2],
}

const GOES: u8 = 0;
/// Close the microphone, and make the best of what was heard.
const ENDS: u8 = 1;
/// Close it and forget all of it.
const LEAVES: u8 = 2;

/// So many pieces of sound may wait for the engine: some thirty seconds. It takes a moment to come from the disk; a computer that is
/// further behind than this will not catch up.
const WAITING: usize = 30 * PIECES;
/// Thirty times a second is as often as the wave needs to hear of it.
const PIECES: usize = 30;

/// What the threads of a dictation have in common.
struct Common {
    state: AtomicU8,
    /// All its times are in milliseconds from here.
    since: Instant,
    /// When the text changed last. 0: there is none.
    said: AtomicU64,
}
impl Common {
    fn new() -> Common {
        Common { state: AtomicU8::new(GOES), since: Instant::now(), said: AtomicU64::new(0) }
    }
    fn goes(&self) -> bool {
        self.state.load(SeqCst) == GOES
    }
    fn is_left(&self) -> bool {
        self.state.load(SeqCst) == LEAVES
    }
    fn now(&self) -> f64 {
        self.since.elapsed().as_secs_f64()
    }
    fn said(&self) -> Option<f64> {
        Some(self.said.load(SeqCst)).filter(|t| *t > 0).map(|t| t as f64 / 1000.0)
    }
}

/// One dictation. Whoever drops it wants to hear no more of it.
pub struct Dictation(Arc<Common>);
impl Dictation {
    pub fn begin(model: Model, lang: &'static str, tell: Post<Tell>) -> Dictation {
        Self::with(model, lang, tell, || match rehearsal() {
            Some(r) => Ok(Box::new(r)),
            None => Ok(Box::new(Mic::open()?)),
        })
    }
    /// The same out of a file, for tests.
    pub fn read_out(model: Model, lang: &'static str, tell: Post<Tell>, r: Recording) -> Dictation {
        Self::with(model, lang, tell, move || Ok(Box::new(r)))
    }
    fn with(model: Model, lang: &'static str, tell: Post<Tell>, open: impl FnOnce() -> Result<Box<dyn Source>, Deaf> + Send + 'static) -> Dictation {
        let common = Arc::new(Common::new());
        let (tx, rx) = sync_channel(WAITING);
        let (c, t) = (common.clone(), tell.clone());
        thread("microphone", move || listen(open, &c, &t, tx, dictation::LIMITS));
        hand(Job { model, lang, sound: rx, common: common.clone(), tell });
        Dictation(common)
    }
    /// The microphone closes now. The last words are thought over, and then there is `Done`.
    pub fn finish(&self) {
        let _ = self.0.state.compare_exchange(GOES, ENDS, SeqCst, SeqCst);
    }
}
impl Drop for Dictation {
    fn drop(&mut self) {
        self.0.state.store(LEAVES, SeqCst);
    }
}

/// Tests, and programs that are built to be looked into, can be told to listen to a file instead.
fn rehearsal() -> Option<Recording> {
    (cfg!(debug_assertions) || crate::util::testing()).then(|| std::env::var_os("SMOOTH_VOICE")).flatten().and_then(|p| Recording::open(Path::new(&p)))
}

/// The microphone closes with this thread, and only this thread has to be well for that: whether the engine is stuck or nobody answers
/// at the bar, the limits hold.
fn listen(open: impl FnOnce() -> Result<Box<dyn Source>, Deaf>, c: &Common, tell: &Post<Tell>, to: SyncSender<Vec<f32>>, limits: Limits) {
    let com = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    let told = || !c.is_left();
    let mut part = vec![];
    let why = (|| {
        // Whoever clicked twice has said "no" by now. And it can take a while until it is open.
        if !c.goes() {
            return Ok(());
        }
        let mut from = open()?;
        if !c.goes() {
            return Ok(());
        }
        from.start()?;
        if told() {
            tell(Tell::Listens);
        }
        let began = c.now();
        let mut waits = 0;
        while c.goes() && !limits.is_over(c.now(), began, c.said()) {
            let was = part.len();
            from.read(&mut part)?;
            waits += part.len() - was;
            if waits >= crate::mic::RATE as usize / PIECES {
                tell(Tell::Loud(dictation::loudness(&part)));
                waits = 0;
                match to.try_send(std::mem::take(&mut part)) {
                    Ok(()) => {}
                    Err(TrySendError::Full(p)) => {
                        part = p;
                        return Err(Deaf::Slow);
                    }
                    // The engine is gone, and says so itself.
                    Err(TrySendError::Disconnected(_)) => break,
                }
            }
        }
        Ok(())
    })();
    // By now it is closed: what had it open is gone.
    if told() {
        tell(Tell::Closed(why.err()));
    }
    // What was heard before the click belongs to it. The engine may have to make room for it first; nobody is listened to meanwhile.
    if told() {
        let _ = to.send(part);
    }
    drop(to);
    if com.is_ok() {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

struct Job {
    model: Model,
    lang: &'static str,
    sound: Receiver<Vec<f32>>,
    common: Arc<Common>,
    tell: Post<Tell>,
}
/// The thread that has the engine, if there is one.
static ENGINE: Mutex<Option<Sender<Job>>> = Mutex::new(None);
fn hand(job: Job) {
    let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    let job = match e.as_ref() {
        Some(at) => match at.send(job) {
            Ok(()) => return,
            Err(back) => back.0,
        },
        None => job,
    };
    let (tx, rx) = channel();
    let _ = tx.send(job);
    *e = Some(tx);
    thread("dictation", move || work(rx, dictation::RESTS));
}
/// Let go of the engine now, if nobody dictates: its files are about to go.
pub fn let_go() {
    *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// Whether it is held at the moment.
pub fn is_held() -> bool {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

fn work(jobs: Receiver<Job>, rests: Duration) {
    let mut held: Option<(Model, tinyasr::Models)> = None;
    loop {
        let job = match jobs.recv_timeout(rests) {
            Ok(j) => j,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let mut e = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
                // One may have come just now.
                match jobs.try_recv() {
                    Ok(j) => j,
                    Err(_) => {
                        *e = None;
                        return;
                    }
                }
            }
        };
        if held.as_ref().is_none_or(|h| h.0 != job.model) {
            // The old one goes first: two of them at once are twice as large.
            drop(held.take());
        }
        let done = match held.take() {
            Some((_, m)) => Ok(m),
            None => load(&job.model),
        };
        // Whatever goes wrong in there, the words that were said until then are known already.
        let done = done.and_then(|m| match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hear(&m, &job))) {
            Ok(true) => Ok(m),
            _ => Err(Deaf::Engine),
        });
        match done {
            Ok(m) => held = Some((job.model, m)),
            Err(why) => {
                if job.common.state.swap(LEAVES, SeqCst) != LEAVES {
                    (job.tell)(Tell::Closed(Some(why)));
                }
            }
        }
    }
}
/// The files were right when they came. A disk can forget, and somebody can put something else there, and the engine reads what it is given.
fn load(model: &Model) -> Result<tinyasr::Models, Deaf> {
    let right = [&model.words, &model.ear].into_iter().zip(model.sums).all(|(f, sum)| sha256_of(f).is_some_and(|s| s == sum));
    if !right {
        return Err(Deaf::Files);
    }
    let made = std::panic::catch_unwind(|| tinyasr::Models::load_file(&model.words, &model.ear));
    let mut m = made.ok().and_then(Result::ok).ok_or(Deaf::Engine)?;
    m.set_threads(2);
    Ok(m)
}
/// Returns whether the engine could do it.
fn hear(m: &tinyasr::Models, job: &Job) -> bool {
    let since = Instant::now();
    let how = tinyasr::Options { clock: Some(Box::new(move || since.elapsed().as_secs_f64())), ..Default::default() };
    let Ok(mut s) = tinyasr::Session::new(m, job.lang, how) else { return false };
    let help = dictation::help(job.lang);
    if !help.is_empty() {
        s.set_context_phrases(help, dictation::HELP);
    }
    let (mut talk, mut told) = (Talk::default(), Talk::default());
    let left = || job.common.is_left();
    while let Ok(mut part) = job.sound.recv() {
        // What has come while it was thinking, but no more than a second at once: whoever leaves does not wait for the rest.
        while part.len() < crate::mic::RATE as usize {
            let Ok(p) = job.sound.try_recv() else { break };
            part.extend(p);
        }
        if left() {
            return true;
        }
        take(&mut talk, s.push(&part));
        if talk != told {
            told = talk.clone();
            job.common.said.store(job.common.since.elapsed().as_millis().max(1) as u64, SeqCst);
            (job.tell)(Tell::Text(talk.text(), talk.sure()));
        }
    }
    if left() {
        return true;
    }
    take(&mut talk, s.finish());
    if !left() {
        (job.tell)(Tell::Done(talk.text()));
    }
    true
}
fn take(talk: &mut Talk, all: Vec<tinyasr::Event>) {
    let of = |w: Vec<tinyasr::Word>| w.into_iter().map(|w| Word { text: w.text, join: w.join }).collect();
    for e in all {
        talk.hear(match e {
            tinyasr::Event::Commit(w) => Heard::Sure(of(w)),
            tinyasr::Event::Replace(w) => Heard::Instead(of(w)),
            tinyasr::Event::Partial { open, tail } => Heard::Maybe(of(open), of(tail)),
            tinyasr::Event::Eou { .. } => continue,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the files of the engine lie on the computer of whoever works on this: `SMOOTH_MODELS`, unpacked.
    fn model(words: &str) -> Model {
        let at = PathBuf::from(std::env::var_os("SMOOTH_MODELS").expect("SMOOTH_MODELS: a folder with the unpacked files"));
        let sum = dictation::PACKS.iter().find(|p| p.file.name == words).unwrap().file.whole_sum;
        Model { words: at.join(words), ear: at.join(dictation::EAR.name), sums: [sum, dictation::EAR.whole_sum] }
    }
    fn sound() -> Recording {
        Recording::open(Path::new(&std::env::var_os("SMOOTH_VOICE").expect("SMOOTH_VOICE: a recording"))).expect("not one at 16 kHz")
    }
    fn heard(rx: &Receiver<(Instant, Tell)>) -> Vec<(Instant, Tell)> {
        let mut all = vec![];
        while let Ok(t) = rx.recv_timeout(Duration::from_secs(4)) {
            let last = matches!(t.1, Tell::Done(_) | Tell::Closed(Some(Deaf::Engine | Deaf::Files)));
            all.push(t);
            if last {
                break;
            }
        }
        all
    }
    fn post() -> (Post<Tell>, Receiver<(Instant, Tell)>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        (Arc::new(move |t| drop(tx.lock().unwrap().send((Instant::now(), t)))), rx)
    }
    fn cpu() -> f64 {
        use windows::Win32::System::Threading::*;
        let mut t = [windows::Win32::Foundation::FILETIME::default(); 4];
        let [a, b, k, u] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u).unwrap() };
        [k, u].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
    }

    /// What only this process has, in MB.
    fn holds() -> usize {
        use windows::Win32::System::ProcessStatus::*;
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = std::mem::size_of_val(&m) as u32;
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut _, size).unwrap() };
        m.PrivateUsage >> 20
    }

    #[test]
    fn files_that_are_not_there_are_said_to_be_so() {
        let (tell, rx) = post();
        let d = Dictation::read_out(Model { words: "nowhere".into(), ear: "nowhere".into(), sums: ["", ""] }, "fr", tell, Recording::new(vec![]));
        let all = heard(&rx);
        assert_eq!(all.last().map(|t| &t.1), Some(&Tell::Closed(Some(Deaf::Files))));
        drop(d);
    }
    #[test]
    fn a_file_that_is_no_longer_what_it_was_is_not_read() {
        let at = std::env::temp_dir().join(format!("smooth-dictate-{}", std::process::id()));
        std::fs::write(&at, b"not an engine").unwrap();
        let of = |sum| load(&Model { words: at.clone(), ear: at.clone(), sums: [sum, sum] }).err();
        assert_eq!(of("0000"), Some(Deaf::Files));
        // With the right sum it is read, and what cannot be read says so instead of taking the thread along.
        let right: &str = crate::util::sha256(b"not an engine").leak();
        assert_eq!(of(right), Some(Deaf::Engine));
        let _ = std::fs::remove_file(&at);
    }

    /// Notes what is done to it, and gives as many pieces as somebody asks for.
    struct Fake {
        notes: Arc<Mutex<Vec<&'static str>>>,
        gives: bool,
        /// How somebody says "no" while it opens.
        no: Option<Arc<Common>>,
    }
    impl Source for Fake {
        fn start(&mut self) -> Result<(), Deaf> {
            self.notes.lock().unwrap().push("start");
            Ok(())
        }
        fn read(&mut self, to: &mut Vec<f32>) -> Result<(), Deaf> {
            if self.gives {
                to.resize(to.len() + 600, 0.0);
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            self.notes.lock().unwrap().push("closed");
        }
    }
    const SHORT: Limits = Limits { nothing: 0.15, silence: 0.3, longest: 0.6 };
    /// Listens until it ends by itself: what was done to the microphone, what was told, how long it took and what still waits.
    fn try_it(c: Arc<Common>, gives: bool, says_no: bool, limits: Limits) -> (Vec<&'static str>, Vec<Tell>, Duration, usize) {
        let notes = Arc::new(Mutex::new(vec![]));
        let (n, no) = (notes.clone(), says_no.then(|| c.clone()));
        let (tell, told) = post();
        let (tx, rx) = sync_channel(WAITING);
        let since = Instant::now();
        let open = move || {
            n.lock().unwrap().push("open");
            let f = Fake { notes: n.clone(), gives, no };
            if let Some(c) = &f.no {
                c.state.store(LEAVES, SeqCst);
            }
            Ok(Box::new(f) as Box<dyn Source>)
        };
        // The engine takes nothing until the microphone is closed.
        let closed = notes.clone();
        let takes = std::thread::spawn(move || {
            while Arc::strong_count(&closed) > 2 && !closed.lock().unwrap().contains(&"closed") {
                std::thread::sleep(Duration::from_millis(2));
            }
            rx.iter().map(|p: Vec<f32>| p.len()).sum::<usize>()
        });
        listen(open, &c, &tell, tx, limits);
        let took = since.elapsed();
        let waits = takes.join().unwrap();
        let notes = std::mem::take(&mut *notes.lock().unwrap());
        (notes, told.try_iter().map(|t| t.1).filter(|t| !matches!(t, Tell::Loud(_))).collect(), took, waits)
    }
    #[test]
    fn who_has_said_no_before_it_opened_is_not_heard() {
        // Before anybody asks Windows for it.
        for state in [ENDS, LEAVES] {
            let c = Arc::new(Common::new());
            c.state.store(state, SeqCst);
            assert_eq!(try_it(c, true, false, SHORT).0, [""; 0]);
        }
        // While Windows was still at it.
        let (notes, told, ..) = try_it(Arc::new(Common::new()), true, true, SHORT);
        assert_eq!(notes, ["open", "closed"]);
        assert_eq!(told, []);
    }
    #[test]
    fn it_closes_by_the_clock_even_if_nothing_comes_and_nobody_answers() {
        let all = [Tell::Listens, Tell::Closed(None)];
        // Not one piece of sound, and nobody who looks at what it tells.
        let (notes, told, took, _) = try_it(Arc::new(Common::new()), false, false, SHORT);
        assert!(took >= Duration::from_millis(140) && took < Duration::from_millis(290), "{took:?}");
        assert_eq!((notes, told), (vec!["open", "start", "closed"], all.to_vec()));
        // Something was said, and then the engine is stuck.
        let c = Arc::new(Common::new());
        c.said.store(100, SeqCst);
        let (_, told, took, _) = try_it(c, false, false, SHORT);
        assert!(took >= Duration::from_millis(280) && took < Duration::from_millis(560), "{took:?}");
        assert_eq!(told, all);
        // A radio.
        let c = Arc::new(Common::new());
        c.said.store(60_000, SeqCst);
        assert!(try_it(c, false, false, SHORT).2 >= Duration::from_millis(590));
    }
    #[test]
    fn a_computer_that_is_too_slow_says_so_and_keeps_what_was_heard() {
        let (notes, told, _, waits) = try_it(Arc::new(Common::new()), true, false, dictation::LIMITS);
        assert_eq!(notes, ["open", "start", "closed"]);
        assert_eq!(told, [Tell::Listens, Tell::Closed(Some(Deaf::Slow))]);
        // Also the piece there was no room for.
        assert_eq!(waits, (WAITING + 1) * 600);
    }
    /// With the real engine and a real recording: how often the text changes, what it costs, and how long the end takes.
    #[test]
    #[ignore = "needs the files of the engine"]
    fn a_recording_becomes_text() {
        let lang = std::env::var("SMOOTH_LANG").unwrap_or("fr".into());
        let lang = dictation::lang(&lang, "");
        let r = sound();
        let long = r.seconds();
        let (tell, rx) = post();
        let (began, used) = (Instant::now(), cpu());
        let d = Dictation::read_out(model(dictation::pack(lang, |_| false).file.name), lang, tell, r);
        std::thread::sleep(Duration::from_secs_f64(long + 0.3));
        let share = (cpu() - used) / (long + 0.3) * 100.0;
        let end = Instant::now();
        d.finish();
        let all = heard(&rx);
        let texts: Vec<_> = all.iter().filter_map(|(t, x)| if let Tell::Text(s, n) = x { Some((t.duration_since(began).as_millis(), s.clone(), *n)) } else { None }).collect();
        texts.iter().for_each(|(t, s, n)| println!("[{t},{s:?},{n}],"));
        let gaps: Vec<_> = texts.windows(2).map(|w| w[1].0 - w[0].0).collect();
        println!("{long:.1} s, {} changes, {} ms apart on average, {share:.0}% of one processor", texts.len(), gaps.iter().sum::<u128>() / gaps.len().max(1) as u128);
        let Some((t, Tell::Done(s))) = all.last() else { panic!("no end") };
        println!("the end took {} ms: {s}", t.duration_since(end).as_millis());
        assert!(!s.is_empty() && texts.len() > 3);
        assert!(all.iter().any(|t| t.1 == Tell::Closed(None)));
    }
    #[test]
    #[ignore = "needs the files of the engine"]
    fn who_pulls_the_plug_loses_nothing() {
        let mut r = sound();
        r.ends = Some(16_000 * 3);
        let (tell, rx) = post();
        let _d = Dictation::read_out(model(dictation::pack("fr", |_| false).file.name), "fr", tell, r);
        let all: Vec<_> = heard(&rx).into_iter().map(|t| t.1).collect();
        assert!(all.contains(&Tell::Closed(Some(Deaf::Unplugged))));
        assert!(matches!(all.last(), Some(Tell::Done(s)) if !s.is_empty()), "{:?}", all.last());
    }
    #[test]
    #[ignore = "needs the files of the engine"]
    fn nothing_is_heard_after_the_cross_and_the_engine_goes_after_a_while() {
        let (tell, rx) = post();
        let before = holds();
        let d = Dictation::read_out(model(dictation::pack("fr", |_| false).file.name), "fr", tell, sound());
        std::thread::sleep(Duration::from_secs(2));
        let listening = holds();
        drop(d);
        std::thread::sleep(Duration::from_millis(300));
        rx.try_iter().for_each(drop);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(rx.try_iter().count(), 0);
        assert!(is_held());
        let rests = holds();
        let_go();
        assert!(!is_held());
        std::thread::sleep(Duration::from_millis(300));
        let after = holds();
        println!("{before} MB before, {listening} while it listens, {rests} while the engine is kept, {after} after");
        assert!(after <= before + 8, "its memory is not given back");
    }
}
