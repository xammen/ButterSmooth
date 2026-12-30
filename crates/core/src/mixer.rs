// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The volume of one app: which of the sounds Windows knows belong to it, and how far a turn of the wheel goes.
use std::time::{Duration, Instant};

/// Something that can be heard: the program, and the processes it comes from, itself first, then who started it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub exe: String,
    pub line: Vec<u32>,
}

/// The windows of one app, and those of all others: process and program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub app: String,
    pub own: Vec<(u32, String)>,
    pub others: Vec<(u32, String)>,
    /// The name it has in the media controls, if it is meant as the player of the music. One without a window is found by that.
    pub player: Option<String>,
    /// Leave it as it is unless it can be heard now: what it plays may come out of another device.
    pub sounding: bool,
}

/// Half of the programs on a computer were started by one of these, and that says nothing about them.
const SHELLS: [&str; 6] = ["explorer.exe", "smooth.exe", "buttersmooth.exe", "svchost.exe", "services.exe", "runtimebroker.exe"];

fn file(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}

impl Who {
    /// Is that the sound of this app? Browsers play from a process of their own, which is the same program. Others leave it to
    /// a helper, and that belongs to the first above it that has a window.
    pub fn plays(&self, s: &Source) -> bool {
        if s.exe.is_empty() {
            return false;
        }
        let same = |w: &(u32, String)| w.1.eq_ignore_ascii_case(&s.exe);
        if self.own.iter().any(same) {
            return true;
        }
        // A program with a window of its own is an app of its own, whoever started it.
        if self.others.iter().any(same) {
            return false;
        }
        for pid in &s.line {
            let of = |v: &[(u32, String)]| v.iter().any(|w| w.0 == *pid && !SHELLS.iter().any(|x| file(&w.1).eq_ignore_ascii_case(x)));
            if of(&self.own) {
                return true;
            }
            if of(&self.others) {
                return false;
            }
        }
        false
    }
}

/// How loud an app is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loud {
    pub volume: f32,
    pub muted: bool,
}
impl Loud {
    /// After `by` hundredths. At the bottom it is muted, and louder is never silent. A muted one that is turned down stays as it is.
    pub fn turned(self, by: i32) -> Loud {
        if by == 0 || self.muted && by < 0 {
            return self;
        }
        let v = ((self.volume * 100.0).round() + by as f32).clamp(0.0, 100.0) / 100.0;
        Loud { volume: v, muted: v <= 0.0 }
    }
    /// How far the line is filled.
    pub fn seen(self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.volume
        }
    }
}

/// Who has the volume of the music that plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Holder {
    /// The tab with YouTube Music, by way of our extension. The other tabs keep theirs.
    Tab,
    /// The sound of the player in Windows.
    Program,
    /// The same, but it is a browser: everything in it goes along.
    Browser,
    /// Spotify itself, for a phone or a speaker that plays.
    Service,
}
/// What is known about whoever plays.
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    /// It is YouTube Music, and the page has told how loud it is.
    pub tab: bool,
    /// It has a sound on this computer.
    pub here: bool,
    pub browser: bool,
    /// Spotify plays, but not here.
    pub away: bool,
    /// Its service lets us turn that.
    pub service: bool,
}
impl Player {
    /// `None`: nobody could do anything, so there is nothing to show.
    pub fn holder(self) -> Option<Holder> {
        match self {
            Player { tab: true, .. } => Some(Holder::Tab),
            Player { away: true, service, .. } => service.then_some(Holder::Service),
            Player { here: true, browser, .. } => Some(if browser { Holder::Browser } else { Holder::Program }),
            _ => None,
        }
    }
}

/// What Windows calls one notch of a wheel.
const NOTCH: f32 = 120.0;
/// Hundredths for one notch of a slow wheel, and of a quick one.
const SLOW: f32 = 2.0;
const QUICK: f32 = 6.0;
/// Notches in a second up to which it is slow, and from which on it is as quick as it gets.
const PACE: (f32, f32) = (9.0, 30.0);
/// After that long without a step the next one is a new turn.
const REST: Duration = Duration::from_millis(260);

