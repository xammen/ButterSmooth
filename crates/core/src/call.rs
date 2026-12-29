// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Is there a call in Discord, and since when? The sound system of Windows says who holds a microphone and who plays
//! something, at no cost. That alone cannot tell a call from a test of the microphone or a video, so Discord is asked too, but
//! only while there is something to be heard of it, and it goes without an answer.
//!
//! Times are milliseconds of any clock that only goes forward.
use crate::voice::Says;
use std::time::Instant;

/// What the window of a client says about being in a call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Told {
    /// It was not asked, does not answer, or what it says may be old.
    #[default]
    Unknown,
    No,
    Yes,
}

/// One of the clients that run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    pub exe: String,
    /// It holds a microphone.
    pub mic: bool,
    /// It plays something, or is ready to.
    pub out: bool,
    pub told: Told,
    /// Since when Windows says that it has the microphone.
    pub held: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub exe: String,
    /// Not known if it was there before us and nobody wrote it down.
    pub since: Option<u64>,
}

/// A call as the bar shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub exe: String,
    pub since: Option<Instant>,
    /// The two switches. `None`: not asked yet.
    pub says: Option<Says>,
    /// The window whose button for leaving can be used now.
    pub leave: Option<isize>,
}

/// A microphone that is held for so long is a call, if nobody says otherwise. Shorter are the tests of a headset.
pub const SURE: u64 = 4000;
/// Something plays for so long that it is worth asking. A ping is shorter.
pub const PLAYS: u64 = 2500;
/// Nothing to be heard of it for so long is the end. Changing the headset takes a moment.
pub const SILENCE: u64 = 6000;
/// From one channel to the next there is a moment without a call.
pub const BETWEEN: u64 = 1500;

/// What is remembered of a client from look to look.
#[derive(Clone, Debug, Default)]
struct Seen {
    exe: String,
    mic: Option<u64>,
    out: Option<u64>,
    /// When it last said that there is no call.
    no: Option<u64>,
    /// It had the microphone when we came.
    before: bool,
}
impl Seen {
    /// When it became a call, if it is one.
    fn call(&self, c: &Client, now: u64) -> Option<Option<u64>> {
        let begun = || if self.before && self.no.is_none() { c.held } else { self.mic.max(self.no) };
        match c.told {
            Told::No => None,
            Told::Yes if self.mic.is_some() => Some(begun()),
            // It was there before us, muted.
            Told::Yes if self.before => Some(None),
            Told::Yes => Some(Some(now)),
            Told::Unknown => self.mic.filter(|t| now >= t + SURE).map(|_| begun()),
        }
    }
}

#[derive(Debug, Default)]
pub struct Calls {
    seen: Vec<Seen>,
    call: Option<Call>,
    /// Since when nothing speaks for the call any more.
    doubt: Option<u64>,
    begun: bool,
}

