// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Batteries of Logitech mice, keyboards and headsets that speak HID++ 2.0, on their receiver or on a cable.
//!
//! Only questions that read are ever asked: nothing is set, paired or written into a device. The handles are shared,
//! so Logitech's own software and games go on as before, and what is answered to them is left to them. The mouse
//! itself, the one that moves the pointer, is another interface and is never opened.
//!
//! A device that sleeps is not woken: its receiver answers for it that it is not there.
//!
//! Written from Logitech's "HID++ 2.0 specification draft" of 2012-06-04
//! (lekensteyn.nl/files/logitech/logitech_hidpp_2.0_specification_draft_2012-06-04.pdf) and the descriptions of the
//! features at openlogi.org/hidpp/features.
use crate::devices::{Device, Kind, Level, Rough};
use crate::wire::{Talk, Wire, REMEMBERED};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

pub const VENDOR: u16 = 0x046D;

const SHORT: u8 = 0x10;
const LONG: u8 = 0x11;
/// Says whose answer is whose. Zero is what a device says of its own accord. By the process, so that two programs
/// asking the same receiver at once do not take each other's answers.
fn ours() -> u8 {
    8 + (std::process::id() % 8) as u8
}

const ROOT: u8 = 0x00;
const NAME: u16 = 0x0005;
const UNIFIED: u16 = 0x1004;
const STATUS: u16 = 0x1000;
const VOLTAGE: u16 = 0x1001;

/// The places a receiver has, and the one a device on its own answers to.
const PLACES: [u8; 7] = [1, 2, 3, 4, 5, 6, 0xFF];

const ANSWER: Duration = Duration::from_millis(500);

/// One report that came in.
#[derive(Debug, PartialEq)]
enum Heard<'a> {
    /// The answer to a question, ours or another program's.
    Answer { place: u8, feature: u8, call: u8, data: &'a [u8] },
    /// The question could not be answered. `away`: the receiver says the device is not there.
    Refused { place: u8, feature: u8, call: u8, away: bool },
    /// Said by the device without being asked.
    Event { place: u8, feature: u8, data: &'a [u8] },
    /// The receiver saying a device has come or gone.
    Link { place: u8, up: bool },
}

fn hear(r: &[u8]) -> Option<Heard<'_>> {
    let long = match *r.first()? {
        SHORT if r.len() >= 7 => false,
        LONG if r.len() >= 20 => true,
        _ => return None,
    };
    let (place, feature, call) = (r[1], r[2], r[3]);
    let data = &r[4..if long { 20 } else { 7 }];
    Some(match feature {
        // The old protocol of the receivers: an error names the question it is about one byte further on.
        0x8F if !long => Heard::Refused { place, feature: call, call: r[4], away: matches!(r[5], 0x04 | 0x08 | 0x09) },
        0xFF => Heard::Refused { place, feature: call, call: r[4], away: false },
        0x41 if !long => Heard::Link { place, up: r[4] & 0x40 == 0 },
        _ if call & 0x0F == 0 => Heard::Event { place, feature, data },
        _ => Heard::Answer { place, feature, call, data },
    })
}

/// The bytes of a question. Short where the device takes short ones.
fn question(short: bool, place: u8, feature: u8, function: u8, params: [u8; 3]) -> Vec<u8> {
    let mut q = vec![if short { SHORT } else { LONG }, place, feature, function << 4 | ours(), params[0], params[1], params[2]];
    q.resize(if short { 7 } else { 20 }, 0);
    q
}

