//! What is paired or plugged in without a wire, and what it has left.
//!
//! What Windows tells, what a device tells by the standard battery usage of HID, and, for Logitech alone, what it
//! answers in Logitech's own protocol (see `logitech`), and what one headset dongle answers (see `scape`). Nothing is ever written into a device. Nothing is asked over and over either: Windows says when
//! something changes, and a look every few minutes is taken only while there is a battery to watch. Only while a device was told to
//! connect or to let go is it looked at every second, and for no longer than `PATIENCE`: the drivers do not say how it went.
//!
//! Reading Bluetooth and HID batteries after fursonek/smooth#690, by Aprovei.
use crate::wire::{Family, Hub, Port};
use crate::{headset, logitech, scape, Post};
use smooth_core::links::{address, Way};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::{IReference, IReferenceArray, TypedEventHandler};
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Input::XboxController::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    Mouse,
    Keyboard,
    Headset,
    Speaker,
    Gamepad,
    Phone,
    #[default]
    Other,
}

/// An Xbox controller on its own wireless adapter only knows four steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rough {
    Empty,
    Low,
    Medium,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Percent(u8),
    Rough(Rough),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    /// The same for as long as it is the same thing.
    pub id: String,
    /// Empty for a controller that has no name: see `Kind::Gamepad`.
    pub name: String,
    pub kind: Kind,
    /// Paired over Bluetooth, and listed also while away. Anything else is listed only while it tells its battery.
    pub bluetooth: bool,
    pub connected: bool,
    pub charging: bool,
    pub battery: Option<Level>,
    /// Running low, and not yet said.
    pub warn: bool,
    /// What can be done about its connection from here, and its address if it has one of the classic kind.
    pub way: Way,
    pub address: Option<u64>,
    /// It was told to connect, or to let go, and has not done it yet; or has not done it at all.
    pub going: Option<bool>,
    pub failed: Option<bool>,
}

/// Low enough to be worth a word.
pub const LOW: u8 = 15;
/// So far up again that running low is news once more.
const AGAIN: u8 = 30;

impl Device {
    pub fn low(&self) -> bool {
        self.connected
            && !self.charging
            && match self.battery {
                Some(Level::Percent(p)) => p <= LOW,
                Some(Level::Rough(r)) => matches!(r, Rough::Empty | Rough::Low),
                None => false,
            }
    }
    fn filled_up(&self) -> bool {
        self.connected
            && (self.charging
                || match self.battery {
                    Some(Level::Percent(p)) => p >= AGAIN,
                    Some(Level::Rough(r)) => matches!(r, Rough::Medium | Rough::Full),
                    None => false,
                })
    }
}

/// Once per discharge: what has been said stays said, through being switched off and through a restart, until it
/// has been charged again.
fn mark(list: &mut [Device], told: &mut HashSet<String>) {
    for d in list {
        if d.filled_up() {
            told.remove(&d.id);
        }
        d.warn = d.low() && !told.contains(&d.id);
    }
}

/// So long a device may take to connect or to let go. Headphones that are far away need some seconds to be given up.
const PATIENCE: Duration = Duration::from_secs(15);

/// Something a device was told to do.
struct Try {
    on: bool,
    /// Until then it may still do it. `None`: it has not.
    until: Option<Instant>,
}
/// See how each of them went: done, still at it, or given up.
fn settle(list: &mut [Device], tries: &mut HashMap<String, Try>, now: Instant) {
    // Done, gone, or it has come by itself since.
    tries.retain(|id, t| list.iter().any(|d| d.id == *id && d.connected != t.on));
    for t in tries.values_mut() {
        t.until.take_if(|u| *u <= now);
    }
    for d in list {
        let t = tries.get(&d.id);
        d.going = t.filter(|t| t.until.is_some()).map(|t| t.on);
        d.failed = t.filter(|t| t.until.is_none()).map(|t| t.on);
    }
}
/// The device by the number that Windows has for all that belongs to it.
fn container_of(id: &str) -> Option<u128> {
    u128::from_str_radix(id.strip_prefix("bt:").filter(|x| x.len() == 32)?, 16).ok()
}
/// The driver may keep us waiting, so this is on a thread of its own.
fn tell(tx: &Sender<Cmd>, d: &Device, on: bool) {
    let (tx, id, way, address) = (tx.clone(), d.id.clone(), d.way, d.address);
    crate::util::thread("bluetooth asked", move || {
        let taken = match way {
            Way::Sound => container_of(&id).is_some_and(|c| headset::ask(c, on)),
            Way::Cut => !on && address.is_some_and(headset::cut),
            Way::None => false,
        };
        let _ = tx.send(Cmd::Answered(id, on, taken));
    });
}

