//! Volume, outputs, per-app volume, and the live levels behind the music animation.
#![allow(non_snake_case)] // for `IPolicyConfig`, whose names are not ours
use crate::hear::{self, Hear};
use crate::tap::Tap;
use crate::util::{process_path, take};
use crate::Post;
use smooth_core::line::Needle;
use smooth_core::mixer::{Loud, Source, Who};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Relaxed, SeqCst},
};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, E_FAIL, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub headphones: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Program path, or empty for system sounds.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
    /// The outputs it has a sound on, by id; the ones it plays on first.
    pub on: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sound {
    pub volume: f32,
    pub muted: bool,
    /// Id of the output in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    pub sessions: Vec<Session>,
    /// The same for microphones. Looked up at the beginning, and while someone looks at them.
    pub input: String,
    pub inputs: Vec<Device>,
}
impl Sound {
    /// Whether that is news to somebody who knows `was`. A program that fades the volume moves it by less than anybody could
    /// tell, hundreds of times a second. Without a slider in sight only half a hundredth is one: from there on the bar has
    /// another number or another sign. `close`: somebody has one before them.
    pub fn is_news(&self, was: &Sound, close: bool) -> bool {
        let step = |v: f32| if close { v.to_bits() } else { (v * 200.0) as u32 };
        step(self.volume) != step(was.volume)
            || self.muted != was.muted
            || self.device != was.device
            || self.input != was.input
            || self.devices != was.devices
            || self.inputs != was.inputs
            || self.sessions != was.sessions
    }
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    /// Somebody has turned the volume or muted it. Everything else is as it was.
    Turned,
    Volume(f32),
    /// Change by hundredths.
    Step(i32),
    ToggleMute,
    Device(String),
    Session(String, f32),
    SessionMute(String, bool),
    /// Change an app by hundredths, all that is heard of it. By 0 it only asks. `Heard` is the answer.
    Turn(Who, i32),
    /// Keep the per-app list fresh; only while someone is looking at it.
    Watch(bool),
    /// Somebody has a slider of the volume before them: every step of it is news, however small.
    Slider(bool),
    /// Say how loud each of them is right now, too; only while someone sees that. It ends with `Watch`.
    Hear(bool),
    /// A sound came or went.
    Changed,
}
impl Cmd {
    /// Whether everything is looked up for it, and not only the volume.
    fn looks(&self) -> bool {
        !matches!(self, Cmd::Turned | Cmd::Volume(_) | Cmd::Step(_) | Cmd::ToggleMute | Cmd::Turn(..))
    }
}
/// How loud the app of a `Turn` is now. `None`: nothing can be heard of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub app: String,
    pub loud: Option<Loud>,
    /// It can be heard right now, or could be if it were louder.
    pub playing: bool,
    /// The programs it is heard from.
    pub exes: Vec<String>,
}

/// The programs that play, and how far the level of each reaches, of `line::LOUD`.
pub type Peaks = Vec<(String, u8)>;
/// So often the levels are read. The compositor fills in between.
pub const PEAK: Duration = Duration::from_millis(90);
/// The same once nothing was to be heard for a while: a paused video leaves its sound open.
const HUSH: Duration = Duration::from_millis(450);
const PATIENT: u32 = 10;

/// How loud each program that plays is. Nothing is recorded.
struct Hearing {
    programs: Hear<hear::Real>,
    needles: Vec<(String, Needle)>,
    last: Peaks,
    since: Instant,
    /// So many looks in a row there was nothing.
    still: u32,
}
impl Hearing {
    fn new(sessions: &[Session], old: Option<Hearing>) -> Option<Hearing> {
        let needles: Vec<_> = sessions
            .iter()
            .filter(|s| s.playing && !s.muted && !s.exe.is_empty())
            .map(|s| {
                // Another sound came or went. That does not stop the lights of the others.
                let known = old.as_ref().and_then(|o| o.needles.iter().find(|n| n.0 == s.exe)).map(|n| n.1);
                (s.exe.clone(), known.unwrap_or_default())
            })
            .collect();
        let programs = Hear::open(|exe| needles.iter().any(|n| n.0 == exe), None, old.map(|o| o.programs)).ok()?;
        Some(Hearing { programs, needles, last: vec![], since: Instant::now(), still: 0 })
    }
    fn pause(&self) -> Option<Duration> {
        (!self.needles.is_empty()).then_some(if self.still > PATIENT { HUSH } else { PEAK })
    }
    /// The levels, if they are others than before.
    fn look(&mut self) -> Option<Peaks> {
        let ms = self.since.elapsed().as_secs_f32() * 1000.0;
        self.since = Instant::now();
        let peaks = self.programs.look();
        let of = |exe: &str| peaks.iter().find(|p| p.0 == exe).map_or(0.0, |p| p.1);
        let now: Peaks = self.needles.iter_mut().map(|(exe, needle)| (exe.clone(), needle.look(of(exe), ms))).collect();
        self.still = if now.iter().any(|n| n.1 > 0) { 0 } else { self.still + 1 };
        (now != self.last).then(|| {
            self.last.clone_from(&now);
            now
        })
    }
}

/// Make a device the one Windows takes for these uses.
pub(crate) fn make_default(id: &str, roles: &[ERole]) -> Result<()> {
    if crate::util::guest() {
        return Ok(());
    }
    let id = HSTRING::from(id);
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        roles.iter().try_for_each(|r| p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), *r).ok())
    }
}

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient, IAudioSessionNotification, IAudioSessionEvents)]
pub(crate) struct Listener(
    pub(crate) Box<dyn Fn()>,
    /// Called instead when a sound that is known already gets louder, starts or ends. Without it the volume is nobody's business.
    pub(crate) Option<Box<dyn Fn()>>,
);
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.0();
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Listener_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.0();
        Ok(())
    }
}
impl IAudioSessionEvents_Impl for Listener_Impl {
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.1.as_ref().unwrap_or(&self.0)();
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        if let Some(f) = &self.1 {
            f();
        }
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
}