#[derive(Debug, PartialEq)]
enum Miss {
    /// Asleep, switched off, or nothing paired there.
    Away,
    /// There, but it will not say.
    No,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Gauge {
    index: u8,
    feature: u16,
    /// Counts in hundredths, and not only in steps.
    percent: bool,
}

/// What a device says is left.
fn reading(feature: u16, percent: bool, d: &[u8]) -> Option<(Level, bool)> {
    match feature {
        UNIFIED => {
            let (level, status) = (*d.get(1)?, *d.get(2)?);
            let charging = matches!(status, 1 | 2 | 4);
            if status > 4 {
                return None;
            }
            if percent {
                return d.first().filter(|p| **p <= 100).map(|p| (Level::Percent(*p), charging));
            }
            let rough = match level {
                l if l & 8 != 0 => Rough::Full,
                l if l & 4 != 0 => Rough::Medium,
                l if l & 2 != 0 => Rough::Low,
                l if l & 1 != 0 => Rough::Empty,
                _ => return None,
            };
            Some((Level::Rough(rough), charging))
        }
        STATUS => {
            let (now, status) = (*d.first()?, *d.get(2)?);
            // Zero is "not known", which is what it says while charging.
            (status <= 4 && now <= 100 && (now > 0 || status == 3)).then_some((Level::Percent(if status == 3 { 100 } else { now }), matches!(status, 1 | 2 | 4)))
        }
        VOLTAGE => {
            // Millivolts of one lithium cell. A voltage is no percentage, so it is told in steps only.
            let mv = u16::from_be_bytes([*d.first()?, *d.get(1)?]);
            let flags = *d.get(2)?;
            let rough = match mv {
                3900..=4500 => Rough::Full,
                3720..=3899 => Rough::Medium,
                3600..=3719 => Rough::Low,
                2500..=3599 => Rough::Empty,
                _ => return None,
            };
            Some((Level::Rough(rough), flags & 0x80 != 0))
        }
        _ => None,
    }
}

fn kind(t: u8) -> Kind {
    match t {
        0 | 2 => Kind::Keyboard,
        3..=5 => Kind::Mouse,
        8 => Kind::Headset,
        _ => Kind::Other,
    }
}

struct Slot {
    name: String,
    kind: Kind,
    gauge: Gauge,
    last: Option<(Level, bool)>,
    awake: bool,
    heard: Instant,
}

/// What is known of the devices behind one wire.
#[derive(Default)]
pub struct Session {
    /// This wire takes long reports only.
    long: bool,
    slots: BTreeMap<u8, Slot>,
    /// Came in while an answer was waited for.
    stray: VecDeque<Vec<u8>>,
    /// When a place that says something of itself was last asked about.
    asked: BTreeMap<u8, Instant>,
}

impl Session {
    pub fn new(long: bool) -> Session {
        Session { long, ..Default::default() }
    }
    fn call(&mut self, wire: &mut dyn Wire, place: u8, feature: u8, function: u8, params: [u8; 3]) -> Result<Vec<u8>, Miss> {
        let call = function << 4 | ours();
        // What is left from before is nobody's answer any more.
        while let Some(old) = wire.next(Duration::ZERO) {
            if matches!(hear(&old), Some(Heard::Event { .. } | Heard::Link { .. })) && self.stray.len() < 16 {
                self.stray.push_back(old);
            }
        }
        if !wire.send(&question(!self.long, place, feature, function, params)) {
            return Err(Miss::Away);
        }
        let until = Instant::now() + ANSWER;
        while let Some(report) = wire.next(until.saturating_duration_since(Instant::now())) {
            match hear(&report) {
                Some(Heard::Answer { place: p, feature: f, call: c, data }) if (p, f, c) == (place, feature, call) => return Ok(data.to_vec()),
                Some(Heard::Refused { place: p, feature: f, call: c, away }) if (p, f, c) == (place, feature, call) => return Err(if away { Miss::Away } else { Miss::No }),
                Some(Heard::Event { .. } | Heard::Link { .. }) if self.stray.len() < 16 => self.stray.push_back(report),
                // Somebody else's, or nothing that makes sense.
                _ => {}
            }
        }
        Err(Miss::Away)
    }

    /// Where a device keeps a feature, `None` when it has not got it.
    fn index(&mut self, wire: &mut dyn Wire, place: u8, feature: u16) -> Result<Option<u8>, Miss> {
        let [hi, lo] = feature.to_be_bytes();
        let d = self.call(wire, place, ROOT, 0, [hi, lo, 0])?;
        Ok(d.first().copied().filter(|i| *i != 0))
    }