/// What is there first, and each group by name.
fn order(list: &mut [Device]) {
    list.sort_by_cached_key(|d| (!d.connected, !d.bluetooth, d.name.to_lowercase(), d.id.clone()));
}

#[derive(Clone, Debug)]
pub enum Cmd {
    /// Somebody is looking.
    Look,
    /// The words about these have been shown.
    Told(Vec<String>),
    /// Windows says something is not as it was. `true`: something was plugged in or out.
    Changed(bool),
    /// A receiver or a dongle that is asked directly has something new.
    Heard,
    /// The time has come to look again.
    Again,
    /// Connect a paired device, or let it go.
    Link(String, bool),
    /// Whether anybody took that request.
    Answered(String, bool, bool),
}

/// How long between two looks while there is a battery to watch.
const AGAIN_AFTER: Duration = Duration::from_secs(300);

pub fn start(post: Post<Vec<Device>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    if crate::util::testing() {
        // The mouse of whoever sits here has nothing to do with a test, and what the bar says of its battery moves everything in it.
        return tx;
    }
    let own = tx.clone();
    crate::util::thread("devices", move || {
        let file = crate::util::data_dir().join("battery-told.txt");
        let mut told: HashSet<String> = std::fs::read_to_string(&file).unwrap_or_default().lines().map(str::to_string).collect();
        let watchers = watch(&own);
        let tx = own.clone();
        let mut hub = Hub::new(move || {
            let _ = tx.send(Cmd::Heard);
        });
        let mut hid: Option<Vec<Gauge>> = None;
        let mut list: Vec<Device> = vec![];
        let mut tries: HashMap<String, Try> = HashMap::new();
        let mut posted = false;
        let mut cmd = Cmd::Look;
        loop {
            let mut look = false;
            let before = told.clone();
            // A device that connects says many things at once.
            if matches!(cmd, Cmd::Changed(_)) {
                std::thread::sleep(Duration::from_millis(1200));
            }
            for c in std::iter::once(cmd).chain(rx.try_iter()) {
                match c {
                    Cmd::Look => {
                        look = true;
                        // What went wrong before is no news to whoever comes back.
                        tries.retain(|_, t| t.until.is_some());
                        hub.refresh();
                    }
                    Cmd::Again => {
                        look = true;
                        if tries.values().all(|t| t.until.is_none()) {
                            hub.refresh();
                        }
                    }
                    Cmd::Link(id, on) => {
                        if let Some(d) = list.iter().find(|d| d.id == id && d.way.offer(d.connected) == Some(on)) {
                            tell(&own, d, on);
                            tries.insert(id, Try { on, until: Some(Instant::now() + PATIENCE) });
                        }
                    }
                    Cmd::Answered(id, on, taken) => {
                        if let Some(t) = tries.get_mut(&id).filter(|t| t.on == on && !taken) {
                            t.until = None;
                        }
                    }
                    Cmd::Heard => look = true,
                    Cmd::Changed(plugged) => {
                        look = true;
                        if plugged {
                            hid = None;
                        }
                    }
                    Cmd::Told(ids) => told.extend(ids),
                }
            }
            let gauges = hid.get_or_insert_with(|| {
                let (gauges, ports) = plugged();
                hub.plugged(ports);
                gauges
            });
            let mut now = if look { read(gauges, hub.devices()) } else { list.clone() };
            mark(&mut now, &mut told);
            settle(&mut now, &mut tries, Instant::now());
            if told != before {
                let mut lines: Vec<_> = told.iter().map(String::as_str).collect();
                lines.sort_unstable();
                let _ = std::fs::write(&file, lines.join("\n"));
            }
            if !posted || now != list {
                posted = true;
                list = now;
                post(list.clone());
            }
            let watched = !gauges.is_empty() || !hub.is_empty() || list.iter().any(|d| d.connected && d.battery.is_some());
            let next = if tries.values().any(|t| t.until.is_some()) {
                rx.recv_timeout(Duration::from_secs(1))
            } else if watched {
                rx.recv_timeout(AGAIN_AFTER)
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            cmd = match next {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => Cmd::Again,
                Err(RecvTimeoutError::Disconnected) => break,
            };
        }
        for w in watchers {
            let _ = w.Stop();
        }
    });
    tx
}

const CONNECTED: &HSTRING = h!("System.Devices.Aep.IsConnected");
const AEP_CONTAINER: &HSTRING = h!("System.Devices.Aep.ContainerId");
const CATEGORY: &HSTRING = h!("System.Devices.Aep.Category");
const CONTAINER: &HSTRING = h!("System.Devices.ContainerId");
const BATTERY: &HSTRING = h!("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
/// The driver's side of a Bluetooth device, where Windows notes what is left.
const BLUETOOTH_NODES: &HSTRING = h!("System.Devices.DeviceInstanceId:~<\"BTH\"");
const HID_INTERFACES: &HSTRING = h!("System.Devices.InterfaceClassGuid:=\"{4D1E55B2-F16F-11CF-88CB-001111000030}\" AND System.Devices.InterfaceEnabled:=System.StructuredQueryType.Boolean#True");

fn wanted(names: &[&HSTRING]) -> windows_collections::IIterable<HSTRING> {
    names.iter().map(|n| (*n).clone()).collect::<Vec<_>>().into()
}

/// Ask Windows to say when something changes. None of this looks around by radio.
fn watch(tx: &Sender<Cmd>) -> Vec<DeviceWatcher> {
    let mut out = vec![];
    let mut add = |w: Result<DeviceWatcher>, plugged: bool| {
        let Ok(w) = w else { return };
        let say = |tx: Sender<Cmd>| {
            move || {
                let _ = tx.send(Cmd::Changed(plugged));
            }
        };
        let (a, u, r) = (say(tx.clone()), say(tx.clone()), say(tx.clone()));
        // Windows wants all three before it says anything.
        let _ = w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, _| {
            a();
            Ok(())
        }));
        let _ = w.Updated(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, _| {
            u();
            Ok(())
        }));
        let _ = w.Removed(&TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, _| {
            r();
            Ok(())
        }));
        if w.Start().is_ok() {
            out.push(w);
        }
    };
    for selector in [BluetoothDevice::GetDeviceSelectorFromPairingState(true), BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)] {
        add(selector.and_then(|s| DeviceInformation::CreateWatcherAqsFilterAndAdditionalProperties(&s, &wanted(&[CONNECTED]))), false);
    }
    add(DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(BLUETOOTH_NODES, &wanted(&[BATTERY]), DeviceInformationKind::Device), false);
    add(DeviceInformation::CreateWatcherAqsFilter(HID_INTERFACES), true);
    out
}

