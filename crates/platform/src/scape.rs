// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The battery of the Fractal Design Scape headset, on its wireless dongle.
//!
//! One question is ever sent, the headset's full status, which only reads. Nothing that sets, saves, keeps alive or
//! touches the lights, the sound or the firmware.
//!
//! The protocol is not published by Fractal Design. It was found out and written down by the authors of scapectl
//! (github.com/charlietran/scapectl, "USB HID Protocol Reference" in its README); only those facts are used here,
//! none of its code.
use crate::devices::{Device, Kind, Level};
use crate::wire::{Talk, Wire, REMEMBERED};
use std::time::{Duration, Instant};

/// Whether a HID collection is the dongle's control one, to the letter: vendor, product, usage and report sizes.
/// The sizes count the report's number: 63 bytes and one.
pub fn is_dongle(vendor: u16, product: u16, page: u16, usage: u16, input: u16, output: u16) -> bool {
    (vendor, product, page, usage, input, output) == (0x36BC, 0x0001, 0xFF00, 1, 64, 64)
}

const REPORT: u8 = 0x02;
/// To the headset, through the dongle: your status.
const STATUS: [u8; 2] = [0xF1, 0x21];
/// A headset that is off answers nothing at all.
const ANSWER: Duration = Duration::from_millis(500);

fn question() -> [u8; 64] {
    let mut q = [0; 64];
    q[..3].copy_from_slice(&[REPORT, STATUS[0], STATUS[1]]);
    q
}

#[derive(Debug, PartialEq)]
enum Status {
    /// There, with this much left.
    On(u8),
    Off,
}

/// What an answer to the status question says. `None` for any other report, and for one that makes no sense.
fn status(report: &[u8]) -> Option<Status> {
    // The report's number, then the status as it is documented: echo, a result, and fields by their place.
    let [REPORT, blob @ ..] = report else { return None };
    if blob.len() < 21 || blob[..2] != STATUS || blob[2] != 0 {
        return None;
    }
    if blob[18] != 1 {
        return Some(Status::Off);
    }
    (1..=100).contains(&blob[14]).then_some(Status::On(blob[14]))
}

#[derive(Default)]
pub struct Session {
    last: Option<(u8, Instant)>,
    on: bool,
}

impl Session {
    fn believe(&mut self, s: Status) {
        match s {
            Status::On(p) => (self.last, self.on) = (Some((p, Instant::now())), true),
            Status::Off => self.on = false,
        }
    }
    /// `true` when it answered.
    fn ask(&mut self, wire: &mut dyn Wire) -> bool {
        if !wire.send(&question()) {
            return false;
        }
        let until = Instant::now() + ANSWER;
        // The dongle says things of its own in between.
        while let Some(report) = wire.next(until.saturating_duration_since(Instant::now())) {
            if let Some(s) = status(&report) {
                self.believe(s);
                return true;
            }
        }
        false
    }
}

impl Talk for Session {
    fn look(&mut self, wire: &mut dyn Wire) {
        // One miss of a headset that was there may be the radio's; two are not.
        if !self.ask(wire) && !(self.on && self.ask(wire)) {
            self.on = false;
        }
    }
    /// What the dongle says of itself has no battery in it. An answer to Fractal's own software has: it is free.
    fn take(&mut self, _: &mut dyn Wire, report: &[u8]) {
        if let Some(s) = status(report) {
            self.believe(s);
        }
    }
    fn devices(&self, now: Instant) -> Vec<Device> {
        let Some((percent, _)) = self.last.filter(|(_, at)| self.on || now.saturating_duration_since(*at) < REMEMBERED) else { return vec![] };
        vec![Device { id: "scape:headset".into(), name: "Fractal Design Scape".into(), kind: Kind::Headset, connected: self.on, battery: Some(Level::Percent(percent)), ..Default::default() }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn answer(percent: u8, there: u8) -> Vec<u8> {
        let mut r = vec![0; 64];
        r[..3].copy_from_slice(&[REPORT, 0xF1, 0x21]);
        (r[1 + 14], r[1 + 18]) = (percent, there);
        r
    }

    #[derive(Default)]
    struct Fake {
        replies: VecDeque<Vec<Vec<u8>>>,
        waiting: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
    }
    impl Wire for Fake {
        fn send(&mut self, q: &[u8]) -> bool {
            self.sent.push(q.to_vec());
            self.waiting.extend(self.replies.pop_front().unwrap_or_default());
            true
        }
        fn next(&mut self, _: Duration) -> Option<Vec<u8>> {
            self.waiting.pop_front()
        }
    }

    #[test]
    fn only_the_documented_collection_is_spoken_to() {
        assert!(is_dongle(0x36BC, 1, 0xFF00, 1, 64, 64));
        for other in [(0x36BC, 0x1001, 0xFF00, 1, 64, 64), (0x36BC, 1, 0xFF13, 1, 64, 64), (0x36BC, 1, 0xFF00, 1, 64, 65), (0x046D, 1, 0xFF00, 1, 64, 64)] {
            let (v, p, pg, u, i, o) = other;
            assert!(!is_dongle(v, p, pg, u, i, o), "{other:?}");
        }
    }

    #[test]
    fn one_question_and_the_headset_is_there() {
        let mut chatter = vec![0; 64];
        chatter[..3].copy_from_slice(&[REPORT, 0x11, 0x21]);
        let mut wire = Fake { replies: [vec![chatter, answer(73, 1)]].into(), ..Default::default() };
        let mut s = Session::default();
        s.look(&mut wire);
        let d = s.devices(Instant::now());
        assert_eq!((d[0].battery, d[0].connected, d[0].kind), (Some(Level::Percent(73)), true, Kind::Headset));
        assert_eq!(wire.sent, vec![question().to_vec()]);
        assert_eq!(&wire.sent[0][..4], &[2, 0xF1, 0x21, 0]);
    }

    #[test]
    fn switched_off_stays_pale_for_a_while() {
        let mut wire = Fake { replies: [vec![answer(50, 1)]].into(), ..Default::default() };
        let mut s = Session::default();
        s.look(&mut wire);
        s.look(&mut wire);
        assert_eq!(wire.sent.len(), 3, "asked twice before it is given up");
        let d = s.devices(Instant::now());
        assert_eq!((d[0].connected, d[0].battery), (false, Some(Level::Percent(50))));
        assert!(s.devices(Instant::now() + REMEMBERED + Duration::from_secs(1)).is_empty());
        // Off from the start: nothing, and one question only.
        let (mut wire, mut s) = (Fake::default(), Session::default());
        s.look(&mut wire);
        assert!(s.devices(Instant::now()).is_empty() && wire.sent.len() == 1);
    }

    #[test]
    fn nonsense_is_not_believed() {
        assert_eq!(status(&[]), None);
        assert_eq!(status(&answer(101, 1)), None);
        assert_eq!(status(&answer(0, 1)), None);
        assert_eq!(status(&answer(50, 1)[..20]), None);
        let mut failed = answer(50, 1);
        failed[3] = 1;
        assert_eq!(status(&failed), None);
        let mut other = answer(50, 1);
        other[1] = 0x11;
        assert_eq!(status(&other), None);
        assert_eq!(status(&answer(50, 0)), Some(Status::Off));
        for n in 0..500u32 {
            let r: Vec<u8> = (0..n % 70).map(|i| (n.wrapping_mul(31).wrapping_add(i * 7) % 256) as u8).collect();
            status(&r);
        }
    }
}
