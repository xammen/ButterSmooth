// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Films are read and shown by a second copy of the program. What the drivers and the decoders take is gone with it as soon
//! as Start closes, a file that is broken on purpose or not cannot take the bar with it, and no sound is ever opened. It draws
//! on a surface it shares with the compositor: no picture passes through us.
//!
//! The copy that cuts and shrinks a file works the same way, only slower and with less right to the processor.
use crate::footage::{self, Film, Info, Order, Why};
use crate::image::Pixels;
use serde::{Deserialize, Serialize};
use smooth_core::backdrop::{Part, Veil};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::DCompositionCreateSurfaceHandle;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::{IMFDXGIBuffer, IMFSample};
use windows::Win32::System::Threading::*;

/// How a second copy of the program is told what it is, see `work`.
pub const WORK: &str = "--footage";
/// Tests and pictures of the interface have no second copy: everything happens where it is asked for.
pub static HERE: AtomicBool = AtomicBool::new(false);
/// Which program that is, if not this one: a test is none.
pub static PROGRAM: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// What it is asked for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Ask {
    /// What a file is: a picture of it with so many pixels at most, a row of small ones as high as this if it is a film, and,
    /// if only pictures of it can be read, a film of them here.
    Look {
        path: String,
        max: u32,
        strip: usize,
        high: u32,
        film: PathBuf,
    },
    Make {
        path: String,
        cut: smooth_core::backdrop::Cut,
        part: Part,
        wide: u32,
        still: PathBuf,
        film: PathBuf,
    },
    /// Show it, on a surface of this size.
    Show {
        path: String,
        w: u32,
        h: u32,
        part: Part,
        surface: isize,
    },
}
/// What it answers. The pixels come behind the line, if there are any.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Say {
    Is {
        info: Info,
        w: u32,
        h: u32,
    },
    Small {
        n: usize,
        w: u32,
        h: u32,
    },
    /// There is a film that can be played, at the place that was named.
    Playable,
    Done {
        part: f32,
    },
    Made {
        info: Info,
        veil: Veil,
    },
    /// There is a picture on the surface, and here it is in the film.
    At {
        secs: f32,
    },
    Not {
        why: Why,
    },
}
impl Say {
    fn bytes(&self) -> usize {
        match self {
            Say::Is { w, h, .. } | Say::Small { w, h, .. } => (*w * *h * 4) as usize,
            _ => 0,
        }
    }
}

// On this side.