fn property<T: RuntimeType + 'static>(d: &DeviceInformation, key: &HSTRING) -> Option<T> {
    d.Properties().ok()?.Lookup(key).ok()?.cast::<IReference<T>>().ok()?.Value().ok()
}

fn categories(d: &DeviceInformation) -> Vec<String> {
    let read = || -> Result<Vec<String>> {
        let all = d.Properties()?.Lookup(CATEGORY)?.cast::<IReferenceArray<HSTRING>>()?.Value()?;
        Ok(all.iter().map(|s| s.to_string()).collect())
    };
    read().unwrap_or_default()
}

/// What Windows files it under, and failing that what its name gives away.
pub fn kind_of(categories: &[String], name: &str) -> Kind {
    let (c, n) = (categories.join(" ").to_lowercase(), name.to_lowercase());
    let any = |of: &str, words: &[&str]| words.iter().any(|w| of.contains(w));
    for text in [&c, &n] {
        if any(text, &["mouse", "souris", "mice"]) {
            return Kind::Mouse;
        } else if any(text, &["keyboard", "clavier", "keys"]) {
            return Kind::Keyboard;
        } else if any(text, &["gaming", "gamepad", "controller", "manette", "dualsense", "dualshock", "joy-con"]) {
            return Kind::Gamepad;
        } else if any(text, &["headphone", "headset", "earbud", "casque", "airpods", "buds", "wh-1000", "wf-1000"]) {
            return Kind::Headset;
        } else if any(text, &["speaker", "audio", "soundbar", "enceinte"]) {
            return Kind::Speaker;
        } else if any(text, &["phone", "iphone", "pixel", "galaxy"]) {
            return Kind::Phone;
        }
    }
    Kind::Other
}