pub(crate) fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
pub(crate) fn devices(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<Device>> {
    unsafe {
        let c = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        let device = |i| {
            let d = c.Item(i)?;
            let p = d.OpenPropertyStore(STGM_READ)?;
            let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
            let form = p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(1);
            Ok::<_, Error>(Device { id: take(d.GetId()?), name: p.GetValue(&key)?.to_string(), headphones: matches!(form as i32, 3 | 5) })
        };
        // One that is just being pulled out takes none of the others with it.
        out.extend((0..c.GetCount()?).filter_map(|i| device(i).ok()));
        Ok(out)
    }
}

pub(crate) type Control = (IAudioSessionControl2, ISimpleAudioVolume, String);
pub(crate) fn controls(d: &IMMDevice) -> Result<Vec<Control>> {
    controls_of(&unsafe { d.Activate(CLSCTX_ALL, None) }?)
}
/// To have the sessions counted is also what makes Windows tell of new ones.
fn controls_of(m: &IAudioSessionManager2) -> Result<Vec<Control>> {
    unsafe {
        let l = m.GetSessionEnumerator()?;
        let mut out = vec![];
        for i in 0..l.GetCount()? {
            // One that is just ending does not silence the others.
            out.extend(l.GetSession(i).and_then(|s| control(&s)).ok().flatten());
        }
        Ok(out)
    }
}
/// `None` for one that is over, or that nobody knows the program of.
fn control(c: &IAudioSessionControl) -> Result<Option<Control>> {
    unsafe {
        let c: IAudioSessionControl2 = c.cast()?;
        if c.GetState()? == AudioSessionStateExpired {
            return Ok(None);
        }
        let system = c.IsSystemSoundsSession().0 == 0;
        let exe = if system { String::new() } else { c.GetProcessId().ok().and_then(process_path).unwrap_or_default() };
        if exe.is_empty() && !system {
            return Ok(None);
        }
        let v = c.cast()?;
        Ok(Some((c, v, exe)))
    }
}
/// One for each program, whatever it has open. With each: the output it is on.
fn list<'a>(all: impl Iterator<Item = (&'a str, &'a Control)>) -> Vec<Session> {
    let mut out: Vec<Session> = vec![];
    for (on, (c, v, exe)) in all {
        let state = unsafe { c.GetState() }.unwrap_or(AudioSessionStateExpired);
        if state == AudioSessionStateExpired {
            continue;
        }
        let (playing, loud) = (state == AudioSessionStateActive, loud(v));
        let s = Session { exe: exe.clone(), volume: loud.volume, muted: loud.muted, playing, on: vec![on.into()] };
        match out.iter_mut().find(|o| o.exe == s.exe) {
            Some(o) => {
                // What can be heard says how loud it is.
                if playing && !o.playing {
                    (o.volume, o.muted, o.playing) = (s.volume, s.muted, true);
                    o.on.insert(0, on.into());
                } else {
                    o.on.push(on.into());
                }
                let mut seen = vec![];
                o.on.retain(|d| {
                    !seen.contains(d) && {
                        seen.push(d.clone());
                        true
                    }
                });
            }
            None => out.push(s),
        }
    }
    out.sort_by_key(|s| (s.exe.is_empty(), !s.playing, s.exe.to_lowercase()));
    out
}
fn loud(v: &ISimpleAudioVolume) -> Loud {
    unsafe { Loud { volume: v.GetMasterVolume().unwrap_or(1.0), muted: v.GetMute().is_ok_and(|m| m.as_bool()) } }
}
fn set(v: &ISimpleAudioVolume, to: Loud) {
    unsafe {
        let _ = v.SetMasterVolume(to.volume.clamp(0.0, 1.0), std::ptr::null());
        let _ = v.SetMute(to.muted, std::ptr::null());
    }
}
/// What plays on any output: an app need not be on the usual one.
fn everywhere(e: &IMMDeviceEnumerator) -> Vec<(String, Control)> {
    let Ok(all) = (unsafe { e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }) else { return vec![] };
    let each = (0..unsafe { all.GetCount() }.unwrap_or(0)).filter_map(|i| unsafe { all.Item(i) }.ok());
    each.flat_map(|d| {
        let id = unsafe { d.GetId() }.map(take).unwrap_or_default();
        controls(&d).unwrap_or_default().into_iter().map(move |c| (id.clone(), c))
    })
    .collect()
}
/// Who started whom.
pub(crate) fn parents() -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            out.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}
/// Everything that is heard of an app.
fn heard_of(e: &IMMDeviceEnumerator, who: &Who, player: Option<&Player>) -> Vec<Control> {
    let above = OnceCell::new();
    let its = |c: &Control| {
        if player.is_some_and(|p| p.has(&c.0, &c.2)) {
            return true;
        }
        let mut line = vec![unsafe { c.0.GetProcessId() }.unwrap_or(0)];
        // It takes a few milliseconds to ask, and mostly the program says it all.
        if !who.own.iter().chain(&who.others).any(|w| w.1.eq_ignore_ascii_case(&c.2)) {
            let above = above.get_or_init(parents);
            while let Some(up) = above.get(&line[line.len() - 1]).filter(|p| **p != 0 && !line.contains(p)) {
                line.push(*up);
            }
        }
        who.plays(&Source { exe: c.2.clone(), line })
    };
    everywhere(e).into_iter().map(|c| c.1).filter(its).collect()
}
/// How loud they are together: as loud as what can be heard.
fn together(all: &[Control]) -> Option<Loud> {
    let of = |c: &&Control| unsafe { c.0.GetState() }.unwrap_or(AudioSessionStateExpired);
    let live = || all.iter().filter(move |c| of(c) != AudioSessionStateExpired);
    let best = live().filter(|c| of(c) == AudioSessionStateActive).chain(live());
    let best: Vec<Loud> = best.map(|c| loud(&c.1)).collect();
    best.iter().copied().find(|l| !l.muted).or(best.first().copied())
}

/// The list of who plays what, kept fresh by Windows and not by asking again and again.
struct Desk {
    listener: ComObject<Listener>,
    on: Vec<IAudioSessionManager2>,
    held: Vec<(String, Control)>,
}
impl Desk {
    fn new(tx: &Sender<Cmd>) -> Desk {
        let (a, b) = (tx.clone(), tx.clone());
        let listener = ComObject::new(Listener(Box::new(move || drop(a.send(Cmd::Changed))), Some(Box::new(move || drop(b.send(Cmd::Refresh))))));
        Desk { listener, on: vec![], held: vec![] }
    }
    /// Listen first and look then, so that nothing gets lost in between.
    fn look(&mut self, e: &IMMDeviceEnumerator) {
        self.close();
        let (on_new, on_change): (IAudioSessionNotification, IAudioSessionEvents) = (self.listener.to_interface(), self.listener.to_interface());
        unsafe {
            let Ok(all) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return };
            for d in (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()) {
                let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let _ = m.RegisterSessionNotification(&on_new);
                // As in `Ears`: Windows only tells of new ones once the old ones were counted.
                let _ = m.GetSessionEnumerator().and_then(|l| l.GetCount());
                self.on.push(m);
            }
        }
        self.held = everywhere(e);
        self.held.iter().for_each(|c| drop(unsafe { c.1 .0.RegisterAudioSessionNotification(&on_change) }));
    }
    fn close(&mut self) {
        let (on_new, on_change): (IAudioSessionNotification, IAudioSessionEvents) = (self.listener.to_interface(), self.listener.to_interface());
        unsafe {
            self.on.drain(..).for_each(|m| drop(m.UnregisterSessionNotification(&on_new)));
            self.held.drain(..).for_each(|c| drop(c.1 .0.UnregisterAudioSessionNotification(&on_change)));
        }
    }
    /// What we have open ourselves only listens, and comes and goes with whoever looks. That is no app with a volume.
    fn sessions(&self) -> Vec<Session> {
        // The tests play a silence of their own.
        let ours = |c: &Control| !cfg!(test) && unsafe { c.0.GetProcessId() }.is_ok_and(|p| p == std::process::id());
        list(self.held.iter().filter(|c| !ours(&c.1)).map(|c| (c.0.as_str(), &c.1)))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.close();
    }
}