/// Ask, and hear what comes, until it is over or `each` says that nobody waits any more. Takes as long as it takes.
pub fn ask(a: Ask, each: &mut dyn FnMut(Say, Option<Pixels>) -> bool) {
    let (over, known) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let mut each = |s: Say, p: Option<Pixels>| {
        let end = matches!(s, Say::Made { .. } | Say::Not { .. });
        over.set(over.get() || end);
        known.set(known.get() || matches!(s, Say::Is { .. }));
        each(s, p)
    };
    if HERE.load(Relaxed) {
        answer(&a, &mut each);
        return;
    }
    // Films that are being made are in nobody's way.
    let Ok(mut c) = start(&a, BELOW_NORMAL_PRIORITY_CLASS) else {
        each(Say::Not { why: Why::Unmade }, None);
        return;
    };
    let mut out = BufReader::new(c.stdout.take().unwrap());
    let mut wanted = true;
    while let Some((s, p)) = heard(&mut out) {
        if !each(s, p) {
            wanted = false;
            break;
        }
    }
    let _ = c.kill();
    let _ = c.wait();
    if wanted && !over.get() && !known.get() {
        // It has fallen over the file.
        each(Say::Not { why: Why::Unreadable }, None);
    }
}
fn heard(out: &mut impl BufRead) -> Option<(Say, Option<Pixels>)> {
    let mut line = String::new();
    out.read_line(&mut line).ok().filter(|n| *n > 0)?;
    let s: Say = serde_json::from_str(line.trim_end()).ok()?;
    let n = s.bytes();
    let (Say::Is { w, h, .. } | Say::Small { w, h, .. }) = s else { return Some((s, None)) };
    let mut bgra = vec![0u8; n];
    out.read_exact(&mut bgra).ok()?;
    Some((s, Some(Pixels { w, h, bgra })))
}
fn start(a: &Ask, class: PROCESS_CREATION_FLAGS) -> std::io::Result<Child> {
    let me = PROGRAM.get().cloned().map_or_else(std::env::current_exe, Ok)?;
    let mut c = Command::new(me);
    c.arg(WORK).creation_flags((CREATE_NO_WINDOW | class).0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut c = c.spawn()?;
    // Whatever it asks for, it is behind whom somebody is looking at.
    let mut a = a.clone();
    if let Ask::Show { surface, .. } = &mut a {
        let mut there = HANDLE::default();
        let r = unsafe { DuplicateHandle(GetCurrentProcess(), HANDLE(*surface as _), HANDLE(c.as_raw_handle()), &mut there, 0, false, DUPLICATE_SAME_ACCESS) };
        if r.is_err() {
            let _ = (c.kill(), c.wait());
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        *surface = there.0 as isize;
    }
    let line = serde_json::to_string(&a)? + "\n";
    c.stdin.as_mut().unwrap().write_all(line.as_bytes())?;
    Ok(c)
}

/// What can be told to a film while it plays.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Tell {
    /// Only this part goes round, from its beginning.
    Round(Part),
    /// Stand still here.
    Still(f32),
    Pause,
    Play,
}
#[derive(Default)]
struct Running {
    child: Option<Child>,
    /// Said before there was anybody to hear it.
    waiting: Vec<Tell>,
}
/// A film that is being shown. It ends when this is dropped.
pub struct Showing {
    child: Arc<Mutex<Running>>,
    surface: HANDLE,
    over: Arc<AtomicBool>,
}
// Safety: the handle belongs to the process, and is closed once.
unsafe impl Send for Showing {}
impl Showing {
    /// Returns at once. `told` hears, on a thread of its own, when there is a picture, and whenever it begins anew.
    pub fn new(path: &str, (w, h): (u32, u32), part: Part, told: impl Fn(Say) + Send + 'static) -> Result<Showing> {
        // What the compositor needs to be able to read it, and the one who draws.
        const ALL: u32 = 0x3;
        let surface = unsafe { DCompositionCreateSurfaceHandle(ALL, None)? };
        let s = Showing { child: Default::default(), surface, over: Default::default() };
        let a = Ask::Show { path: path.into(), w, h, part, surface: surface.0 as isize };
        let (child, over) = (s.child.clone(), s.over.clone());
        // A program takes a moment to start, and Start must not wait for it.
        crate::util::urgent_thread("film", move || {
            let Ok(mut c) = start(&a, NORMAL_PRIORITY_CLASS) else { return };
            let mut out = BufReader::new(c.stdout.take().unwrap());
            {
                let mut r = child.lock().unwrap();
                if over.load(Relaxed) {
                    let _ = (c.kill(), c.wait());
                    return;
                }
                for t in std::mem::take(&mut r.waiting) {
                    write(&mut c, t);
                }
                r.child = Some(c);
            }
            while let Some((s, _)) = heard(&mut out) {
                if !over.load(Relaxed) {
                    told(s);
                }
            }
            if !over.load(Relaxed) {
                // It has ended by itself: nothing plays any more.
                told(Say::Not { why: Why::Unreadable });
            }
        });
        Ok(s)
    }
    /// For `CreateCompositionSurfaceForHandle`.
    pub fn surface(&self) -> HANDLE {
        self.surface
    }
    pub fn tell(&self, t: Tell) {
        let mut r = self.child.lock().unwrap();
        match &mut r.child {
            Some(c) => write(c, t),
            None => r.waiting.push(t),
        }
    }
    pub fn pid(&self) -> Option<u32> {
        self.child.lock().unwrap().child.as_ref().map(|c| c.id())
    }
}
fn write(c: &mut Child, t: Tell) {
    if let (Some(i), Ok(s)) = (&mut c.stdin, serde_json::to_string(&t)) {
        let _ = i.write_all((s + "\n").as_bytes());
    }
}
impl Drop for Showing {
    fn drop(&mut self) {
        self.over.store(true, Relaxed);
        let (child, surface) = (self.child.clone(), self.surface.0 as isize);
        crate::util::urgent_thread("film ends", move || {
            // It has nothing to put in order.
            if let Some(mut c) = child.lock().unwrap().child.take() {
                let _ = (c.kill(), c.wait());
            }
            let _ = unsafe { CloseHandle(HANDLE(surface as _)) };
        });
    }
}

// On the other side.

/// The second copy. It ends when it is done, or when nobody is there any more.
pub fn work() -> i32 {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        // A file that breaks a decoder is nothing to report to anybody.
        windows::Win32::System::Diagnostics::Debug::SetErrorMode(
            windows::Win32::System::Diagnostics::Debug::SEM_NOGPFAULTERRORBOX | windows::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS,
        );
    }
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    let Ok(a) = serde_json::from_str::<Ask>(line.trim_end()) else { return 2 };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if let Ok(t) = serde_json::from_str::<Tell>(&l) {
                let _ = tx.send(t);
            }
        }
        // The one who has asked is gone.
        std::process::exit(0);
    });
    let mut say = |s: Say, p: Option<Pixels>| {
        let mut o = std::io::stdout().lock();
        let line = serde_json::to_string(&s).unwrap_or_default() + "\n";
        let r = o.write_all(line.as_bytes()).and_then(|_| p.map_or(Ok(()), |p| o.write_all(&p.bgra))).and_then(|_| o.flush());
        r.is_ok()
    };
    if let Ask::Show { path, w, h, part, surface } = a {
        return match show(&path, (w, h), part, HANDLE(surface as _), rx, &mut say) {
            Ok(()) => 0,
            Err(_) => {
                say(Say::Not { why: Why::Unreadable }, None);
                1
            }
        };
    }
    answer(&a, &mut say);
    // Not one more word from the drivers.
    std::process::exit(0)
}
fn answer(a: &Ask, say: &mut dyn FnMut(Say, Option<Pixels>) -> bool) {
    let r = match a {
        Ask::Look { path, max, strip, high, film } => look(path, *max, *strip, *high, film, say),
        Ask::Make { path, cut, part, wide, still, film } => {
            let mut last = Instant::now();
            let mut told = |part: f32| {
                let now = Instant::now();
                if now - last < Duration::from_millis(60) {
                    return true;
                }
                last = now;
                say(Say::Done { part }, None)
            };
            let r = footage::make(path, &Order { cut: *cut, part: *part, wide: *wide }, still, film, &mut told);
            r.map(|(info, veil)| {
                say(Say::Made { info, veil }, None);
            })
        }
        Ask::Show { .. } => Ok(()),
    };
    if let Err(why) = r {
        say(Say::Not { why }, None);
    }
}
fn look(path: &str, max: u32, strip: usize, high: u32, film: &Path, say: &mut dyn FnMut(Say, Option<Pixels>) -> bool) -> std::result::Result<(), Why> {
    let (info, p) = footage::look(path, max)?;
    if !say(Say::Is { info, w: p.w, h: p.h }, Some(p)) {
        return Err(Why::Stopped);
    }
    if !info.film {
        return Ok(());
    }
    if !info.round {
        say(Say::Playable, None);
    }
    footage::strip(path, strip, high, |n, p| say(Say::Small { n, w: p.w, h: p.h }, Some(p)))?;
    if info.round {
        footage::playable(path, film, 1280, &mut |part| say(Say::Done { part }, None))?;
        say(Say::Playable, None);
    }
    Ok(())
}