fn paired() -> Vec<(Option<GUID>, Device)> {
    let ask = |classic: bool, selector: Result<HSTRING>| -> Result<Vec<(Option<GUID>, Device)>> {
        let all = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector?, &wanted(&[CONNECTED, AEP_CONTAINER, CATEGORY]))?.join()?;
        Ok(all
            .into_iter()
            .filter_map(|d| {
                let name = d.Name().ok()?.to_string();
                let container = property::<GUID>(&d, AEP_CONTAINER);
                let id = container.map_or_else(|| format!("bt:{name}"), |g| format!("bt:{:032x}", g.to_u128()));
                let kind = kind_of(&categories(&d), &name);
                let connected = property::<bool>(&d, CONNECTED).unwrap_or(false);
                let address = d.Id().ok().filter(|_| classic).and_then(|i| address(&i.to_string()));
                let way = if address.is_some() && kind == Kind::Gamepad { Way::Cut } else { Way::None };
                (!name.is_empty()).then_some((container, Device { id, name, kind, bluetooth: true, connected, way, address, ..Default::default() }))
            })
            .collect())
    };
    let mut out = ask(true, BluetoothDevice::GetDeviceSelectorFromPairingState(true)).unwrap_or_default();
    // Many speak both ways, and are listed once for each.
    for (c, d) in ask(false, BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)).unwrap_or_default() {
        match out.iter_mut().find(|(at, o)| (c.is_some() && *at == c) || o.name == d.name) {
            Some((_, o)) => {
                o.connected |= d.connected;
                if o.kind == Kind::Other {
                    o.kind = d.kind;
                }
            }
            None => out.push((c, d)),
        }
    }
    if out.iter().any(|(c, d)| c.is_some() && d.kind != Kind::Phone) {
        let sounds = headset::sounds();
        for (c, d) in &mut out {
            hears(d, c.and_then(|c| sounds.get(&c.to_u128())).copied());
        }
    }
    out
}
/// `open`: it has an output or a microphone, and whether one of them is there right now. Headphones can keep a link for their battery
/// or their app after the sound has gone; what counts for whoever wants to listen is the sound. A phone is a player for this
/// computer, which is something else.
fn hears(d: &mut Device, open: Option<bool>) {
    if let (Some(open), true) = (open, d.kind != Kind::Phone) {
        (d.connected, d.way) = (open, Way::Sound);
    }
}

/// What Windows has noted about Bluetooth devices, by the thing they are part of. Kept also for one that is away.
fn noted() -> HashMap<u128, u8> {
    let read = || -> Result<HashMap<u128, u8>> {
        let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(BLUETOOTH_NODES, &wanted(&[BATTERY, CONTAINER]), DeviceInformationKind::Device)?.join()?;
        Ok(all.into_iter().filter_map(|d| Some((property::<GUID>(&d, CONTAINER)?.to_u128(), property::<u8>(&d, BATTERY)?.min(100)))).collect())
    };
    read().unwrap_or_default()
}

/// A HID collection that has the standard battery usage.
struct Gauge {
    path: HSTRING,
    container: u128,
    name: String,
    kind: Kind,
}

/// The computer itself, whose battery is shown elsewhere.
const COMPUTER: u128 = 0x00000000_0000_0000_ffff_ffffffffffff;