/// What Windows has told `Ears` since they were asked last.
struct News {
    /// Devices came or went.
    devices: AtomicBool,
    /// One of the sounds we follow began, stopped or ended.
    ours: AtomicBool,
    /// Sounds that are new, and on which of our devices. Whose they are is not asked here: Windows waits for us.
    new: Mutex<Vec<(usize, New)>>,
    changed: Box<dyn Fn() + Send + Sync>,
}
struct New(IAudioSessionControl);
/// Windows hands it over on a thread of its own, and that one and whoever asks are in the same apartment, where it may be used from any.
unsafe impl Send for New {}
#[implement(IMMNotificationClient, IAudioSessionNotification, IAudioSessionEvents)]
struct Ear {
    device: usize,
    news: Arc<News>,
}
impl Ear {
    fn tell(&self, what: &AtomicBool) -> Result<()> {
        what.store(true, SeqCst);
        (self.news.changed)();
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.tell(&self.news.devices)
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.tell(&self.news.devices)
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    /// The sounds that move to another device are new ones there, and are told of as such.
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Ear_Impl {
    fn OnSessionCreated(&self, new: Ref<IAudioSessionControl>) -> Result<()> {
        self.news.new.lock().unwrap().extend(new.as_ref().map(|c| (self.device, New(c.clone()))));
        (self.news.changed)();
        Ok(())
    }
}
impl IAudioSessionEvents_Impl for Ear_Impl {
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.tell(&self.news.ours)
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.tell(&self.news.ours)
    }
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
}

/// Tracks which programs use a microphone, or play something. To go through all sounds of all devices takes thirty milliseconds of
/// a processor, and every program that opens one is news. So that is only done when devices come or go. In between one that
/// is new is looked at, and only if we follow it the sounds of its device are.
pub struct Ears {
    e: IMMDeviceEnumerator,
    news: Arc<News>,
    /// For the devices, and for the sounds we follow.
    ear: ComObject<Ear>,
    /// Which those are.
    own: fn(&str) -> bool,
    held: Vec<Listened>,
}
/// A device: whether it is a microphone, what reports new sounds for as long as it is kept, and those we follow.
struct Listened {
    mic: bool,
    device: IMMDevice,
    of: IAudioSessionManager2,
    ear: ComObject<Ear>,
    its: Vec<Control>,
}
impl Listened {
    fn close(&mut self, ear: &IAudioSessionEvents) {
        self.its.drain(..).for_each(|c| drop(unsafe { c.0.UnregisterAudioSessionNotification(ear) }));
    }
    /// Neither the one Windows hands over with the news that it is there, nor those in the list of whoever hears that news, say
    /// anything when they stop. So the list is always asked for anew.
    fn look(&mut self, ear: &IAudioSessionEvents, own: fn(&str) -> bool) {
        self.close(ear);
        self.its = controls(&self.device).unwrap_or_default().into_iter().filter(|c| own(&c.2)).collect();
        self.its.iter().for_each(|c| drop(unsafe { c.0.RegisterAudioSessionNotification(ear) }));
    }
}
impl Ears {
    /// `changed` is called on other threads and must return at once. After it, ask again.
    pub fn new(own: fn(&str) -> bool, changed: impl Fn() + Send + Sync + 'static) -> Result<Ears> {
        let news = Arc::new(News { devices: true.into(), ours: false.into(), new: Mutex::default(), changed: Box::new(changed) });
        let ears = Ears { e: enumerator()?, ear: ComObject::new(Ear { device: 0, news: news.clone() }), news, own, held: vec![] };
        unsafe { ears.e.RegisterEndpointNotificationCallback(&ears.ear.to_interface::<IMMNotificationClient>())? };
        Ok(ears)
    }
    /// Who has a microphone open.
    pub fn recording(&mut self) -> Vec<String> {
        self.follow(&[eCapture]);
        let mut out: Vec<String> = self.held.iter().flat_map(|d| &d.its).filter(|c| playing(c) && !c.2.is_empty()).map(|c| c.2.clone()).collect();
        out.sort();
        out.dedup();
        out
    }
    /// The programs that are followed, and whether each has a microphone open and plays something. `None`: nothing has happened to
    /// their sounds since the last time, only to those of others.
    pub fn talking(&mut self) -> Option<Vec<(String, bool, bool)>> {
        if !self.follow(&[eCapture, eRender]) {
            return None;
        }
        let mut out: Vec<(String, bool, bool)> = vec![];
        for (mic, c) in self.held.iter().flat_map(|d| d.its.iter().map(|c| (d.mic, c))) {
            let i = out.iter().position(|o| o.0 == c.2).unwrap_or_else(|| {
                out.push((c.2.clone(), false, false));
                out.len() - 1
            });
            out[i].1 |= mic && playing(c);
            out[i].2 |= !mic && playing(c);
        }
        Some(out)
    }
    /// Take note of what is new. `true`: it has to do with those we follow.
    fn follow(&mut self, flows: &[EDataFlow]) -> bool {
        let mut any = self.news.ours.swap(false, SeqCst);
        if self.news.devices.swap(false, SeqCst) {
            self.sweep(flows);
            any = true;
        }
        let mut new = std::mem::take(&mut *self.news.new.lock().unwrap());
        new.retain(|(_, c)| control(&c.0).ok().flatten().is_some_and(|c| (self.own)(&c.2)));
        let on = self.ear.to_interface();
        for (n, d) in self.held.iter_mut().enumerate() {
            if new.iter().any(|new| new.0 == n) {
                d.look(&on, self.own);
                any = true;
            }
            if any {
                d.its.retain(|c| {
                    let there = unsafe { c.0.GetState() }.is_ok_and(|s| s != AudioSessionStateExpired);
                    if !there {
                        let _ = unsafe { c.0.UnregisterAudioSessionNotification(&on) };
                    }
                    there
                });
            }
        }
        any
    }
    /// Register before reading so we don't miss any events.
    fn sweep(&mut self, flows: &[EDataFlow]) {
        let on = self.ear.to_interface();
        unsafe {
            for mut d in self.held.drain(..) {
                let _ = d.of.UnregisterSessionNotification(&d.ear.to_interface::<IAudioSessionNotification>());
                d.close(&on);
            }
            // The devices have other numbers now, and all their sounds are looked at anyway.
            self.news.new.lock().unwrap().clear();
            for &flow in flows {
                let Ok(all) = self.e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { continue };
                for d in (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()) {
                    let Ok(of) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                    let ear = ComObject::new(Ear { device: self.held.len(), news: self.news.clone() });
                    let _ = of.RegisterSessionNotification(&ear.to_interface::<IAudioSessionNotification>());
                    let mut d = Listened { mic: flow == eCapture, device: d, of, ear, its: vec![] };
                    // Looks unused, but Windows only reports new sessions after we've counted the existing ones...
                    let _ = d.of.GetSessionEnumerator().and_then(|l| l.GetCount());
                    d.look(&on, self.own);
                    self.held.push(d);
                }
            }
        }
    }
}
fn playing(c: &Control) -> bool {
    unsafe { c.0.GetState() }.is_ok_and(|s| s == AudioSessionStateActive)
}

/// How long we believe to know what belongs to an app.
const KNOWN: Duration = Duration::from_secs(2);

/// Set everything of a program.
fn mixed(e: &IMMDeviceEnumerator, exe: &str, to: impl Fn(Loud) -> Loud) {
    everywhere(e).iter().filter(|c| c.1 .2 == exe).for_each(|c| set(&c.1 .1, to(loud(&c.1 .1))));
}

/// Runs until the sender is dropped.
pub fn start(post: Post<Sound>, heard: Post<Heard>, peaks: Post<Peaks>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("sound", move || unsafe {
        let Ok(e) = enumerator() else { return };
        let on_volume = own.clone();
        let refresh = || {
            let own = own.clone();
            Listener(Box::new(move || drop(own.send(Cmd::Refresh))), None)
        };
        let on_volume: IAudioEndpointVolumeCallback = Listener(Box::new(move || drop(on_volume.send(Cmd::Turned))), None).into();
        let on_device: IMMNotificationClient = refresh().into();
        let _ = e.RegisterEndpointNotificationCallback(&on_device);
        let mut open: Option<(IMMDevice, IAudioEndpointVolume, String)> = None;
        // What was told last.
        let mut last = Sound::default();
        // The microphones are looked up once, and then while somebody looks.
        let mut mics = false;
        let mut desk: Option<Desk> = None;
        let (mut hears, mut slider) = (false, false);
        let mut hearing: Option<Hearing> = None;
        // Whose volume is turned, and since when we know what belongs to it.
        let mut turned: Option<(Who, Instant, Vec<Control>)> = None;
        // Who that is by its name in the media controls takes a look into Start.
        let mut player: Option<Player> = None;
        let mut next = Cmd::Refresh;
        // Taken from the queue, but not yet its turn.
        let mut kept = None;
        loop {
            if let Cmd::Turn(who, by) = &next {
                let known = turned.take().filter(|t| t.0 == *who && t.1.elapsed() < KNOWN);
                if let Some(app) = who.player.as_ref().filter(|a| player.as_ref().is_none_or(|p| p.app != **a)) {
                    player = Some(Player::new(app.clone()));
                }
                let (_, since, all) = known.unwrap_or_else(|| (who.clone(), Instant::now(), heard_of(&e, who, player.as_ref().filter(|_| who.player.is_some()))));
                let active = all.iter().any(playing);
                let by = if who.sounding && !active { 0 } else { *by };
                let loud = together(&all).map(|l| l.turned(by));
                if let Some(l) = loud.filter(|_| by != 0) {
                    all.iter().for_each(|c| set(&c.1, l));
                }
                let mut exes: Vec<String> = all.iter().map(|c| c.2.clone()).collect();
                exes.sort();
                exes.dedup();
                heard(Heard { app: who.app.clone(), loud, playing: active, exes });
                turned = Some((who.clone(), since, all));
            } else if let (Cmd::Turned | Cmd::Volume(_) | Cmd::Step(_) | Cmd::ToggleMute, Some((_, v, _))) = (&next, open.as_ref().filter(|o| answers(&o.1))) {
                // Many times a second under a finger. To ask for the devices takes a hundred times as long, and those are the same.
                turn(v, &next);
                let now = Sound { volume: v.GetMasterVolumeLevelScalar().unwrap_or(0.0), muted: v.GetMute().is_ok_and(|m| m.as_bool()), ..last.clone() };
                if now.is_news(&last, slider) {
                    last = now.clone();
                    post(now);
                }
            } else {
                let current = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok();
                let id = current.as_ref().and_then(|d| d.GetId().ok()).map(take).unwrap_or_default();
                if anew(open.as_ref().map(|o| (o.2.as_str(), answers(&o.1))), &id) {
                    if let Some(o) = open.take() {
                        let _ = o.1.UnregisterControlChangeNotify(&on_volume);
                    }
                    if let Some(d) = current {
                        if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                            let _ = v.RegisterControlChangeNotify(&on_volume);
                            open = Some((d, v, id.clone()));
                        }
                    }
                }
                if let Some((_, v, _)) = &open {
                    turn(v, &next);
                }
                match &next {
                    Cmd::Device(id) => {
                        let _ = make_default(id, &[eConsole, eMultimedia, eCommunications]);
                    }
                    Cmd::Session(exe, x) => mixed(&e, exe, |_| Loud { volume: *x, muted: *x <= 0.001 }),
                    Cmd::SessionMute(exe, m) => mixed(&e, exe, |l| Loud { muted: *m, ..l }),
                    Cmd::Watch(true) if desk.is_none() => desk.insert(Desk::new(&own)).look(&e),
                    Cmd::Watch(false) => (desk, hears) = (None, false),
                    Cmd::Hear(on) => hears = *on,
                    Cmd::Slider(on) => slider = *on,
                    _ => {}
                }
                let mut now = Sound { device: id, devices: devices(&e, eRender).unwrap_or_default(), ..Default::default() };
                // A new output brings its own sounds.
                if let Some(d) = desk.as_mut().filter(|_| matches!(next, Cmd::Changed) || now.devices != last.devices) {
                    d.look(&e);
                }
                (now.input, now.inputs) = (last.input.clone(), last.inputs.clone());
                if desk.is_some() || !std::mem::replace(&mut mics, true) {
                    now.inputs = devices(&e, eCapture).unwrap_or_default();
                    now.input = e.GetDefaultAudioEndpoint(eCapture, eConsole).and_then(|d| d.GetId()).map(take).unwrap_or_default();
                }
                if let Some((_, v, _)) = &open {
                    now.volume = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                    now.muted = v.GetMute().is_ok_and(|m| m.as_bool());
                }
                now.sessions = desk.as_ref().map(Desk::sessions).unwrap_or_default();
                // Who can be heard is only another question if somebody has begun, ended or been muted.
                let who = |s: &Sound| s.sessions.iter().map(|s| (s.exe.clone(), s.playing, s.muted, s.on.clone())).collect::<Vec<_>>();
                if !hears {
                    hearing = None;
                } else if hearing.is_none() || matches!(next, Cmd::Changed) || who(&now) != who(&last) {
                    hearing = desk.as_ref().and_then(|_| Hearing::new(&now.sessions, hearing.take()));
                }
                if now.is_news(&last, slider) {
                    last = now.clone();
                    post(now);
                }
            }
            next = match kept.take() {
                Some(c) => c,
                None => {
                    let got = loop {
                        // What belongs to an app is only kept while somebody turns.
                        turned = turned.filter(|t| t.1.elapsed() < KNOWN);
                        let wait = hearing.as_ref().and_then(Hearing::pause).or(turned.as_ref().map(|_| KNOWN));
                        match wait.map_or_else(|| rx.recv().map_err(|_| RecvTimeoutError::Disconnected), |t| rx.recv_timeout(t)) {
                            Ok(c) => break Some(c),
                            Err(RecvTimeoutError::Disconnected) => break None,
                            Err(RecvTimeoutError::Timeout) => {
                                if let Some(p) = hearing.as_mut().and_then(Hearing::look) {
                                    peaks(p);
                                }
                            }
                        }
                    };
                    let Some(c) = got else { break };
                    c
                }
            };
            // A dragged slider sends many values; only the latest matters.
            while let Ok(c) = rx.try_recv() {
                match (&next, &c) {
                    (_, Cmd::Turned) if !matches!(next, Cmd::Turn(..)) => {}
                    (n, Cmd::Refresh) if n.looks() => {}
                    (Cmd::Changed, Cmd::Changed) => {}
                    (Cmd::Turned, n) if !matches!(n, Cmd::Turn(..)) => next = c,
                    (Cmd::Refresh, n) if n.looks() => next = c,
                    (Cmd::Volume(_), Cmd::Volume(_)) => next = c,
                    (Cmd::Session(a, _), Cmd::Session(b, _)) if a == b => next = c,
                    (Cmd::Step(a), Cmd::Step(b)) => next = Cmd::Step(a + b),
                    (Cmd::Turn(a, m), Cmd::Turn(b, n)) if a == b => next = Cmd::Turn(b.clone(), m + n),
                    _ => {
                        kept = Some(c);
                        break;
                    }
                }
            }
        }
        let _ = e.UnregisterEndpointNotificationCallback(&on_device);
    });
    tx
}
/// Whether the output in use has to be opened: it is another one, or the same that has been away. Headphones that were pulled out and
/// put in again have the name they had, and so has everything after the sound service of Windows has started again. What was open
/// before is dead then: the volume would be 0 and no slider would do anything until somebody chooses another output.
fn anew(open: Option<(&str, bool)>, id: &str) -> bool {
    open.map_or(!id.is_empty(), |(was, answers)| was != id || !answers)
}
fn answers(v: &IAudioEndpointVolume) -> bool {
    unsafe { v.GetMasterVolumeLevelScalar() }.is_ok()
}
/// Do what is asked of the volume of an output, if that is what it is about.
unsafe fn turn(v: &IAudioEndpointVolume, c: &Cmd) {
    let set = |x: f32| {
        let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
        let _ = v.SetMute(x <= 0.001, std::ptr::null());
    };
    match c {
        Cmd::Volume(x) => set(*x),
        Cmd::Step(n) => set(((v.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0).round() + *n as f32) / 100.0),
        Cmd::ToggleMute => {
            let _ = v.SetMute(!v.GetMute().is_ok_and(|m| m.as_bool()), std::ptr::null());
        }
        _ => {}
    }
}
pub const BANDS: usize = 5;
static LISTENING: AtomicU32 = AtomicU32::new(0);