/// Turns steps of the wheel into hundredths of volume: few for a slow wheel and for fingers on a touchpad, more for a quick one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turning {
    last: Option<Instant>,
    /// Notches in a second, lately.
    pace: f32,
    /// What is not a whole hundredth yet.
    rest: f32,
}
impl Turning {
    pub fn by(&mut self, delta: i32, now: Instant) -> i32 {
        let notches = delta as f32 / NOTCH;
        let since = self.last.replace(now).map(|t| now.saturating_duration_since(t)).filter(|t| *t < REST);
        match since {
            // Two events of the same moment are one that came in two parts.
            Some(t) => {
                let pace = notches.abs() / t.as_secs_f32().max(0.008);
                self.pace += (pace - self.pace) * 0.4;
            }
            None => (self.pace, self.rest) = (0.0, 0.0),
        }
        if self.rest * notches < 0.0 {
            (self.pace, self.rest) = (0.0, 0.0);
        }
        let quick = ((self.pace - PACE.0) / (PACE.1 - PACE.0)).clamp(0.0, 1.0);
        self.rest += notches * (SLOW + (QUICK - SLOW) * quick);
        let whole = (self.rest + 0.001 * notches.signum()).trunc();
        self.rest -= whole;
        whole as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(own: &[(u32, &str)], others: &[(u32, &str)]) -> Who {
        let v = |w: &[(u32, &str)]| w.iter().map(|w| (w.0, w.1.to_string())).collect();
        Who { app: "x".into(), own: v(own), others: v(others), ..Default::default() }
    }
    fn source(exe: &str, line: &[u32]) -> Source {
        Source { exe: exe.into(), line: line.to_vec() }
    }
    const STEAM: &str = r"C:\Steam\steam.exe";
    const HELPER: &str = r"C:\Steam\bin\cef\steamwebhelper.exe";
    const GAME: &str = r"C:\Steam\steamapps\common\Deep\deep.exe";

    #[test]
    fn a_browser_plays_from_another_process_of_the_same_program() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let w = who(&[(10, chrome)], &[(1, r"C:\Windows\explorer.exe")]);
        assert!(w.plays(&source(&chrome.to_uppercase(), &[77, 10, 1])));
        assert!(!w.plays(&source("", &[10])), "the sounds of Windows are nobody's");
    }
    #[test]
    fn a_helper_belongs_to_whoever_started_it_and_a_game_to_itself() {
        let steam = who(&[(20, STEAM)], &[(30, GAME)]);
        assert!(steam.plays(&source(HELPER, &[21, 20, 1])));
        assert!(!steam.plays(&source(GAME, &[30, 20, 1])));
        assert!(!steam.plays(&source(r"C:\Steam\overlay.exe", &[31, 30, 20])), "the nearest one with a window counts");
        let game = who(&[(30, GAME)], &[(20, STEAM)]);
        assert!(game.plays(&source(GAME, &[30, 20, 1])) && !game.plays(&source(HELPER, &[21, 20, 1])));
    }
    #[test]
    fn what_was_started_from_the_desktop_is_not_the_desktop() {
        let explorer = who(&[(1, r"C:\Windows\explorer.exe")], &[]);
        assert!(!explorer.plays(&source(r"C:\Apps\player.exe", &[50, 1])));
        assert!(explorer.plays(&source(r"C:\Windows\explorer.exe", &[1])));
        // An app that is not open has no sound.
        assert!(!who(&[], &[]).plays(&source(STEAM, &[20])));
    }
    #[test]
    fn the_volume_of_the_music_belongs_to_whoever_plays_it() {
        let of = |f: fn(&mut Player)| {
            let mut p = Player { here: true, ..Default::default() };
            f(&mut p);
            p.holder()
        };
        assert_eq!(of(|_| ()), Some(Holder::Program));
        assert_eq!(of(|p| p.browser = true), Some(Holder::Browser));
        assert_eq!(of(|p| (p.browser, p.tab) = (true, true)), Some(Holder::Tab), "the other tabs keep theirs");
        assert_eq!(of(|p| (p.here, p.tab) = (false, true)), Some(Holder::Tab));
        // On a phone: with an account that may, and without one. What Spotify has open here would change nothing.
        assert_eq!(of(|p| (p.away, p.service) = (true, true)), Some(Holder::Service));
        assert_eq!(of(|p| p.away = true), None);
        assert_eq!(of(|p| p.here = false), None);
    }
    #[test]
    fn at_the_bottom_it_is_muted_and_louder_is_heard_again() {
        let l = |volume, muted| Loud { volume, muted };
        assert_eq!(l(0.03, false).turned(-2), l(0.01, false));
        assert_eq!(l(0.01, false).turned(-2), l(0.0, true));
        assert_eq!(l(0.0, true).turned(2), l(0.02, false));
        // Muted by hand: turning it down is no reason to forget how loud it was, and turning it up goes on from there.
        assert_eq!(l(0.5, true).turned(-4), l(0.5, true));
        assert_eq!(l(0.5, true).turned(2), l(0.52, false));
        assert_eq!(l(0.0, false).turned(0), l(0.0, false), "asking changes nothing");
        assert_eq!((l(0.98, false).turned(6), l(0.5, true).seen()), (l(1.0, false), 0.0));
        // Whatever odd number Windows has, the steps are whole.
        assert_eq!(l(0.7549, false).turned(-2), l(0.73, false));
    }
    /// Steps of `delta`, `ms` apart; how far they go together.
    fn turn(delta: i32, ms: u64, n: u32) -> Vec<i32> {
        let (mut t, start) = (Turning::default(), Instant::now());
        (0..n).map(|i| t.by(delta, start + Duration::from_millis(ms) * i)).collect()
    }
    #[test]
    fn a_slow_wheel_goes_by_two_and_a_quick_one_further() {
        assert_eq!(turn(120, 200, 4), [2, 2, 2, 2]);
        assert_eq!(turn(-120, 400, 3), [-2, -2, -2]);
        let quick = turn(120, 22, 12);
        assert_eq!(quick[0], 2, "the first one never jumps");
        assert!(quick.iter().all(|s| (2..=6).contains(s)) && quick[8..].iter().all(|s| *s >= 5), "{quick:?}");
        assert!(quick.windows(2).all(|w| w[1] >= w[0] - 1));
    }
    #[test]
    fn fingers_on_a_touchpad_go_by_single_steps() {
        let slow = turn(12, 16, 40);
        assert!(slow.iter().all(|s| (0..=1).contains(s)), "{slow:?}");
        assert!((8..=10).contains(&slow.iter().sum()), "{slow:?}");
        let quick: i32 = turn(60, 16, 20).iter().sum();
        assert!((35..=60).contains(&quick), "{quick}");
        // Turning around counts at once.
        let (mut t, now) = (Turning::default(), Instant::now());
        t.by(50, now);
        assert_eq!(t.by(-60, now + Duration::from_millis(20)), -1);
    }
}