impl Calls {
    pub fn call(&self) -> Option<&Call> {
        self.call.as_ref()
    }
    /// Another look at all clients that run.
    pub fn look(&mut self, now: u64, clients: &[Client]) -> Option<&Call> {
        self.seen.retain(|s| clients.iter().any(|c| c.exe == s.exe));
        for c in clients {
            let i = self.seen.iter().position(|s| s.exe == c.exe).unwrap_or_else(|| {
                self.seen.push(Seen { exe: c.exe.clone(), before: !self.begun && (c.mic || c.out), ..Default::default() });
                self.seen.len() - 1
            });
            let s = &mut self.seen[i];
            s.mic = if c.mic { s.mic.or(Some(now)) } else { None };
            s.out = if c.out { s.out.or(Some(now)) } else { None };
            s.before &= c.mic || c.out;
            if c.told == Told::No {
                s.no = Some(now);
            }
        }
        self.begun = true;
        if let Some(call) = &self.call {
            let patience = match clients.iter().find(|c| c.exe == call.exe) {
                Some(c) if c.told == Told::Yes => None,
                Some(c) if c.told == Told::Unknown && (c.mic || c.out) => None,
                Some(c) if c.told == Told::Unknown => Some(SILENCE),
                _ => Some(BETWEEN),
            };
            match patience {
                None => self.doubt = None,
                Some(p) if now >= *self.doubt.get_or_insert(now) + p => self.over(),
                _ => {}
            }
        }
        if self.call.is_none() {
            // Of two that could be, the one that hears us.
            let mut all: Vec<_> = clients.iter().filter_map(|c| Some((c, self.seen.iter().find(|s| s.exe == c.exe)?.call(c, now)?))).collect();
            all.sort_by_key(|(c, _)| (!c.mic, c.told != Told::Yes));
            self.call = all.first().map(|(c, since)| Call { exe: c.exe.clone(), since: *since });
        }
        self.call.as_ref()
    }
    /// It was left, as asked.
    pub fn over(&mut self) {
        self.call = None;
        self.doubt = None;
    }
    /// Is it worth asking this one how it is?
    pub fn curious(&self, exe: &str, now: u64) -> bool {
        self.call.as_ref().is_some_and(|c| c.exe == exe) || self.seen.iter().any(|s| s.exe == exe && (s.mic.is_some() || s.out.is_some_and(|t| s.before || now >= t + PLAYS)))
    }
    /// When to look again, even if nothing happens until then.
    pub fn next(&self, now: u64) -> Option<u64> {
        let seen = self.seen.iter().flat_map(|s| [s.mic.map(|t| t + SURE), s.out.map(|t| t + PLAYS)]);
        let doubt = self.doubt.into_iter().flat_map(|t| [Some(t + BETWEEN), Some(t + SILENCE)]);
        seen.chain(doubt).flatten().filter(|t| *t > now).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Told::*;

    fn one(exe: &str, mic: bool, out: bool, told: Told) -> Client {
        Client { exe: exe.into(), mic, out, told, held: None }
    }
    /// Nothing went on when we came.
    fn quiet() -> Calls {
        let mut c = Calls::default();
        assert_eq!(c.look(0, &[one("a", false, false, Unknown)]), None);
        c
    }
    fn since(c: Option<&Call>) -> Option<Option<u64>> {
        c.map(|c| c.since)
    }

    #[test]
    fn a_call_begins_and_ends() {
        let mut c = quiet();
        // It takes the microphone, and a moment later says why.
        assert_eq!(c.look(1000, &[one("a", true, true, No)]), None);
        assert_eq!(since(c.look(1500, &[one("a", true, true, Yes)])), Some(Some(1000)));
        assert!(c.look(60_000, &[one("a", true, true, Yes)]).is_some());
        // The next channel comes right after this one, and the call goes on.
        assert!(c.look(61_000, &[one("a", false, true, No)]).is_some());
        assert_eq!(c.next(61_000), Some(61_000 + BETWEEN));
        assert_eq!(since(c.look(62_000, &[one("a", true, true, Yes)])), Some(Some(1000)));
        assert!(c.look(70_000, &[one("a", false, true, No)]).is_some());
        assert_eq!(c.look(70_000 + BETWEEN, &[one("a", false, true, No)]), None);
    }

    #[test]
    fn it_can_be_left_at_once() {
        let mut c = quiet();
        c.look(1000, &[one("a", true, true, Yes)]);
        c.over();
        assert_eq!(c.look(1100, &[one("a", true, true, No)]), None);
    }

    #[test]
    fn a_muted_call_goes_on_without_a_microphone() {
        let mut c = quiet();
        c.look(1000, &[one("a", true, true, Yes)]);
        // Muted and deafened, and it said so.
        assert!(c.look(500_000, &[one("a", false, false, Yes)]).is_some());
        // Minimised, only the others can be heard; or only us, holding a key.
        assert!(c.look(600_000, &[one("a", false, true, Unknown)]).is_some());
        assert!(c.look(700_000, &[one("a", true, false, Unknown)]).is_some());
        assert_eq!(c.next(700_000), Some(700_000 + SURE));
        // Joined muted.
        let mut c = quiet();
        c.look(1000, &[one("a", false, true, Unknown)]);
        assert_eq!(since(c.look(4000, &[one("a", false, true, Yes)])), Some(Some(4000)));
    }

    #[test]
    fn without_a_word_the_sound_decides() {
        let mut c = quiet();
        assert_eq!(c.look(1000, &[one("a", true, false, Unknown)]), None);
        assert_eq!(c.next(1000), Some(1000 + SURE));
        assert_eq!(since(c.look(1000 + SURE, &[one("a", true, false, Unknown)])), Some(Some(1000)));
        // Another headset.
        assert!(c.look(10_000, &[one("a", false, false, Unknown)]).is_some());
        assert!(c.look(13_000, &[one("a", true, false, Unknown)]).is_some());
        assert!(c.look(20_000, &[one("a", false, false, Unknown)]).is_some());
        assert_eq!(c.look(20_000 + SILENCE, &[one("a", false, false, Unknown)]), None);
    }

    #[test]
    fn a_test_of_the_microphone_or_a_video_is_no_call() {
        let mut c = quiet();
        for t in (1000..100_000).step_by(1000) {
            assert_eq!(c.look(t, &[one("a", true, true, No)]), None);
        }
        // The call after it does not begin with the test.
        assert_eq!(since(c.look(100_500, &[one("a", true, true, Yes)])), Some(Some(99_000)));
        let mut c = quiet();
        c.look(1000, &[one("a", false, true, Unknown)]);
        assert!(!c.curious("a", 1000 + PLAYS - 1), "a ping is not worth a question");
        assert!(c.curious("a", 1000 + PLAYS));
        assert_eq!(c.look(100_000, &[one("a", false, true, Unknown)]), None);
        // A short use of the microphone.
        c.look(101_000, &[one("a", true, false, Unknown)]);
        assert!(c.curious("a", 101_000));
        c.look(103_000, &[one("a", false, false, Unknown)]);
        assert_eq!(c.look(110_000, &[one("a", false, false, Unknown)]), None);
        assert!(!c.curious("a", 110_000));
    }

    #[test]
    fn a_client_that_starts_again_begins_again() {
        let mut c = quiet();
        c.look(1000, &[one("a", true, true, Yes)]);
        assert!(c.look(50_000, &[]).is_some());
        assert_eq!(c.look(50_000 + BETWEEN, &[]), None);
        assert_eq!(c.look(55_000, &[one("a", false, false, Unknown)]), None);
        assert_eq!(since(c.look(60_000, &[one("a", true, true, Yes)])), Some(Some(60_000)));
    }

    #[test]
    fn a_call_that_was_there_before_us_is_as_long_as_windows_says() {
        let held = |told| Client { held: Some(77), ..one("a", true, true, told) };
        assert_eq!(since(Calls::default().look(9000, &[held(Yes)])), Some(Some(77)));
        let mut c = Calls::default();
        assert_eq!(c.look(9000, &[held(Unknown)]), None);
        assert_eq!(since(c.look(9000 + SURE, &[held(Unknown)])), Some(Some(77)));
        // Nobody knows: no time is better than a wrong one.
        assert_eq!(since(Calls::default().look(9000, &[one("a", true, true, Yes)])), Some(None));
        assert_eq!(since(Calls::default().look(9000, &[one("a", false, true, Yes)])), Some(None));
        // One that begins later is timed by us, whatever is written there.
        let mut c = quiet();
        assert_eq!(since(c.look(9000, &[held(Yes)])), Some(Some(9000)));
    }

    #[test]
    fn of_two_clients_the_first_call_stays_until_it_ends() {
        let mut c = quiet();
        // One plays a video, the other has the microphone.
        assert_eq!(c.look(1000, &[one("a", false, true, Yes), one("b", true, true, Yes)]).unwrap().exe, "b");
        assert_eq!(c.look(2000, &[one("a", true, true, Yes), one("b", false, true, Yes)]).unwrap().exe, "b");
        c.look(3000, &[one("a", true, true, Yes), one("b", false, false, No)]);
        let next = c.look(3000 + BETWEEN, &[one("a", true, true, Yes), one("b", false, false, No)]).unwrap();
        assert_eq!((next.exe.as_str(), next.since), ("a", Some(2000)));
    }
}