/// How often the music is looked at, and what is reported: two looks at once, or whoever hears of it wakes up twice as often
/// for the same picture.
pub const LOOK: Duration = Duration::from_millis(33);
pub type Levels = [[f32; BANDS]; 2];

/// Listen to what `app` plays and report how much each band moves. `app` is the name the player has in the media controls.
/// A tab has no program of its own: then it is the browser that started `by`, our copy at the other end of `tube`.
/// Nothing but that program is heard. If nobody knows which one it is, the bars lie flat.
/// Only the levels leave this function; the sound itself is thrown away.
pub fn listen(app: String, by: Option<u32>, post: Post<Levels>) {
    let me = LISTENING.fetch_add(1, Relaxed) + 1;
    crate::util::thread("levels", move || {
        let mut player = Player::new(app);
        player.browser = by.and_then(browser_of);
        let (mut flat, mut tries) = (true, 0);
        while LISTENING.load(Relaxed) == me {
            // It may have no sound open yet, or get another process; start over with whatever is there.
            tries = if capture(me, &player, &post, &mut flat).is_ok() { 0 } else { tries + 1 };
            if LISTENING.load(Relaxed) != me {
                break;
            }
            if !flat {
                post(Default::default());
                flat = true;
            }
            // One that nobody knows will hardly be known a moment later.
            std::thread::sleep(Duration::from_millis(if tries > 4 { 3000 } else { 500 }));
        }
    });
}
pub fn stop_listening() {
    LISTENING.fetch_add(1, Relaxed);
}