/// Where the film is drawn.
struct Canvas {
    chain: IDXGISwapChain1,
    ctx: ID3D11DeviceContext,
}
impl Canvas {
    fn new(dev: &ID3D11Device, surface: HANDLE, w: u32, h: u32) -> Result<Canvas> {
        unsafe {
            let f: IDXGIFactoryMedia = dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let chain = f.CreateSwapChainForCompositionSurfaceHandle(dev, Some(surface), &d, None)?;
            Ok(Canvas { chain, ctx: dev.GetImmediateContext()? })
        }
    }
    fn draw(&self, s: &IMFSample) -> Result<()> {
        unsafe {
            let b: IMFDXGIBuffer = s.GetBufferByIndex(0)?.cast()?;
            let mut t: Option<ID3D11Texture2D> = None;
            b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as _)?;
            let t = t.ok_or(Error::from(E_FAIL))?;
            let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            self.ctx.CopySubresourceRegion(&back, 0, 0, 0, 0, &t, b.GetSubresourceIndex()?, None);
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}
/// How many seconds a round takes: as long as the part, or as what there was of it if the film has ended before.
fn round(part: Part, last: f32, step: f32, ended: bool) -> f64 {
    let there = if ended { (last - part.from + step).min(part.secs()) } else { part.secs() };
    there.max(0.05) as f64
}
/// So many pictures lie ready: enough to go back to the beginning without anybody noticing.
const READY: usize = 5;
fn show(path: &str, (w, h): (u32, u32), mut part: Part, surface: HANDLE, rx: Receiver<Tell>, say: &mut dyn FnMut(Say, Option<Pixels>) -> bool) -> Result<()> {
    let mut f = Film::to_show(path, w, h)?;
    let (w, h) = f.size();
    let canvas = Canvas::new(f.device().ok_or(Error::from(E_FAIL))?, surface, w, h)?;
    let timer = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)? };
    let sleep = |d: Duration| unsafe {
        let _ = SetWaitableTimer(timer, &-(d.as_nanos() as i64 / 100), 0, None, None, false);
        WaitForSingleObject(timer, INFINITE);
    };
    // Pictures that are ready, with when they are due: seconds since `zero`. `turn` is when this round has begun on that clock.
    let mut ready: std::collections::VecDeque<(f64, f32, bool, IMFSample)> = Default::default();
    let (mut zero, mut turn) = (Instant::now(), 0.0f64);
    let (mut still, mut paused, mut first): (Option<f32>, Option<Instant>, bool) = (None, None, true);
    // The newest picture of this round, and how long after the one before it.
    let (mut last, mut step) = (part.from, 0.0f32);
    // The next picture that is found begins a round.
    let mut begin = true;
    f.seek(part.from)?;
    loop {
        // The last word counts: a hand that pulls says many.
        let mut fresh = None;
        loop {
            let t = if paused.is_some() && still.is_none() && fresh.is_none() && !first {
                rx.recv().map_err(|_| Error::empty())?
            } else {
                match rx.try_recv() {
                    Ok(t) => t,
                    Err(_) => break,
                }
            };
            match t {
                Tell::Pause => paused = paused.or(Some(Instant::now())),
                Tell::Play => {
                    if let Some(p) = paused.take() {
                        zero += p.elapsed();
                    }
                }
                t => fresh = Some(t),
            }
        }
        match fresh {
            Some(Tell::Round(p)) => {
                (part, still, paused, turn, last) = (p, None, None, 0.0, p.from);
                ready.clear();
                f.seek(p.from)?;
                begin = true;
                (zero, first) = (Instant::now(), true);
            }
            Some(Tell::Still(at)) => {
                still = Some(at);
                ready.clear();
            }
            _ => {}
        }
        if let Some(at) = still {
            f.seek(at)?;
            let mut found = None;
            // The nearest whole picture is there at once; from there on to the one that was asked for, unless the hand has gone on.
            let since = Instant::now();
            while let Some((t, s)) = f.next()? {
                let there = t >= at - 0.02;
                found = Some(s);
                if there || since.elapsed() > Duration::from_millis(60) {
                    break;
                }
            }
            if let Some(s) = found {
                canvas.draw(&s)?;
                say(Say::At { secs: at }, None);
            }
            match rx.recv_timeout(Duration::from_secs(600)) {
                Ok(Tell::Still(t)) => still = Some(t),
                Ok(Tell::Round(p)) => {
                    // As above.
                    (part, still, paused, turn, last, first) = (p, None, None, 0.0, p.from, true);
                    f.seek(p.from)?;
                    begin = true;
                    zero = Instant::now();
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return Ok(()),
            }
            // Only the newest.
            continue;
        }
        while ready.len() < READY {
            match f.next()? {
                Some((t, s)) if t < part.to - 0.004 => {
                    if t >= part.from - 0.004 {
                        ready.push_back((turn + (t - part.from) as f64, t, std::mem::take(&mut begin), s));
                        if t > last {
                            step = t - last;
                        }
                        last = t;
                    }
                }
                more => {
                    // Around.
                    if last <= part.from && ready.is_empty() && !first {
                        return Err(E_FAIL.into());
                    }
                    begin = true;
                    turn += round(part, last, step, more.is_none());
                    last = part.from;
                    f.seek(part.from)?;
                }
            }
            if !ready.is_empty() && ready[0].0 <= zero.elapsed().as_secs_f64() {
                break;
            }
        }
        let Some((due, t, begins, s)) = ready.pop_front() else { continue };
        if first {
            // Finding it has taken time that is not the film's.
            zero = Instant::now() - Duration::from_secs_f64(due);
        }
        let now = zero.elapsed().as_secs_f64();
        if due > now {
            sleep(Duration::from_secs_f64(due - now));
        } else if now - due > 0.25 {
            // The computer was asleep, or busy: go on from here instead of running after it.
            zero += Duration::from_secs_f64(now - due);
        } else if now - due > 0.05 && !ready.is_empty() {
            continue;
        }
        canvas.draw(&s)?;
        first = false;
        if begins {
            say(Say::At { secs: t }, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_round_is_as_long_as_what_there_is_of_it() {
        // All of a film, however long it is: 90 pictures, 30 each second.
        let all = Part { from: 0.0, to: f32::MAX };
        assert!((round(all, 89.0 / 30.0, 1.0 / 30.0, true) - 3.0).abs() < 1e-4);
        // A part in the middle, and one that says it goes on longer than the film.
        assert_eq!(round(Part { from: 2.0, to: 6.0 }, 5.96, 0.04, false), 4.0);
        assert!((round(Part { from: 2.0, to: 6.0 }, 4.96, 0.04, true) - 3.0).abs() < 1e-4);
        // A single picture does not go round as fast as it can.
        assert!(round(all, 0.0, 0.0, true) >= 0.05);
    }
}