struct Hid(HANDLE, PHIDP_PREPARSED_DATA);
impl Hid {
    /// Without asking to read or write what it sends: a mouse or a keyboard would not allow that anyway.
    fn open(path: &HSTRING) -> Option<Hid> {
        unsafe {
            let h = CreateFileW(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
            let mut data = PHIDP_PREPARSED_DATA::default();
            if !HidD_GetPreparsedData(h, &mut data) {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Hid(h, data))
        }
    }
    /// The battery among the values of one kind of report, and how long such a report is.
    fn gauge(&self, kind: HIDP_REPORT_TYPE) -> Option<(HIDP_VALUE_CAPS, usize)> {
        unsafe {
            let mut all = HIDP_CAPS::default();
            HidP_GetCaps(self.1, &mut all).ok().ok()?;
            let (mut n, len) = match kind {
                k if k == HidP_Feature => (all.NumberFeatureValueCaps, all.FeatureReportByteLength),
                _ => (all.NumberInputValueCaps, all.InputReportByteLength),
            };
            if n == 0 || len == 0 {
                return None;
            }
            let mut caps = vec![HIDP_VALUE_CAPS::default(); n as usize];
            HidP_GetValueCaps(kind, caps.as_mut_ptr(), &mut n, self.1).ok().ok()?;
            caps.truncate(n as usize);
            // "Battery strength" of the generic device controls, or what is left of the battery system page.
            let battery = |v: &HIDP_VALUE_CAPS| matches!((v.UsagePage, usage(v)), (0x06, 0x20) | (0x85, 0x65));
            caps.into_iter().find(battery).map(|v| (v, len as usize))
        }
    }
    /// What is left, and whether it is charging.
    fn level(&self) -> Option<(u8, bool)> {
        for kind in [HidP_Feature, HidP_Input] {
            let Some((v, len)) = self.gauge(kind) else { continue };
            let mut report = vec![0u8; len];
            report[0] = v.ReportID;
            unsafe {
                let got = match kind {
                    k if k == HidP_Feature => HidD_GetFeature(self.0, report.as_mut_ptr().cast(), len as u32),
                    _ => HidD_GetInputReport(self.0, report.as_mut_ptr().cast(), len as u32),
                };
                let mut value = 0;
                if !got || HidP_GetUsageValue(kind, v.UsagePage, Some(v.LinkCollection), usage(&v), &mut value, self.1, &report).is_err() {
                    continue;
                }
                let mut on = 0;
                let charging = HidP_GetUsageValue(kind, 0x85, None, 0x44, &mut on, self.1, &report).is_ok() && on != 0;
                // Nothing left and not on charge is what a receiver says whose mouse is off.
                if let Some(p) = scale(value, v.LogicalMin, v.LogicalMax).filter(|p| *p > 0 || charging) {
                    return Some((p, charging));
                }
            }
        }
        None
    }
}
impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = HidD_FreePreparsedData(self.1);
            let _ = CloseHandle(self.0);
        }
    }
}

fn usage(v: &HIDP_VALUE_CAPS) -> u16 {
    unsafe {
        if v.IsRange {
            v.Anonymous.Range.UsageMin
        } else {
            v.Anonymous.NotRange.Usage
        }
    }
}

/// Into a hundred, from whatever the device counts in. `None` for a value out of its own range.
fn scale(value: u32, min: i32, max: i32) -> Option<u8> {
    if max <= min {
        return (value <= 100).then_some(value as u8);
    }
    let (value, min, max) = (value as i64, min as i64, max as i64);
    (min..=max).contains(&value).then(|| (((value - min) * 100 + (max - min) / 2) / (max - min)) as u8)
}

/// The name of the whole thing, as the Settings of Windows show it.
fn container_name(container: u128) -> Option<String> {
    let id = HSTRING::from(format!("{{{:?}}}", GUID::from_u128(container)));
    let found = DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(&id, &wanted(&[]), DeviceInformationKind::DeviceContainer).and_then(|a| a.join()).ok()?;
    let name = found.Name().ok()?.to_string();
    (!name.is_empty()).then_some(name)
}

/// Everything plugged in that has a battery to tell of, and the receivers and dongles that are asked directly. Looked for again only when
/// something is plugged in or out.
fn plugged() -> (Vec<Gauge>, Vec<Port>) {
    let mut ports: BTreeMap<u128, Port> = BTreeMap::new();
    let mut found = || -> Result<Vec<Gauge>> {
        let all = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(HID_INTERFACES, &wanted(&[CONTAINER]))?.join()?;
        Ok(all
            .into_iter()
            .filter_map(|d| {
                let path = d.Id().ok()?;
                let container = property::<GUID>(&d, CONTAINER)?.to_u128();
                let hid = Hid::open(&path)?;
                let mut caps = HIDP_CAPS::default();
                unsafe { HidP_GetCaps(hid.1, &mut caps).ok().ok()? };
                // Collections of the makers that are asked directly. Over Bluetooth Windows tells the battery itself.
                let mut maker = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
                if matches!(caps.UsagePage, 0xFF00 | 0xFF43) && unsafe { HidD_GetAttributes(hid.0, &mut maker) } {
                    let port = |family| Port { family, short: None, long: None };
                    let (input, output) = (caps.InputReportByteLength, caps.OutputReportByteLength);
                    if maker.VendorID == logitech::VENDOR && !path.to_string().to_lowercase().contains("{0000") {
                        match output {
                            7 => ports.entry(container).or_insert_with(|| port(Family::Logitech)).short = Some(path),
                            20 => ports.entry(container).or_insert_with(|| port(Family::Logitech)).long = Some(path),
                            _ => {}
                        }
                        return None;
                    }
                    if scape::is_dongle(maker.VendorID, maker.ProductID, caps.UsagePage, caps.Usage, input, output) {
                        ports.entry(container).or_insert_with(|| port(Family::Scape)).long = Some(path);
                        return None;
                    }
                }
                // A pen or a finger on the screen, and an uninterruptible power supply, are something else.
                if container == COMPUTER || matches!(caps.UsagePage, 0x0D | 0x84 | 0x85) || (hid.gauge(HidP_Feature).is_none() && hid.gauge(HidP_Input).is_none()) {
                    return None;
                }
                let name = container_name(container).or_else(|| d.Name().ok().map(|n| n.to_string()))?;
                let kind = match (caps.UsagePage, caps.Usage) {
                    (0x01, 0x02) => Kind::Mouse,
                    (0x01, 0x06) => Kind::Keyboard,
                    (0x01, 0x04 | 0x05) => Kind::Gamepad,
                    _ => kind_of(&[], &name),
                };
                Some(Gauge { path, container, name, kind })
            })
            .collect())
    };
    let gauges = found().unwrap_or_default();
    (gauges, ports.into_values().collect())
}