/// A player, as far as it is known: the name it has in the media controls, and the program that belongs to it.
struct Player {
    app: String,
    /// Where Windows would start it. Most names say nothing, like that of Firefox, but each has its entry in Start.
    target: String,
    /// It is a tab in this one: the first process of the browser, and its program.
    browser: Option<(u32, String)>,
}
/// The browser that has started `process`, and its program.
fn browser_of(process: u32) -> Option<(u32, String)> {
    starter(&parents(), process, |p| process_path(p).unwrap_or_default())
}
/// Browsers start it by way of a command line, which waits for its end.
fn starter(above: &HashMap<u32, u32>, process: u32, exe: impl Fn(u32) -> String) -> Option<(u32, String)> {
    let mut at = process;
    for _ in 0..4 {
        at = *above.get(&at).filter(|p| **p != 0)?;
        let exe = exe(at);
        if exe.is_empty() {
            return None;
        }
        if !crate::util::file_stem(&exe).eq_ignore_ascii_case("cmd") {
            return Some((at, exe));
        }
    }
    None
}
impl Player {
    fn new(app: String) -> Player {
        Player { target: crate::apps::program_of(&app), app, browser: None }
    }
    fn is(&self, exe: &str) -> bool {
        let (app, exe) = (self.app.to_lowercase(), exe.to_lowercase());
        let stem = std::path::Path::new(&exe).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        !exe.is_empty() && self.target.to_lowercase() == exe || stem.len() > 2 && app.contains(&stem)
    }
    /// Is that one of its sounds?
    fn has(&self, c: &IAudioSessionControl2, exe: &str) -> bool {
        self.is(exe) || unsafe { c.GetProcessId() }.is_ok_and(|p| crate::wins::process_aumid(p).is_some_and(|a| a.eq_ignore_ascii_case(&self.app)))
    }
    /// The process it plays from: the one that is heard, or else one that has a sound open.
    fn process(&self, e: &IMMDeviceEnumerator) -> Option<u32> {
        // A browser has its sound in a process of its own.
        let above = if self.browser.is_some() { parents() } else { HashMap::new() };
        let its = everywhere(e).into_iter().filter_map(|(_, (c, _, exe))| unsafe {
            let process = c.GetProcessId().ok()?;
            let has = match &self.browser {
                Some((first, its)) => exe.eq_ignore_ascii_case(its) && (process == *first || hear::under(&above, process, *first)),
                None => self.has(&c, &exe),
            };
            has.then(|| (c.GetState().is_ok_and(|s| s == AudioSessionStateActive), process))
        });
        its.max().map(|p| p.1)
    }
}

