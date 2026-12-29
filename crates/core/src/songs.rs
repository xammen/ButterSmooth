// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! When to show the next song. Players tell about it in pieces: the title first and the picture a moment later, and in
//! between sometimes nothing at all. Shown as it comes, the bar would change two or three times for one song.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    None,
    /// The one that is already shown.
    Same,
    New,
}

/// What the player says now, next to what is shown.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// Another app, or nothing is shown yet.
    pub other: bool,
    /// Something is shown at the moment.
    pub over: bool,
    pub empty: bool,
    pub same_song: bool,
    pub same_album: bool,
    /// This player has had pictures before.
    pub pictures: bool,
    pub picture: Picture,
}

/// How long to wait for the picture, for a next song at all, and how often to look.
const PICTURE: Duration = Duration::from_millis(450);
const SONG: Duration = Duration::from_millis(600);
const LOOK: Duration = Duration::from_millis(150);

/// Counts from the first piece on, so somebody who skips song after song still sees where they are.
#[derive(Default)]
pub struct Patience(Option<Instant>);
impl Patience {
    /// `None`: show it. Otherwise look again after that time.
    pub fn wait(&mut self, now: Instant, s: &Seen) -> Option<Duration> {
        let most = match s {
            // Its shape decides how wide everything is, so it comes with the rest.
            Seen { other: true, over: true, empty: false, picture: Picture::None, .. } => PICTURE,
            Seen { other: true, .. } => Duration::ZERO,
            Seen { empty: true, .. } => SONG,
            // The picture is being replaced.
            Seen { same_song: true, picture: Picture::None, .. } => PICTURE,
            Seen { same_song: true, .. } | Seen { same_album: true, .. } | Seen { pictures: false, .. } | Seen { picture: Picture::New, .. } => Duration::ZERO,
            _ => PICTURE,
        };
        let since = *self.0.get_or_insert(now);
        let left = most.saturating_sub(now.saturating_duration_since(since));
        if left.is_zero() {
            self.0 = None;
            return None;
        }
        Some(left.min(LOOK))
    }
}

/// What a browser says next to what is shown.
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    /// It has another title, or none.
    pub other: bool,
    pub playing: bool,
    pub was_playing: bool,
    /// The same title, but suddenly it is longer or shorter.
    pub length: bool,
    /// Somebody has pressed next or previous here.
    pub asked: bool,
}
/// The next song may take that long to load, longer if it is known to come. Without either somebody has only looked around.
const LOADS: Duration = Duration::from_secs(3);
const ASKED: Duration = Duration::from_secs(6);
const IDLE: Duration = Duration::from_millis(700);
/// First comes how it plays, and only then what.
const NEWS: Duration = Duration::from_millis(200);