    /// Who is there: its name, what it is, and how it tells its battery.
    fn meet(&mut self, wire: &mut dyn Wire, place: u8) -> Result<Slot, Miss> {
        // The root's "ping": what a device of the old protocol cannot answer.
        if self.call(wire, place, ROOT, 1, [0, 0, 0x5A])?.first().is_none_or(|major| *major < 2) {
            return Err(Miss::No);
        }
        let mut gauge = None;
        for feature in [UNIFIED, STATUS, VOLTAGE] {
            if let Some(index) = self.index(wire, place, feature)? {
                // Function 0 of the unified battery says what it is able to; the others have no such matter.
                let percent = feature != UNIFIED || self.call(wire, place, index, 0, [0; 3])?.get(1).is_some_and(|f| f & 2 != 0);
                gauge = Some(Gauge { index, feature, percent });
                break;
            }
        }
        let gauge = gauge.ok_or(Miss::No)?;
        let (mut name, mut what) = (String::new(), Kind::Other);
        if let Some(i) = self.index(wire, place, NAME)? {
            let length = self.call(wire, place, i, 0, [0; 3])?.first().map_or(0, |n| (*n as usize).min(64));
            let mut bytes: Vec<u8> = vec![];
            while bytes.len() < length {
                let part = self.call(wire, place, i, 1, [bytes.len() as u8, 0, 0])?;
                let more: Vec<u8> = part.into_iter().take_while(|b| *b != 0).take(length - bytes.len()).collect();
                if more.is_empty() {
                    break;
                }
                bytes.extend(more);
            }
            name = String::from_utf8_lossy(&bytes).chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
            what = self.call(wire, place, i, 2, [0; 3])?.first().map_or(Kind::Other, |t| kind(*t));
        }
        if name.is_empty() {
            name = "Logitech".into();
        }
        Ok(Slot { name, kind: what, gauge, last: None, awake: true, heard: Instant::now() })
    }

    /// Ask one place what is left.
    fn read(&mut self, wire: &mut dyn Wire, place: u8) {
        let mut slot = match self.slots.remove(&place) {
            Some(s) => s,
            None => match self.meet(wire, place) {
                Ok(s) => s,
                Err(_) => return,
            },
        };
        let function = if slot.gauge.feature == UNIFIED { 1 } else { 0 };
        match self.call(wire, place, slot.gauge.index, function, [0; 3]) {
            Ok(d) => {
                if let Some(r) = reading(slot.gauge.feature, slot.gauge.percent, &d) {
                    (slot.last, slot.awake, slot.heard) = (Some(r), true, Instant::now());
                }
            }
            Err(Miss::Away) => slot.awake = false,
            Err(Miss::No) => {}
        }
        self.slots.insert(place, slot);
    }

    /// Ask everywhere.
    fn look(&mut self, wire: &mut dyn Wire) {
        for place in PLACES {
            self.read(wire, place);
        }
        self.catch_up(wire);
    }

    fn take(&mut self, wire: &mut dyn Wire, report: &[u8]) {
        match hear(report) {
            Some(Heard::Link { place, up }) if PLACES.contains(&place) => {
                if up {
                    // It may be another device than before.
                    let old = self.slots.remove(&place);
                    self.read(wire, place);
                    if let (false, Some(o)) = (self.slots.contains_key(&place), old) {
                        self.slots.insert(place, o);
                    }
                } else if let Some(s) = self.slots.get_mut(&place) {
                    s.awake = false;
                }
            }
            Some(Heard::Event { place, feature, data }) if PLACES.contains(&place) => {
                if let Some(s) = self.slots.get_mut(&place).filter(|s| s.gauge.index == feature) {
                    // The battery's own word: nothing has to be asked.
                    if let Some(r) = reading(s.gauge.feature, s.gauge.percent, data) {
                        (s.last, s.awake, s.heard) = (Some(r), true, Instant::now());
                    }
                } else if !self.slots.get(&place).is_some_and(|s| s.awake) && self.asked.get(&place).is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
                    // Something that was away, or not yet met, speaks.
                    self.asked.insert(place, Instant::now());
                    self.read(wire, place);
                }
            }
            _ => {}
        }
    }

