// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The sound of a call: its devices, which of them the program really uses, and how loud both ends are. At the microphone that is what
//! Windows measures anyway in the stream the program has open; of the others, what is heard of the program alone (`hear.rs`). No microphone is opened for them, and they are read only while somebody looks. Nothing that was said is kept: a
//! level is one number.
use crate::audio::{controls, devices, enumerator, make_default, Control, Listener};
use crate::hear::{self, Hear};
use crate::util::{self, take};
use crate::Post;
use smooth_core::line::{End, Needle};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub use crate::audio::Device;

/// One end of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub devices: Vec<Device>,
    /// The id of the one in use.
    pub chosen: String,
    /// The program has one of its own, whatever Windows has for calls.
    pub stays: bool,
    /// It was asked to go to the chosen one and is still elsewhere.
    pub lags: bool,
}
/// Into what is spoken, and on what is listened.
pub type Sides = [Side; 2];

#[derive(Clone, Debug)]
pub enum Cmd {
    /// Which program has the call.
    Of(String),
    /// Somebody looks at the levels, or no longer.
    Watch(bool),
    /// Take this microphone (`true`) or output for calls.
    Choose(bool, String),
    /// Something about the devices has changed.
    Changed,
    End,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Tell {
    Sides(Sides),
    /// How loud it is, up to `LOUD`: at the microphone, and what the others say.
    Levels([u8; 2]),
    Failed,
}

/// As often as the levels are read while somebody speaks. The compositor fills in between.
pub const LOOK: Duration = Duration::from_millis(50);
/// And while nobody does.
const LISTEN: Duration = Duration::from_millis(100);
/// Which streams there are is looked at so often while somebody watches, and while the program may be moving.
const AGAIN: u64 = 2000;
const MOVING: u64 = 250;

/// What of the sound system this needs. The tests bring their own: they touch no device.
trait Desk {
    /// The devices of one side, the one for calls, and those the program has open.
    fn side(&mut self, exe: &str, mic: bool) -> (Vec<Device>, String, Vec<String>);
    /// The peak at that end right now, 0 to 1. Nothing if Windows has muted the microphone.
    fn peak(&mut self, mic: bool) -> f32;
    fn choose(&mut self, mic: bool, id: &str) -> bool;
    /// Whose levels somebody looks at now, or that nobody does any more.
    fn look(&mut self, exe: Option<&str>);
}

/// A microphone the program has open.
struct Stream {
    session: IAudioSessionControl2,
    own: ISimpleAudioVolume,
    meter: IAudioMeterInformation,
    device: Option<IAudioEndpointVolume>,
}
struct Real {
    e: IMMDeviceEnumerator,
    mics: Vec<Stream>,
    /// What is heard of it, while somebody looks.
    heard: Option<Hear<hear::Real>>,
    /// Told of new sounds meanwhile: the program may open another one.
    tell: IAudioSessionNotification,
}
impl Desk for Real {
    fn side(&mut self, exe: &str, mic: bool) -> (Vec<Device>, String, Vec<String>) {
        let flow = if mic { eCapture } else { eRender };
        let all = devices(&self.e, flow).unwrap_or_default();
        let usual = unsafe { self.e.GetDefaultAudioEndpoint(flow, eCommunications).and_then(|d| d.GetId()).map(take).unwrap_or_default() };
        let (mut uses, mut streams) = (vec![], vec![]);
        for d in &all {
            let Ok(dev) = (unsafe { self.e.GetDevice(&HSTRING::from(&d.id)) }) else { continue };
            for (session, own, _) in controls(&dev).unwrap_or_default().into_iter().filter(|c: &Control| c.2.eq_ignore_ascii_case(exe)) {
                if unsafe { session.GetState() }.is_ok_and(|s| s == AudioSessionStateActive) {
                    uses.push(d.id.clone());
                }
                if let Some(meter) = mic.then(|| session.cast().ok()).flatten() {
                    streams.push(Stream { session, own, meter, device: unsafe { dev.Activate(CLSCTX_ALL, None) }.ok() });
                }
            }
        }
        if mic {
            self.mics = streams;
        }
        (all, usual, uses)
    }
    fn peak(&mut self, mic: bool) -> f32 {
        if !mic {
            return self.heard.as_mut().map_or(0.0, |h| h.look().into_iter().map(|p| p.1).fold(0.0, f32::max));
        }
        let one = |s: &Stream| unsafe {
            // What is measured is what comes in, also while Windows lets nothing of it through.
            let muted = || s.own.GetMute().is_ok_and(|m| m.as_bool()) || s.device.as_ref().is_some_and(|d| d.GetMute().is_ok_and(|m| m.as_bool()));
            if !s.session.GetState().is_ok_and(|s| s == AudioSessionStateActive) || muted() {
                return 0.0;
            }
            s.meter.GetPeakValue().unwrap_or(0.0)
        };
        self.mics.iter().map(one).fold(0.0, f32::max)
    }
    /// Only for calls. What plays music stays where it is.
    fn choose(&mut self, _: bool, id: &str) -> bool {
        make_default(id, &[eCommunications]).is_ok()
    }
    fn look(&mut self, exe: Option<&str>) {
        let old = self.heard.take();
        self.heard = exe.and_then(|exe| Hear::open(|e| e.eq_ignore_ascii_case(exe), Some(self.tell.clone()), old).ok());
    }
}

/// As long as this is kept, the devices are followed.
pub struct Line(Sender<Cmd>);
impl Line {
    pub fn send(&self, c: Cmd) {
        let _ = self.0.send(c);
    }
}
impl Drop for Line {
    fn drop(&mut self) {
        self.send(Cmd::End);
    }
}

pub fn start(exe: String, post: Post<Tell>) -> Line {
    let (tx, rx) = channel();
    let own = tx.clone();
    util::thread("line", move || {
        let Ok(e) = enumerator() else { return };
        let listener = ComObject::new(Listener(Box::new(move || drop(own.send(Cmd::Changed))), None));
        let on: IMMNotificationClient = listener.to_interface();
        let _ = unsafe { e.RegisterEndpointNotificationCallback(&on) };
        run(&mut Real { e: e.clone(), mics: vec![], heard: None, tell: listener.to_interface() }, exe, &post, &rx);
        let _ = unsafe { e.UnregisterEndpointNotificationCallback(&on) };
    });
    Line(tx)
}

fn run(desk: &mut dyn Desk, mut exe: String, post: &Post<Tell>, rx: &Receiver<Cmd>) {
    let begun = Instant::now();
    let clock = || begun.elapsed().as_millis() as u64;
    let (mut ends, mut needles, mut said) = ([End::default(), End::default()], [Needle::default(); 2], None);
    let (mut watch, mut look, mut next, mut read, mut lit) = (false, true, 0, clock(), [0; 2]);
    loop {
        if look || (watch || ends.iter().any(End::waits)) && clock() >= next {
            let sides: Sides = [0, 1].map(|i| {
                let (devices, usual, uses) = desk.side(&exe, i == 0);
                ends[i].see(usual, uses, clock());
                Side { devices, chosen: ends[i].chosen().into(), stays: ends[i].stays(), lags: ends[i].lags() }
            });
            if said.as_ref() != Some(&sides) {
                said = Some(sides.clone());
                post(Tell::Sides(sides));
            }
            if watch {
                desk.look(Some(&exe));
            }
            next = clock() + if ends.iter().any(End::waits) { MOVING } else { AGAIN };
            look = false;
        }
        let now = clock();
        let level = [0, 1].map(|i| if watch { needles[i].look(desk.peak(i == 0), (now - read) as f32) } else { 0 });
        read = now;
        if std::mem::replace(&mut lit, level) != level {
            post(Tell::Levels(level));
        }
        let first = match watch {
            true => rx.recv_timeout(if needles.iter().all(Needle::rests) { LISTEN } else { LOOK }),
            false if ends.iter().any(End::waits) => rx.recv_timeout(Duration::from_millis(MOVING)),
            false => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        for c in match first {
            Ok(c) => [c].into_iter().chain(rx.try_iter().collect::<Vec<_>>()),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        } {
            match c {
                Cmd::End => return,
                Cmd::Of(e) => (exe, look, ends) = (e, true, Default::default()),
                Cmd::Changed => look = true,
                Cmd::Watch(w) => {
                    (look, needles) = (look || w, Default::default());
                    watch = w;
                    if !w {
                        desk.look(None);
                    }
                }
                Cmd::Choose(mic, id) => {
                    // Whoever asked has moved the tick already, so they are told in any case.
                    said = None;
                    if desk.choose(mic, &id) {
                        ends[!mic as usize].ask(id, clock());
                    } else {
                        post(Tell::Failed);
                    }
                    look = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A sound system of our own.
    #[derive(Default)]
    struct Made {
        usual: [String; 2],
        /// The program has a device of its own there.
        fixed: [Option<String>; 2],
        peak: [f32; 2],
        looks: usize,
        reads: usize,
        /// Whose levels are looked at.
        seen: Option<String>,
        broken: bool,
    }
    #[derive(Clone, Default)]
    struct Stand(Arc<Mutex<Made>>);
    impl Desk for Stand {
        fn side(&mut self, _: &str, mic: bool) -> (Vec<Device>, String, Vec<String>) {
            let mut m = self.0.lock().unwrap();
            m.looks += 1;
            let i = !mic as usize;
            let all = ["a", "b"].map(|n| Device { id: n.into(), name: n.into(), headphones: false }).to_vec();
            (all, m.usual[i].clone(), vec![m.fixed[i].clone().unwrap_or(m.usual[i].clone())])
        }
        fn peak(&mut self, mic: bool) -> f32 {
            let mut m = self.0.lock().unwrap();
            m.reads += 1;
            m.peak[!mic as usize]
        }
        fn choose(&mut self, mic: bool, id: &str) -> bool {
            let mut m = self.0.lock().unwrap();
            if !m.broken {
                m.usual[!mic as usize] = id.into();
            }
            !m.broken
        }
        fn look(&mut self, exe: Option<&str>) {
            self.0.lock().unwrap().seen = exe.map(Into::into);
        }
    }
    type Told = Arc<Mutex<Vec<Tell>>>;
    fn stand() -> (Line, Stand, Told) {
        let (tx, rx) = channel();
        let (desk, told) = (Stand::default(), Told::default());
        desk.0.lock().unwrap().usual = ["a".into(), "a".into()];
        let (mut d, t) = (desk.clone(), told.clone());
        std::thread::spawn(move || run(&mut d, "x".into(), &(Arc::new(move |n| t.lock().unwrap().push(n)) as Post<Tell>), &rx));
        (Line(tx), desk, told)
    }
    fn until(what: &str, ok: impl Fn() -> bool) {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(8), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn sides(t: &Told) -> Option<[(String, bool); 2]> {
        t.lock().unwrap().iter().rev().find_map(|t| if let Tell::Sides(s) = t { Some(s.clone().map(|s| (s.chosen, s.stays))) } else { None })
    }
    fn levels(t: &Told) -> [u8; 2] {
        t.lock().unwrap().iter().rev().find_map(|t| if let Tell::Levels(l) = t { Some(*l) } else { None }).unwrap_or_default()
    }
    fn is(a: (&str, bool), b: (&str, bool)) -> Option<[(String, bool); 2]> {
        Some([(a.0.into(), a.1), (b.0.into(), b.1)])
    }

    #[test]
    fn nothing_is_read_unless_somebody_looks() {
        let (line, desk, told) = stand();
        until("the devices", || sides(&told) == is(("a", false), ("a", false)));
        desk.0.lock().unwrap().peak = [0.5, 0.0];
        let looks = desk.0.lock().unwrap().looks;
        std::thread::sleep(Duration::from_millis(400));
        let counted = || {
            let m = desk.0.lock().unwrap();
            (m.reads, m.looks)
        };
        let seen = || desk.0.lock().unwrap().seen.clone();
        assert_eq!((counted(), seen()), ((0, looks), None));
        line.send(Cmd::Watch(true));
        until("we are heard", || levels(&told)[0] > 10 && levels(&told)[1] == 0);
        assert_eq!(seen().as_deref(), Some("x"));
        line.send(Cmd::Of("y".into()));
        until("the other program", || seen().as_deref() == Some("y"));
        // The same again is no news.
        let said = told.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(told.lock().unwrap().len(), said);
        line.send(Cmd::Watch(false));
        until("dark again", || levels(&told) == [0, 0]);
        assert_eq!(seen(), None, "whatever listened is gone");
        let reads = desk.0.lock().unwrap().reads;
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(desk.0.lock().unwrap().reads, reads);
    }
    /// The real thing, only read: Discord and whatever else plays now. Nobody may speak meanwhile, and something has to play.
    /// `cargo test -p smooth-platform the_others_lie_still -- --ignored --nocapture`
    #[test]
    #[ignore = "reads how loud the programs are that play now"]
    fn the_others_lie_still_while_music_plays() {
        use crate::tap::Tap;
        use std::collections::BTreeMap;
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let e = enumerator().unwrap();
        let me = std::process::id();
        let sounds = |flow| -> Vec<(u32, Control)> {
            let all = devices(&e, flow).unwrap();
            let each = all.iter().flat_map(|d| controls(&unsafe { e.GetDevice(&HSTRING::from(&d.id)) }.unwrap()).unwrap());
            each.filter(|c| unsafe { c.0.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)).map(|c| (unsafe { c.0.GetProcessId() }.unwrap(), c)).collect()
        };
        let ours = || sounds(eRender).iter().chain(&sounds(eCapture)).filter(|s| s.0 == me).count();
        let is_discord = |exe: &str| util::file_stem(exe).to_lowercase().starts_with("discord");
        let out = sounds(eRender);
        let discord = out.iter().find(|s| is_discord(&s.1 .2)).expect("a call in Discord");
        let mut meter = (discord.1 .0.cast::<IAudioMeterInformation>().unwrap(), 0.0f32);
        // Who has a microphone, and what its meter says.
        let mut mics: Vec<(String, bool, IAudioMeterInformation, f32)> =
            sounds(eCapture).iter().map(|(_, c)| (util::file_stem(&c.2), unsafe { c.1.GetMute() }.is_ok_and(|m| m.as_bool()), c.0.cast().unwrap(), 0.0)).collect();
        let mut others: Vec<(String, Tap)> = out.iter().filter(|s| s.0 != discord.0).filter_map(|s| Some((util::file_stem(&s.1 .2), Tap::on(s.0).ok()?))).collect();
        let told = Told::default();
        let t = told.clone();
        let line = start(discord.1 .2.clone(), Arc::new(move |n| t.lock().unwrap().push(n)));
        line.send(Cmd::Watch(true));
        let (from, mut looks, mut loud, mut most) = (Instant::now(), 0, 0, BTreeMap::<String, f32>::new());
        while from.elapsed() < Duration::from_secs(25) {
            std::thread::sleep(Duration::from_millis(100));
            let mut any = false;
            for (name, tap) in &mut others {
                let v = tap.peak().unwrap_or(0.0);
                any |= v > 0.005;
                let m = most.entry(name.clone()).or_default();
                *m = m.max(v);
            }
            meter.1 = meter.1.max(unsafe { meter.0.GetPeakValue() }.unwrap());
            mics.iter_mut().for_each(|m| m.3 = m.3.max(unsafe { m.2.GetPeakValue() }.unwrap_or(0.0)));
            (looks, loud) = (looks + 1, loud + any as u32);
        }
        others.clear();
        let levels: Vec<[u8; 2]> = told.lock().unwrap().iter().filter_map(|t| if let Tell::Levels(l) = t { Some(*l) } else { None }).collect();
        let top = |i: usize| levels.iter().map(|l| l[i]).max().unwrap_or(0);
        println!("the others played in {loud} of {looks} looks, at most {most:?}");
        println!("the meter of Discord said {:.5} at most", meter.1);
        for (exe, muted, _, top) in &mics {
            println!("a microphone is open in {exe}, muted there: {muted}, {top:.5} at most");
        }
        println!("the line: we {} at most, the others {}, of {}", top(0), top(1), smooth_core::line::LOUD);
        std::thread::sleep(Duration::from_millis(500));
        let open = ours();
        line.send(Cmd::Watch(false));
        let shut = Instant::now();
        while ours() > 0 && shut.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("open while somebody looked: {open}, {:?} later: {}", shut.elapsed(), ours());
        assert!(loud * 2 > looks, "nothing played");
        assert_eq!((top(1), open, ours()), (0, 1, 0));
    }
    #[test]
    fn a_device_is_chosen_and_the_program_goes_there_or_not() {
        let (line, desk, told) = stand();
        until("the devices", || sides(&told).is_some());
        line.send(Cmd::Choose(true, "b".into()));
        until("another microphone", || sides(&told) == is(("b", false), ("a", false)));
        // Here it has one of its own.
        desk.0.lock().unwrap().fixed[1] = Some("a".into());
        line.send(Cmd::Choose(false, "b".into()));
        until("the tick is on what was chosen", || sides(&told) == is(("b", false), ("b", false)));
        until("and goes back to what is used", || sides(&told) == is(("b", false), ("a", true)));
        desk.0.lock().unwrap().broken = true;
        let sides_told = || told.lock().unwrap().iter().filter(|t| matches!(t, Tell::Sides(_))).count();
        let before = sides_told();
        line.send(Cmd::Choose(true, "a".into()));
        until("the tick goes back, though nothing is new", || sides_told() > before);
        until("it did not work", || told.lock().unwrap().contains(&Tell::Failed));
        assert_eq!(sides(&told), is(("b", false), ("a", true)));
    }
}