/// Controllers on a wireless adapter of their own. Windows gives them no name.
fn controllers() -> Vec<Device> {
    (0..4u32)
        .filter_map(|i| {
            let mut b = XINPUT_BATTERY_INFORMATION::default();
            if unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) } != 0 || matches!(b.BatteryType, BATTERY_TYPE_DISCONNECTED | BATTERY_TYPE_WIRED | BATTERY_TYPE_UNKNOWN) {
                return None;
            }
            let level = match b.BatteryLevel {
                BATTERY_LEVEL_EMPTY => Rough::Empty,
                BATTERY_LEVEL_LOW => Rough::Low,
                BATTERY_LEVEL_MEDIUM => Rough::Medium,
                _ => Rough::Full,
            };
            Some(Device { id: format!("xinput:{i}"), kind: Kind::Gamepad, connected: true, battery: Some(Level::Rough(level)), ..Default::default() })
        })
        .collect()
}

fn read(gauges: &[Gauge], logitech: Vec<Device>) -> Vec<Device> {
    let mut noted = noted();
    let mut out = vec![];
    let mut taken = HashSet::new();
    for (container, mut d) in paired() {
        if let Some(c) = container.map(|c| c.to_u128()) {
            taken.insert(c);
            d.battery = noted.remove(&c).filter(|_| d.connected).map(Level::Percent);
        }
        out.push((container.map(|c| c.to_u128()), d));
    }
    // One row for each thing, however many collections it has.
    let mut others = BTreeMap::new();
    for g in gauges {
        let Some((percent, charging)) = Hid::open(&g.path).and_then(|h| h.level()) else { continue };
        if let Some((_, d)) = out.iter_mut().find(|(c, _)| *c == Some(g.container)) {
            // Over Bluetooth, and Windows has not noted anything itself.
            if d.connected && d.battery.is_none() {
                (d.battery, d.charging) = (Some(Level::Percent(percent)), charging);
            }
        } else if !taken.contains(&g.container) {
            others.entry(g.container).or_insert_with(|| Device {
                id: format!("hid:{:032x}", g.container),
                name: g.name.clone(),
                kind: g.kind,
                connected: true,
                charging,
                battery: Some(Level::Percent(percent)),
                ..Default::default()
            });
        }
    }
    let mut out: Vec<Device> = out.into_iter().map(|o| o.1).chain(others.into_values()).collect();
    add(&mut out, logitech);
    // A controller that is already there by Bluetooth is one of these too, and cannot be told apart.
    if !out.iter().any(|d| d.connected && d.kind == Kind::Gamepad && d.battery.is_some()) {
        out.extend(controllers());
    }
    order(&mut out);
    out
}

/// One row for each thing: on its cable a mouse is also still known to its receiver, where it seems away.
fn add(out: &mut Vec<Device>, mut more: Vec<Device>) {
    more.sort_by_key(|d| !d.connected);
    for d in more {
        if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&d.name)) {
            out.push(d);
        }
    }
}