    fn catch_up(&mut self, wire: &mut dyn Wire) {
        for _ in 0..32 {
            let Some(report) = self.stray.pop_front() else { break };
            self.take(wire, &report);
        }
    }

    fn listed(&self, now: Instant) -> Vec<Device> {
        self.slots
            .values()
            .filter(|s| s.awake || now.saturating_duration_since(s.heard) < REMEMBERED)
            .filter_map(|s| {
                let (level, charging) = s.last?;
                Some(Device { id: format!("logi:{}", s.name), name: s.name.clone(), kind: s.kind, connected: s.awake, charging: s.awake && charging, battery: Some(level), ..Default::default() })
            })
            .collect()
    }
}

impl Talk for Session {
    fn look(&mut self, wire: &mut dyn Wire) {
        Session::look(self, wire);
    }
    fn take(&mut self, wire: &mut dyn Wire, report: &[u8]) {
        Session::take(self, wire, report);
        self.catch_up(wire);
    }
    fn devices(&self, now: Instant) -> Vec<Device> {
        self.listed(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(place: u8, feature: u8, call: u8, data: &[u8]) -> Vec<u8> {
        let mut r = vec![LONG, place, feature, call];
        r.extend_from_slice(data);
        r.resize(20, 0);
        r
    }

    /// A receiver with one mouse in its first place.
    struct Fake {
        awake: bool,
        features: Vec<u16>,
        battery: [u8; 3],
        flags: u8,
        sent: Vec<Vec<u8>>,
        waiting: VecDeque<Vec<u8>>,
    }
    impl Fake {
        fn new() -> Fake {
            Fake { awake: true, features: vec![NAME, UNIFIED], battery: [64, 4, 0], flags: 2, sent: vec![], waiting: VecDeque::new() }
        }
    }
    impl Wire for Fake {
        fn send(&mut self, q: &[u8]) -> bool {
            self.sent.push(q.to_vec());
            let (place, feature, call) = (q[1], q[2], q[3]);
            if place != 1 || !self.awake {
                // Unreachable, as the old protocol says it.
                self.waiting.push_back(vec![SHORT, place, 0x8F, feature, call, 0x09, 0]);
                return true;
            }
            // Noise first: another program's answer, a broken report, and an answer for another place.
            self.waiting.push_back(long(1, feature, call & 0xF0 | 0x02, &[99, 99, 99]));
            self.waiting.push_back(vec![LONG, 1]);
            self.waiting.push_back(long(2, feature, call, &[99]));
            let name = b"G502 X LIGHTSPEED";
            let what = (feature != 0).then(|| self.features[feature as usize - 1]);
            let data: Vec<u8> = match (what, call >> 4) {
                (None, 1) => vec![4, 2, 0x5A],
                (None, 0) => {
                    let id = u16::from_be_bytes([q[4], q[5]]);
                    vec![self.features.iter().position(|f| *f == id).map_or(0, |i| i as u8 + 1)]
                }
                (Some(NAME), 0) => vec![name.len() as u8],
                (Some(NAME), 1) => name[q[4] as usize..].iter().take(16).copied().collect(),
                (Some(NAME), 2) => vec![3],
                (Some(UNIFIED), 0) => vec![0x0F, self.flags],
                (Some(UNIFIED), 1) | (Some(STATUS | VOLTAGE), 0) => self.battery.to_vec(),
                _ => panic!("a question that was not meant to be asked: {what:?} {}", call >> 4),
            };
            self.waiting.push_back(long(place, feature, call, &data));
            true
        }
        fn next(&mut self, _: Duration) -> Option<Vec<u8>> {
            self.waiting.pop_front()
        }
    }

    #[test]
    fn a_mouse_is_found_by_its_own_name_and_battery() {
        let (mut wire, mut s) = (Fake::new(), Session::default());
        s.look(&mut wire);
        let d = s.listed(Instant::now());
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].name.as_str(), d[0].kind, d[0].battery, d[0].connected, d[0].charging), ("G502 X LIGHTSPEED", Kind::Mouse, Some(Level::Percent(64)), true, false));
        // Every question is ours, and is one that reads: the root's two, then function 0 to 2 of what reads.
        assert!(wire.sent.iter().all(|q| q.len() == 7 && q[3] & 0x0F == ours() && q[3] >> 4 <= 2));
    }

    #[test]
    fn asleep_keeps_the_last_word_for_a_while_only() {
        let (mut wire, mut s) = (Fake::new(), Session::default());
        s.look(&mut wire);
        wire.awake = false;
        s.look(&mut wire);
        let d = s.listed(Instant::now());
        assert_eq!((d[0].connected, d[0].battery, d[0].charging), (false, Some(Level::Percent(64)), false));
        assert!(s.listed(Instant::now() + REMEMBERED + Duration::from_secs(1)).is_empty());
    }

    #[test]
    fn asleep_from_the_start_is_nothing() {
        let (mut wire, mut s) = (Fake::new(), Session::default());
        wire.awake = false;
        s.look(&mut wire);
        assert!(s.listed(Instant::now()).is_empty());
        // Then it wakes and says so.
        wire.awake = true;
        s.take(&mut wire, &long(1, 9, 0, &[1, 1, 1]));
        assert_eq!(s.listed(Instant::now()).len(), 1);
    }

    #[test]
    fn what_the_battery_says_of_itself_asks_nothing() {
        let (mut wire, mut s) = (Fake::new(), Session::default());
        s.look(&mut wire);
        let asked = wire.sent.len();
        s.take(&mut wire, &long(1, 2, 0x00, &[12, 2, 1]));
        assert_eq!(s.listed(Instant::now())[0].battery, Some(Level::Percent(12)));
        assert!(s.listed(Instant::now())[0].charging && wire.sent.len() == asked);
        s.take(&mut wire, &[SHORT, 1, 0x41, 0x10, 0x42, 0, 0]);
        assert!(!s.listed(Instant::now())[0].connected && wire.sent.len() == asked);
    }

    #[test]
    fn older_batteries_and_steps() {
        let (mut wire, mut s) = (Fake::new(), Session::default());
        (wire.features, wire.battery) = (vec![STATUS], [55, 30, 0]);
        s.look(&mut wire);
        assert_eq!((s.listed(Instant::now())[0].battery, s.listed(Instant::now())[0].name.as_str()), (Some(Level::Percent(55)), "Logitech"));
        assert_eq!(reading(VOLTAGE, true, &[0x0F, 0xA0, 0x80]), Some((Level::Rough(Rough::Full), true)));
        assert_eq!(reading(UNIFIED, false, &[0, 2, 0]), Some((Level::Rough(Rough::Low), false)));
    }

    #[test]
    fn nonsense_is_not_believed() {
        assert_eq!(hear(&[]), None);
        assert_eq!(hear(&[SHORT, 1, 2]), None);
        assert_eq!(hear(&[LONG; 7]), None);
        assert_eq!(hear(&[0x20; 20]), None);
        for d in [&[200u8, 4, 0][..], &[50, 4, 9], &[50], &[]] {
            assert_eq!(reading(UNIFIED, true, d), None, "{d:?}");
        }
        assert_eq!(reading(UNIFIED, false, &[0, 0, 0]), None);
        assert_eq!(reading(STATUS, true, &[0, 0, 1]), None);
        assert_eq!(reading(VOLTAGE, true, &[0xFF, 0xFF, 0]), None);
        // Any bytes at all, short or long, must not bring anything down.
        let (mut wire, mut s) = (Fake::new(), Session::default());
        for n in 0..2000u32 {
            let r: Vec<u8> = (0..(n % 25)).map(|i| if i == 0 { 0x10 + (n % 2) as u8 } else { (n.wrapping_mul(31).wrapping_add(i * 17) % 256) as u8 }).collect();
            s.take(&mut wire, &r);
        }
    }
}
