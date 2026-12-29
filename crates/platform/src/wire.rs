// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The part that devices with a protocol of their own have in common: the vendor's collection is opened shared, a
//! thread sleeps until something comes in on it, and another asks what there is to ask, when there is a reason to.
use crate::devices::Device;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;

/// How long what a sleeping or switched-off device said last stays in the list.
pub const REMEMBERED: Duration = Duration::from_secs(3600);

/// The way to one receiver, dongle or cable.
pub trait Wire {
    fn send(&mut self, report: &[u8]) -> bool;
    /// The next report that comes in, `None` when none does in time.
    fn next(&mut self, wait: Duration) -> Option<Vec<u8>>;
}

/// What one maker's protocol makes of it.
pub trait Talk: Send {
    /// Ask everything there is to ask.
    fn look(&mut self, wire: &mut dyn Wire);
    /// A report that nobody was waiting for.
    fn take(&mut self, wire: &mut dyn Wire, report: &[u8]);
    fn devices(&self, now: Instant) -> Vec<Device>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Logitech,
    Scape,
}

/// The vendor's own collections of one receiver, dongle or cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub family: Family,
    pub short: Option<HSTRING>,
    pub long: Option<HSTRING>,
}

/// With `SMOOTH_HID_LOG` set, what goes over the wire is written out: for the probe.
fn log(way: &str, report: &[u8]) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("SMOOTH_HID_LOG").is_some()) {
        eprintln!("{way} {}", report.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
    }
}

enum Msg {
    Report(Vec<u8>),
    Refresh,
    Quit,
}

struct File(HANDLE);
// A HID handle may be used from any thread.
unsafe impl Send for File {}
impl File {
    fn open(path: &HSTRING, access: GENERIC_ACCESS_RIGHTS) -> Option<File> {
        unsafe { CreateFileW(path, access.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok().map(File) }
    }
}
impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Line {
    out: Option<File>,
    rx: Receiver<Msg>,
    /// What was asked of the worker while it was waiting for an answer.
    refresh: bool,
    quit: bool,
}

impl Wire for Line {
    fn send(&mut self, report: &[u8]) -> bool {
        let Some(out) = &self.out else { return false };
        log("->", report);
        let mut n = 0;
        unsafe { WriteFile(out.0, Some(report), Some(&mut n), None).is_ok() }
    }
    fn next(&mut self, wait: Duration) -> Option<Vec<u8>> {
        let until = Instant::now() + wait;
        loop {
            match self.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Msg::Report(r)) => return Some(r),
                Ok(Msg::Refresh) => self.refresh = true,
                Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => {
                    self.quit = true;
                    return None;
                }
                Err(RecvTimeoutError::Timeout) => return None,
            }
        }
    }
}

/// Sleeps on the collection until the device says something; ends when it is unplugged.
fn listen(path: &HSTRING, tx: Sender<Msg>, gone: Arc<AtomicBool>) {
    let Some(file) = File::open(path, GENERIC_READ) else { return };
    crate::util::thread("device-in", move || {
        let file = file;
        let mut buf = [0u8; 64];
        loop {
            let mut n = 0;
            if unsafe { ReadFile(file.0, Some(&mut buf), Some(&mut n), None) }.is_err() || n == 0 {
                break;
            }
            log("<-", &buf[..n as usize]);
            if tx.send(Msg::Report(buf[..n as usize].to_vec())).is_err() {
                break;
            }
        }
        // Unplugged: its way in is dead, even if it is back under the same name before anybody has looked.
        gone.store(true, Ordering::Relaxed);
    });
}

struct Worker {
    port: Port,
    tx: Sender<Msg>,
    found: Arc<Mutex<Vec<Device>>>,
    gone: Arc<AtomicBool>,
}

fn work(port: Port, changed: Arc<dyn Fn() + Send + Sync>) -> Worker {
    let (tx, rx) = channel();
    let found = Arc::new(Mutex::new(vec![]));
    let gone = Arc::new(AtomicBool::new(false));
    for path in port.short.iter().chain(&port.long) {
        listen(path, tx.clone(), gone.clone());
    }
    let out = port.short.as_ref().or(port.long.as_ref()).and_then(|p| File::open(p, GENERIC_WRITE));
    let mut talk: Box<dyn Talk> = match port.family {
        Family::Logitech => Box::new(crate::logitech::Session::new(port.short.is_none())),
        Family::Scape => Box::new(crate::scape::Session::default()),
    };
    let shared = found.clone();
    crate::util::thread("device-ask", move || {
        let mut line = Line { out, rx, refresh: false, quit: false };
        talk.look(&mut line);
        while !line.quit {
            let now = talk.devices(Instant::now());
            if let Ok(mut f) = shared.lock() {
                if *f != now {
                    *f = now;
                    changed();
                }
            }
            if std::mem::take(&mut line.refresh) {
                talk.look(&mut line);
                continue;
            }
            match line.rx.recv() {
                Ok(Msg::Report(r)) => talk.take(&mut line, &r),
                Ok(Msg::Refresh) => line.refresh = true,
                Ok(Msg::Quit) | Err(_) => break,
            }
        }
    });
    Worker { port, tx, found, gone }
}

/// Every such receiver or dongle that is plugged in, each with threads that sleep until there is something to do.
pub struct Hub {
    workers: Vec<Worker>,
    changed: Arc<dyn Fn() + Send + Sync>,
}

impl Hub {
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Hub {
        Hub { workers: vec![], changed: Arc::new(changed) }
    }
    /// Keep to what is plugged in now.
    pub fn plugged(&mut self, ports: Vec<Port>) {
        self.workers.retain(|w| {
            let stays = ports.contains(&w.port) && !w.gone.load(Ordering::Relaxed);
            if !stays {
                let _ = w.tx.send(Msg::Quit);
            }
            stays
        });
        for port in ports {
            if !self.workers.iter().any(|w| w.port == port) {
                self.workers.push(work(port, self.changed.clone()));
            }
        }
    }
    pub fn refresh(&self) {
        for w in &self.workers {
            let _ = w.tx.send(Msg::Refresh);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.workers.is_empty()
    }
    pub fn devices(&self) -> Vec<Device> {
        self.workers.iter().filter_map(|w| w.found.lock().ok()).flat_map(|f| f.clone()).collect()
    }
}