/// Between two songs a browser has nothing to play for a moment. Then it names whatever else it has, like a video that was
/// paused in another tab long ago. Until something plays again the last song stays.
#[derive(Default)]
pub struct Between(Option<Instant>);
impl Between {
    /// `None`: show it. Otherwise look again after that time.
    pub fn wait(&mut self, now: Instant, t: &Turn) -> Option<Duration> {
        let most = match t {
            Turn { other: true, playing: false, asked: true, .. } => ASKED,
            Turn { other: true, playing: false, was_playing: true, .. } => LOADS,
            Turn { other: true, playing: false, .. } => IDLE,
            Turn { other: false, playing: false, was_playing: true, .. } | Turn { other: false, length: true, .. } => NEWS,
            _ => Duration::ZERO,
        };
        let since = *self.0.get_or_insert(now);
        let left = most.saturating_sub(now.saturating_duration_since(since));
        if left.is_zero() {
            self.0 = None;
            return None;
        }
        Some(left.min(LOOK))
    }
    pub fn over(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// As it was recorded with two tabs: a song plays, and a film was paused in the other one.
    #[test]
    fn what_was_paused_elsewhere_does_not_show_between_two_songs() {
        let t0 = Instant::now();
        let film = Turn { other: true, was_playing: true, ..Default::default() };
        let song = Turn { other: true, was_playing: true, playing: true, ..Default::default() };
        let mut b = Between::default();
        let mut at = |ms: u64, t: Turn| b.wait(t0 + Duration::from_millis(ms), &t).is_none();
        // It stops, has another length, and is the film. That goes on for as long as the next song loads.
        assert!(!at(0, Turn { other: false, length: true, ..film }) && !at(40, film) && !at(630, film));
        assert!(at(650, song), "at once");
        // Three times in a row.
        for ms in [1230, 2650, 4670] {
            assert!(!at(ms, film) && !at(ms + 390, film) && at(ms + 400, song));
        }
        // The page of the music is closed: then the film is what there is.
        assert!(!at(9000, film) && !at(11900, film) && at(12000, film));
        // Somebody has pressed next while the music was paused.
        let asked = Turn { was_playing: false, asked: true, ..film };
        assert!(!at(20000, asked) && !at(24000, asked) && at(24500, song));
    }
    #[test]
    fn a_pause_is_seen_all_the_same() {
        let (t0, mut b) = (Instant::now(), Between::default());
        let pause = Turn { was_playing: true, ..Default::default() };
        assert!(b.wait(t0, &pause).is_some() && b.wait(t0 + NEWS, &pause).is_none());
        assert!(b.wait(t0 + NEWS, &Turn { playing: true, ..Default::default() }).is_none(), "and that it goes on, at once");
    }
    const NEXT: Seen = Seen { other: false, over: true, empty: false, same_song: false, same_album: false, pictures: true, picture: Picture::New };
    const LATE: Seen = Seen { picture: Picture::Same, ..NEXT };

    /// What is seen at which moment, and when it is shown.
    fn shown(list: &[(u64, Seen)]) -> Vec<u64> {
        let (t0, mut p, mut out) = (Instant::now(), Patience::default(), vec![]);
        for (ms, s) in list {
            if p.wait(t0 + Duration::from_millis(*ms), s).is_none() {
                out.push(*ms);
            }
        }
        out
    }

    #[test]
    fn title_and_picture_come_together() {
        assert_eq!(shown(&[(0, NEXT)]), [0]);
        assert_eq!(shown(&[(0, LATE), (120, LATE), (260, NEXT)]), [260]);
        // Nothing in between, or the picture is taken away first.
        assert_eq!(shown(&[(0, Seen { empty: true, ..LATE }), (80, Seen { picture: Picture::None, ..NEXT }), (200, NEXT)]), [200]);
    }
    #[test]
    fn a_picture_that_is_replaced_does_not_leave_a_gap() {
        let same = Seen { same_song: true, ..NEXT };
        assert_eq!(shown(&[(0, Seen { picture: Picture::None, ..same }), (150, same)]), [150]);
    }
    #[test]
    fn nobody_waits_for_what_does_not_come() {
        assert_eq!(shown(&[(0, LATE), (150, LATE), (300, LATE), (450, LATE)]), [450]);
        assert_eq!(shown(&[(0, Seen { empty: true, ..LATE }), (599, Seen { empty: true, ..LATE }), (600, Seen { empty: true, ..LATE })]), [600]);
        for s in [Seen { same_album: true, ..LATE }, Seen { same_song: true, ..LATE }, Seen { pictures: false, picture: Picture::None, ..NEXT }, Seen { other: true, empty: true, ..LATE }] {
            assert_eq!(shown(&[(0, s)]), [0], "{s:?}");
        }
    }
    #[test]
    fn another_app_comes_with_its_picture() {
        let bare = Seen { other: true, picture: Picture::None, ..NEXT };
        assert_eq!(shown(&[(0, bare), (150, Seen { picture: Picture::New, ..bare })]), [150]);
        assert_eq!(shown(&[(0, bare), (450, bare)]), [450]);
        assert_eq!(shown(&[(0, Seen { over: false, ..bare })]), [0], "nothing else is there meanwhile");
    }
    #[test]
    fn skipping_does_not_start_the_wait_again() {
        assert_eq!(shown(&[(0, LATE), (200, LATE), (400, LATE), (460, LATE), (500, LATE), (900, LATE), (960, LATE)]), [460, 960]);
    }
    #[test]
    fn it_looks_often_and_never_past_the_end() {
        let (t0, mut p) = (Instant::now(), Patience::default());
        assert_eq!(p.wait(t0, &LATE), Some(LOOK));
        assert_eq!(p.wait(t0 + Duration::from_millis(400), &LATE), Some(Duration::from_millis(50)));
    }
}