/// Everything Windows and HID tell, read once: for the probe.
pub fn now() -> Vec<Device> {
    read(&plugged().0, vec![])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, percent: u8) -> Device {
        Device { id: id.into(), name: id.into(), connected: true, battery: Some(Level::Percent(percent)), ..Default::default() }
    }

    #[test]
    fn running_low_is_said_once_until_it_has_been_charged() {
        let mut told = HashSet::new();
        let mut list = vec![device("mouse", 12)];
        mark(&mut list, &mut told);
        assert!(list[0].warn);
        told.insert("mouse".to_string());
        for (percent, connected) in [(9, true), (9, false), (14, true), (20, true), (10, true)] {
            (list[0].battery, list[0].connected) = (Some(Level::Percent(percent)), connected);
            mark(&mut list, &mut told);
            assert!(!list[0].warn, "{percent} {connected}");
        }
        (list[0].battery, list[0].charging) = (Some(Level::Percent(11)), true);
        mark(&mut list, &mut told);
        assert!(!list[0].warn && told.is_empty());
        list[0].charging = false;
        mark(&mut list, &mut told);
        assert!(list[0].warn);
    }

    #[test]
    fn nothing_is_said_of_what_is_away_or_tells_nothing() {
        let mut list = vec![Device { connected: false, ..device("a", 3) }, Device { battery: None, ..device("b", 0) }, Device { battery: Some(Level::Rough(Rough::Medium)), ..device("c", 0) }];
        mark(&mut list, &mut HashSet::new());
        assert!(list.iter().all(|d| !d.warn));
    }

    #[test]
    fn a_value_is_read_in_the_range_of_the_device() {
        assert_eq!((scale(50, 0, 100), scale(255, 0, 255), scale(128, 0, 255), scale(3, 0, 4)), (Some(50), Some(100), Some(50), Some(75)));
        assert_eq!((scale(200, 0, 100), scale(73, 0, 0), scale(400, 0, 0)), (None, Some(73), None));
    }

    #[test]
    fn what_windows_files_it_under_goes_before_its_name() {
        let is = |c: &str, n: &str| kind_of(&[c.to_string()], n);
        assert_eq!(is("Input.Mouse", "MX Keys"), Kind::Mouse);
        assert_eq!(is("Audio.Headphone", "WH-1000XM5"), Kind::Headset);
        assert_eq!(is("", "Xbox Wireless Controller"), Kind::Gamepad);
        assert_eq!(is("", "MX Keys Mini"), Kind::Keyboard);
        assert_eq!(is("", "JBL Flip"), Kind::Other);
    }

    #[test]
    fn what_a_device_was_told_is_followed_until_it_is_done_or_given_up() {
        let start = Instant::now();
        let mut list = vec![Device { connected: false, ..device("a", 50) }, device("b", 50)];
        let mut tries: HashMap<String, Try> = [("a", true), ("b", false), ("gone", true)].map(|(id, on)| (id.to_string(), Try { on, until: Some(start + PATIENCE) })).into();
        settle(&mut list, &mut tries, start);
        assert_eq!((list[0].going, list[1].going, tries.len()), (Some(true), Some(false), 2));
        list[1].connected = false;
        settle(&mut list, &mut tries, start + Duration::from_secs(1));
        assert_eq!((list[0].going, list[1].going, list[1].failed), (Some(true), None, None));
        settle(&mut list, &mut tries, start + PATIENCE);
        assert_eq!((list[0].going, list[0].failed), (None, Some(true)));
        // Somebody switched it on after all.
        list[0].connected = true;
        settle(&mut list, &mut tries, start + PATIENCE * 2);
        assert!(list[0].failed.is_none() && tries.is_empty());
    }

    #[test]
    fn headphones_are_there_when_they_can_be_heard() {
        let mut d = Device { kind: Kind::Headset, ..device("a", 50) };
        hears(&mut d, Some(false));
        assert!(!d.connected && d.way.offer(d.connected) == Some(true));
        hears(&mut d, Some(true));
        assert!(d.connected && d.way.offer(d.connected) == Some(false));
        let mut phone = Device { kind: Kind::Phone, ..device("b", 50) };
        hears(&mut phone, Some(false));
        assert!(phone.connected && phone.way == Way::None);
        assert_eq!((container_of(&format!("bt:{:032x}", 7)), container_of("bt:WH-1000XM5"), container_of("hid:7")), (Some(7), None, None));
    }

    #[test]
    fn what_is_there_comes_first() {
        let mut list = vec![Device { connected: false, bluetooth: true, ..device("a", 1) }, device("z", 1), Device { bluetooth: true, ..device("m", 1) }];
        order(&mut list);
        assert_eq!(list.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["m", "z", "a"]);
    }
}