const N: usize = 1024;
/// The bars are drawn up to 10 kHz.
const RATE: u32 = 48_000;
fn capture(me: u32, player: &Player, post: &Post<Levels>, flat: &mut bool) -> Result<()> {
    let e = enumerator()?;
    let here = player.process(&e);
    let mut tap = Tap::with(here.ok_or(E_FAIL)?, RATE, 1)?;
    let mut ring = vec![0f32; N];
    let mut at = 0;
    let mut dance = Dance::default();
    // What came with two looks.
    let mut heard: Vec<f32> = vec![];
    while LISTENING.load(Relaxed) == me {
        // They are reported at once, so there is no need to wake up for the first of them: the sound waits.
        std::thread::sleep(LOOK * 2);
        if LISTENING.load(Relaxed) != me {
            break;
        }
        heard.clear();
        tap.read(|new| heard.extend_from_slice(new))?;
        let mut two = [None; 2];
        for (part, levels) in [&heard[..heard.len() / 2], &heard[heard.len() / 2..]].into_iter().zip(&mut two) {
            for s in part {
                ring[at] = *s;
                at = (at + 1) % N;
            }
            *levels = dance.step(if part.is_empty() { [SILENCE; BANDS] } else { bands(&ring, at, RATE as f32) });
        }
        // Nothing to hear for two seconds: is it playing somewhere else by now?
        if dance.quiet >= 60 && dance.quiet % 60 < 2 && player.process(&e) != here {
            break;
        }
        // Nothing more is to come after silence.
        let two = match two {
            [Some(a), b] => [a, b.unwrap_or(a)],
            [None, Some(b)] => [b, b],
            [None, None] => continue,
        };
        if LISTENING.load(Relaxed) == me {
            *flat = two[1] == [0.0; BANDS];
            post(two);
        }
    }
    Ok(())
}

const SILENCE: f32 = -120.0;
/// How far below its loudest moments a band can drop before its bar lies flat, in dB. Music as it is sold today stays
/// within a few dB, so measured against full scale the bars would hardly move.
const SPAN: f32 = 22.0;
/// Anything whose peaks are lower than this is shown as quiet, not blown up.
const FAINT: f32 = -38.0;

/// Turns loudness into the height of the bars.
struct Dance {
    /// The loudest each band has been lately.
    top: [f32; BANDS],
    out: [f32; BANDS],
    quiet: u32,
}
impl Default for Dance {
    fn default() -> Dance {
        Dance { top: [FAINT; BANDS], out: [0.0; BANDS], quiet: 0 }
    }
}
impl Dance {
    /// Called about 30 times a second. `None`: still flat, nothing new to show.
    fn step(&mut self, db: [f32; BANDS]) -> Option<[f32; BANDS]> {
        for (t, db) in self.top.iter_mut().zip(db) {
            // It takes some ten seconds to get used to a quieter song.
            *t = (*t - 0.1).max(db).max(FAINT);
        }
        let loudest = self.top.iter().copied().fold(FAINT, f32::max);
        for ((o, db), t) in self.out.iter_mut().zip(db).zip(self.top) {
            // Mostly against its own peaks, and a little against the loudest band, so that a deep voice still looks deep.
            let top = t * 0.8 + loudest * 0.2;
            let now = ((db - top) / SPAN + 1.0).clamp(0.0, 1.0);
            // Up at once, down gently.
            *o = if now > *o { *o + (now - *o) * 0.65 } else { *o * 0.7 + now * 0.3 };
        }
        if self.out.iter().all(|v| *v < 0.01) {
            self.out = [0.0; BANDS];
            self.quiet = self.quiet.saturating_add(1);
        } else {
            self.quiet = 0;
        }
        (self.quiet <= 1).then_some(self.out)
    }
}

/// Loudness of five bands in dB, from the last `N` samples.
fn bands(ring: &[f32], at: usize, rate: f32) -> [f32; BANDS] {
    let mut re: Vec<f32> = (0..N).map(|i| ring[(at + i) % N] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())).collect();
    let mut im = vec![0f32; N];
    fft(&mut re, &mut im);
    const EDGES: [f32; BANDS + 1] = [50.0, 160.0, 400.0, 1000.0, 3000.0, 10000.0];
    std::array::from_fn(|b| {
        let i = |hz: f32| ((hz * N as f32 / rate) as usize).clamp(1, N / 2 - 1);
        let (lo, hi) = (i(EDGES[b]), i(EDGES[b + 1]).max(i(EDGES[b]) + 1));
        let peak = (lo..hi).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) / (N as f32 / 4.0);
        // Music gets quieter towards the treble; lift it so that all bars dance.
        20.0 * (peak * (1.0 + b as f32 * 0.9)).max(1e-6).log10()
    })
}
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in s..s + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_output_that_has_been_away_is_opened_again() {
        assert!(anew(Some(("headphones", false)), "headphones"), "the same name, but nobody is there any more");
        assert!(anew(Some(("headphones", true)), "speakers") && anew(None, "speakers") && anew(Some(("speakers", true)), ""));
        assert!(!anew(Some(("speakers", true)), "speakers") && !anew(None, ""));
    }
    #[test]
    fn a_tone_lights_up_its_band() {
        for (hz, band) in [(90.0, 0), (250.0, 1), (700.0, 2), (2000.0, 3), (6000.0, 4)] {
            let ring: Vec<f32> = (0..N).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.5).collect();
            let b = bands(&ring, 0, 48000.0);
            let top = (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
            assert_eq!(top, band, "{hz} Hz: {b:?}");
        }
        assert!(bands(&vec![0.0; N], 0, 48000.0).iter().all(|db| *db < SILENCE + 1.0));
    }
    #[test]
    fn silence_settles_to_exact_zero_and_goes_idle() {
        let mut d = Dance { out: [0.8, 0.6, 0.9, 0.4, 0.5], ..Default::default() };
        let sent: Vec<_> = (0..40).filter_map(|_| d.step([SILENCE; BANDS])).collect();
        assert_eq!(sent.last().copied(), Some([0.0; BANDS]));
        assert_eq!(d.step([SILENCE; BANDS]), None);
    }
    #[test]
    fn the_bars_move_as_much_in_a_quiet_song_as_in_a_loud_one() {
        // A beat twice a second that falls by 12 dB in between, after the bars got used to a loud one.
        let swing = |level: f32| {
            let mut d = Dance { top: [0.0; BANDS], ..Default::default() };
            let heights: Vec<f32> = (0..900).filter_map(|i| d.step([level - (i % 15) as f32 * 0.8; BANDS])).skip(600).map(|v| v[0]).collect();
            heights.iter().copied().fold(0.0, f32::max) - heights.iter().copied().fold(1.0, f32::min)
        };
        let (loud, quiet) = (swing(-6.0), swing(-26.0));
        assert!(loud > 0.25 && (loud - quiet).abs() < 0.05, "{loud} {quiet}");
        // But a whisper stays a whisper.
        let mut d = Dance::default();
        let v = (0..90).filter_map(|_| d.step([-55.0; BANDS])).last().unwrap();
        assert!(v[0] < 0.3, "{v:?}");
    }
    #[test]
    fn a_fading_volume_is_news_only_where_it_can_be_seen() {
        let was = Sound { volume: 0.4, ..Default::default() };
        let at = |volume: f32| Sound { volume, ..Default::default() };
        assert!(!at(0.4004).is_news(&was, false) && at(0.4004).is_news(&was, true));
        assert!(at(0.406).is_news(&was, false) && at(0.394).is_news(&was, false));
        assert!(!was.is_news(&was, true) && Sound { muted: true, ..was.clone() }.is_news(&was, false));
        // Whoever goes by what was told last hears of every number on the way.
        let (mut told, mut said) = (was.clone(), vec![]);
        for n in 0..=5000 {
            let now = at(0.4 + n as f32 / 50_000.0);
            if now.is_news(&told, false) {
                said.push((now.volume * 100.0).round() as u32);
                told = now;
            }
        }
        said.dedup();
        assert_eq!(said, (41..=50).collect::<Vec<_>>());
    }
    /// What the thread of the sound does for one step, and what it did before. Only reads.
    #[test]
    #[ignore = "measures"]
    fn what_a_step_costs() {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let e = enumerator().unwrap();
            let v: IAudioEndpointVolume = e.GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let time = |name: &str, f: &dyn Fn()| {
                let t = Instant::now();
                (0..200).for_each(|_| f());
                println!("{name}: {:?}", t.elapsed() / 200);
            };
            time("the volume", &|| drop((v.GetMasterVolumeLevelScalar(), v.GetMute())));
            time("which output", &|| drop(e.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| d.GetId()).map(take)));
            time("the devices", &|| drop(devices(&e, eRender)));
        }
    }
    #[test]
    fn a_player_is_known_by_its_file_or_by_its_entry_in_start() {
        let known = |app: &str, target: &str, exe: &str| Player { app: app.into(), target: target.into(), browser: None }.is(exe);
        let (helium, firefox) = (r"C:\Users\me\Helium\Application\chrome.exe", r"C:\Program Files\Mozilla Firefox\firefox.exe");
        assert!(known("Helium.ABCDEFGHIJKLMNOPQRSTUVWXYZ", helium, &helium.to_uppercase()));
        assert!(known("308046B0AF4A39CB", firefox, firefox) && !known("308046B0AF4A39CB", firefox, helium));
        // Without an entry the name has to say it.
        assert!(known("Spotify.exe", "", r"C:\Apps\Spotify.exe") && known("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "", r"C:\Apps\Spotify.exe"));
        assert!(!known("Spotify.exe", "", r"C:\Apps\Discord.exe") && !known("308046B0AF4A39CB", "", firefox));
        assert!(!known("", "", "") && !known("x", "", "") && !known("", "", helium));
    }
    /// The levels in the mixer, of whatever plays now. Only read. `cargo test -p smooth-platform the_mixer_tells -- --ignored --nocapture`
    #[test]
    #[ignore = "reads how loud the programs are that play now"]
    fn the_mixer_tells_them_apart() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let to = start(std::sync::Arc::new(|_| {}), std::sync::Arc::new(|_| {}), std::sync::Arc::new(move |p| drop(tx.lock().unwrap().send(p))));
        to.send(Cmd::Watch(true)).unwrap();
        to.send(Cmd::Hear(true)).unwrap();
        std::thread::sleep(Duration::from_secs(20));
        to.send(Cmd::Watch(false)).unwrap();
        let mut top: HashMap<String, u8> = HashMap::new();
        for (exe, v) in rx.try_iter().flatten() {
            let t = top.entry(crate::util::file_stem(&exe)).or_default();
            *t = v.max(*t);
        }
        println!("of {}: {top:?}", smooth_core::line::LOUD);
        std::thread::sleep(Duration::from_millis(500));
        let ours = everywhere(&enumerator().unwrap())
            .iter()
            .filter(|c| unsafe { c.1 .0.GetProcessId().is_ok_and(|p| p == std::process::id()) && c.1 .0.GetState().is_ok_and(|s| s == AudioSessionStateActive) })
            .count();
        assert_eq!(ours, 0, "somebody still listens");
        assert!(top.iter().filter(|t| t.0.to_lowercase().starts_with("discord")).all(|t| *t.1 == 0));
    }
    #[test]
    fn a_tab_belongs_to_the_browser_that_started_us() {
        let above = HashMap::from([(5, 4), (4, 3), (3, 2), (2, 1), (8, 3), (9, 7)]);
        let exe = |p: u32| ["", "explorer.exe", "Spotify.exe", r"C:\b\chrome.exe", r"C:\Windows\CMD.exe", "ButterSmooth.exe"].get(p as usize).unwrap_or(&"").to_string();
        let browser = Some((3, r"C:\b\chrome.exe".to_string()));
        assert_eq!((starter(&above, 5, exe), starter(&above, 8, exe)), (browser.clone(), browser), "by way of a command line, or without");
        assert_eq!((starter(&above, 9, exe), starter(&above, 6, exe)), (None, None), "it is gone");
    }
    /// What moves the bars. `PLAYER` is its name in the media controls.
    #[test]
    #[ignore = "reads how loud a program is that plays now"]
    fn the_bars_hear_their_player() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        // `TAB`: the process of the copy the browser has started, for a tab.
        let by: Option<u32> = std::env::var("TAB").ok().and_then(|t| t.parse().ok());
        for app in std::env::var("PLAYER").unwrap_or_default().split(' ') {
            let mut player = Player::new(app.into());
            player.browser = by.and_then(browser_of);
            println!("{app}: {:?}, process {:?}", crate::util::file_stem(&player.target), player.process(&enumerator().unwrap()));
            let (tx, rx) = channel();
            let tx = std::sync::Mutex::new(tx);
            listen(
                app.into(),
                by,
                std::sync::Arc::new(move |l| {
                    let _ = tx.lock().unwrap().send(l);
                }),
            );
            std::thread::sleep(Duration::from_secs(3));
            stop_listening();
            println!("  the highest bar: {:.2}", rx.try_iter().flat_map(|l: Levels| l.into_iter().flatten()).fold(0.0, f32::max));
        }
    }
    /// Silence, from this very program, as long as it is held.
    fn silence() -> Result<(IAudioClient, IAudioRenderClient, ISimpleAudioVolume)> {
        unsafe {
            let d = enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
            let f = c.GetMixFormat()?;
            let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 2_000_000, 0, f, None);
            CoTaskMemFree(Some(f as _));
            r?;
            let (out, v): (IAudioRenderClient, ISimpleAudioVolume) = (c.GetService()?, c.GetService()?);
            v.SetMasterVolume(0.0, std::ptr::null())?;
            out.GetBuffer(1000)?;
            out.ReleaseBuffer(1000, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            c.Start()?;
            Ok((c, out, v))
        }
    }
    /// With the real sound of Windows, but only with a silent one of our own. `cargo test -p smooth-platform the_ears_hear -- --ignored --nocapture`
    #[test]
    #[ignore = "needs an output"]
    fn the_ears_hear_what_begins_and_ends() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let me = |exe: &str| std::env::current_exe().is_ok_and(|p| p.to_string_lossy().eq_ignore_ascii_case(exe));
        let (tx, rx) = channel();
        let other = tx.clone();
        let mut ears = Ears::new(me, move || _ = tx.send(true)).unwrap();
        let mut deaf = Ears::new(|_| false, move || _ = other.send(false)).unwrap();
        assert_eq!(ears.talking(), Some(vec![]));
        assert_eq!(deaf.talking(), Some(vec![]));
        assert_eq!(ears.talking(), None, "nothing has happened");
        // Until it says that much, and how long that took. Whatever else is heard of meanwhile is not ours.
        let mut until = |what: Option<bool>| {
            let since = Instant::now();
            loop {
                let ours = rx
                    .recv_timeout(Duration::from_secs(20).saturating_sub(since.elapsed()))
                    .unwrap_or_else(|_| panic!("waited for {what:?}, and its state is {:?}", ears.held.iter().flat_map(|d| &d.its).map(|c| unsafe { c.0.GetState() }).collect::<Vec<_>>()));
                if !ours {
                    assert_eq!(deaf.talking(), None, "a sound of somebody else");
                } else if let Some(all) = ears.talking() {
                    println!("{all:?} after {:?}", since.elapsed());
                    assert!(all.iter().all(|a| me(&a.0) && !a.1) && all.len() < 2);
                    if all.first().map(|a| a.2) == what {
                        return;
                    }
                }
            }
        };
        for _ in 0..3 {
            let (client, _render, _volume) = silence().unwrap();
            until(Some(true));
            unsafe { client.Stop() }.unwrap();
            until(Some(false));
            unsafe { client.Start() }.unwrap();
            until(Some(true));
            unsafe { client.Stop() }.unwrap();
            until(Some(false));
        }
    }
    /// With the real sound of Windows, but only with a silent one of our own. `cargo test -p smooth-platform only_our_own -- --ignored --nocapture`
    #[test]
    #[ignore = "needs an output"]
    fn only_our_own_sound_is_turned() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (c, _r, v) = silence().unwrap();
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let others = || everywhere(&enumerator().unwrap()).iter().filter(|c| c.1 .2 != exe).map(|c| (c.1 .2.clone(), loud(&c.1 .1))).collect::<Vec<_>>();
        let before = others();
        let ((tx, rx), (htx, hrx)) = (channel(), channel());
        let (tx, htx) = (std::sync::Mutex::new(tx), std::sync::Mutex::new(htx));
        let to = start(std::sync::Arc::new(move |s| drop(tx.lock().unwrap().send(s))), std::sync::Arc::new(move |h| drop(htx.lock().unwrap().send(h))), std::sync::Arc::new(|_| {}));
        let soon = Duration::from_secs(3);
        let turn = |own: Vec<(u32, String)>, by| {
            let t = Instant::now();
            to.send(Cmd::Turn(Who { app: "us".into(), own, others: vec![], ..Default::default() }, by)).unwrap();
            let h: Heard = hrx.recv_timeout(soon).unwrap();
            println!("by {by}: {:?} after {:?}", h.loud, t.elapsed());
            h.loud
        };
        let us = || vec![(std::process::id(), exe.clone())];
        // The silence we play stays silent however loud it is.
        assert_eq!(turn(us(), 0).unwrap().volume, 0.0);
        assert_eq!(turn(us(), 4), Some(Loud { volume: 0.04, muted: false }));
        assert_eq!(turn(us(), -2), Some(Loud { volume: 0.02, muted: false }));
        assert_eq!(turn(us(), -6), Some(Loud { volume: 0.0, muted: true }));
        assert_eq!(loud(&v), Loud { volume: 0.0, muted: true });
        assert_eq!(turn(vec![(4, r"C:\nobody.exe".into())], 4), None);
        // The list is told of what others do, without asking.
        to.send(Cmd::Watch(true)).unwrap();
        let seen = |want: Loud| {
            let end = Instant::now() + soon;
            while let Ok(s) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                if s.sessions.iter().any(|s| s.exe == exe && s.volume == want.volume && s.muted == want.muted && s.playing && s.on.len() == 1) {
                    return;
                }
            }
            panic!("never heard of {want:?}");
        };
        seen(Loud { volume: 0.0, muted: true });
        set(&v, Loud { volume: 0.25, muted: false });
        seen(Loud { volume: 0.25, muted: false });
        to.send(Cmd::Session(exe.clone(), 0.0)).unwrap();
        seen(Loud { volume: 0.0, muted: true });
        // As the player of the music it goes by its name there, and is left alone while it plays somewhere else.
        let name = std::path::Path::new(&exe).file_name().unwrap().to_string_lossy().into_owned();
        let music = |by, sounding| {
            to.send(Cmd::Turn(Who { app: "music".into(), player: Some(name.clone()), sounding, ..Default::default() }, by)).unwrap();
            let h: Heard = hrx.recv_timeout(soon).unwrap();
            assert_eq!(h.exes, [exe.as_str()]);
            (h.loud.unwrap(), h.playing)
        };
        let l = |volume| Loud { volume, muted: volume == 0.0 };
        assert_eq!((music(4, true), music(2, false)), ((l(0.04), true), (l(0.06), true)));
        unsafe { c.Stop() }.unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!((music(4, true), music(-6, false)), ((l(0.06), false), (l(0.0), false)));
        assert_eq!(others(), before, "nobody else noticed");
    }
}
