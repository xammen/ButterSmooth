// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The music in the bar turning into its controls: where they go. The widget keeps its width, so that nothing
//! beside it moves and no button leaves the pointer.
use crate::{rect, Rect};
use std::time::{Duration, Instant};

/// What a button of the player does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Previous,
    /// Ten seconds back, or on.
    Back,
    Play,
    Ahead,
    Next,
    Repeat,
}
/// What a player lets others do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Can {
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    pub repeat: bool,
    /// It shows a film. There one goes back a little more often than to the one before.
    pub film: bool,
}
/// So many buttons fit.
pub const MOST: usize = 4;
/// The buttons, from left to right, each with its place: 0 is where play is. There is none that does nothing, but its place
/// stays free if the next song may have it, so play stays where it is.
pub fn row(can: Can) -> (Vec<(i32, Role)>, std::ops::RangeInclusive<i32>) {
    let pair = can.previous || can.next;
    let jump = can.seek && (can.film || !pair) && !can.previous;
    let far = 1 + (jump && pair) as i32;
    let mut all = vec![];
    let mut add = |is: bool, at, role| {
        if is {
            all.push((at, role));
        }
    };
    add(can.previous, -far, Role::Previous);
    add(jump, -1, Role::Back);
    add(true, 0, Role::Play);
    add(jump, 1, Role::Ahead);
    add(can.next, far, Role::Next);
    // Films are not played over and over, and their row is full.
    let repeat = can.repeat && !(jump && pair);
    let last = if pair || jump { far } else { 0 };
    add(repeat, last + 1, Role::Repeat);
    let first = if jump && !can.previous { -1 } else { -last };
    let end = if jump && !can.next { 1 } else { last };
    (all, first..=end + repeat as i32)
}

/// Narrower than this the buttons would not fit; the widget is never narrower, pointed at or not.
pub const LEAST: f32 = 180.0;
/// From here on the widget belongs to the controls. What is before is the cover.
const LEFT: f32 = 46.0;
const RIGHT: f32 = 14.0;
const KEY: (f32, f32) = (30.0, 26.0);
/// As far apart as buttons go before they stop looking like one group.
const APART: f32 = 14.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Places {
    /// Everything right of the cover: a click there that misses must not mean the widget as a whole.
    pub area: Rect,
    pub keys: Vec<(Rect, Role)>,
    /// Where the timeline can be taken hold of, down to the edge, and the middle of what is drawn there.
    pub line: Rect,
    pub mid: f32,
}

/// The controls in a widget of `w`×`h`: the buttons in one row, the timeline below them.
pub fn places(w: f32, h: f32, can: Can) -> Places {
    let left = LEFT + shift(can.film);
    let (all, range) = row(can);
    let n = range.clone().count() as f32;
    let room = (w - left - RIGHT).max(KEY.0 * 4.0);
    // As if there were four, so nothing stands further apart because there is less.
    let gap = ((room - KEY.0 * 4.0) / 3.0).min(APART).floor();
    let from = (left + (room - KEY.0 * n - gap * (n - 1.0)) / 2.0).round();
    let top = (h / 2.0 - 18.0).round();
    let line = top + KEY.1;
    Places {
        area: rect(left - 4.0, 0.0, (w - left + 4.0).max(0.0), h),
        keys: all.into_iter().map(|(at, role)| (rect(from + (at - range.start()) as f32 * (KEY.0 + gap), top, KEY.0, KEY.1), role)).collect(),
        line: rect(left + 2.0, line, room - 4.0, h - line),
        mid: line + 5.0,
    }
}

/// Whoever misses a button by so little still means it.
pub const MISS: f32 = 3.0;
/// Where the buttons of a row answer: a little beside them too, half of the way to the next one at most, and all the way up.
/// A pointer that is pushed against the edge of the screen ends there. Below them is the timeline.
pub fn reach(keys: &[(Rect, Role)]) -> Vec<Rect> {
    let beside = |a: Option<&(Rect, Role)>, b: Option<&(Rect, Role)>| a.zip(b).map_or(MISS, |(a, b)| ((b.0.x - a.0.right()) / 2.0).clamp(0.0, MISS));
    let around = |(i, (r, _)): (usize, &(Rect, Role))| {
        let (left, right) = (beside(i.checked_sub(1).and_then(|n| keys.get(n)), keys.get(i)), beside(keys.get(i), keys.get(i + 1)));
        rect(r.x - left, 0.0, left + r.w + right, r.bottom())
    };
    keys.iter().enumerate().map(around).collect()
}

/// What the pointer is on, for a place that tells more about whatever is pointed at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim<T> {
    At(T),
    /// Beside them all, but still among them.
    Between,
    Away,
}
/// Somebody whose pointer slips off the edge comes back within this.
pub const LINGER: Duration = Duration::from_millis(180);
/// From one to the next: whatever a quick hand only passes over is left out.
pub const SETTLE: Duration = Duration::from_millis(40);
/// Which of several things beside each other is told about. The first one that is pointed at is there at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointed<T> {
    shown: Option<T>,
    then: Option<(Instant, Option<T>)>,
}
impl<T> Default for Pointed<T> {
    fn default() -> Self {
        Pointed { shown: None, then: None }
    }
}
impl<T: PartialEq> Pointed<T> {
    pub fn shown(&self) -> Option<&T> {
        self.shown.as_ref()
    }
    /// When to call `tick`.
    pub fn due(&self) -> Option<Instant> {
        self.then.as_ref().map(|t| t.0)
    }
    pub fn aim(&mut self, aim: Aim<T>, now: Instant) {
        let leaving = matches!(self.then, Some((_, None)));
        match aim {
            Aim::At(x) if self.shown.as_ref().is_none_or(|s| *s == x) => (self.shown, self.then) = (Some(x), None),
            Aim::At(x) => {
                if !matches!(&self.then, Some((_, Some(t))) if *t == x) {
                    self.then = Some((now + SETTLE, Some(x)));
                }
            }
            Aim::Between if leaving => self.then = None,
            Aim::Between => {}
            Aim::Away if self.shown.is_none() => self.then = None,
            Aim::Away if leaving => {}
            Aim::Away => self.then = Some((now + LINGER, None)),
        }
    }
    pub fn tick(&mut self, now: Instant) {
        if let Some((_, x)) = self.then.take_if(|t| t.0 <= now) {
            self.shown = x;
        }
    }
}

/// What the wide widget offers on the right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tray {
    /// Nothing, and then there is no place for it either.
    Shut,
    /// So many covers.
    Slots(usize),
    /// A single playlist, with its name beside the cover.
    One,
}
/// The wide music widget. It has two zones that have nothing to do with each other. On the left is what plays: a click
/// there opens the panel. On the right is what could be played: a click on a cover plays it, and beside the covers
/// nothing happens at all. The widget is as wide whatever the song is called, so nothing moves when it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Wide {
    pub w: f32,
    pub left: Rect,
    pub cover: Rect,
    /// The words, one line of them, up to the wave.
    pub words: Rect,
    pub wave: Rect,
    /// Where the wave is while the buttons are out: before them, and smaller. The words end before it.
    pub aside: Rect,
    /// The buttons, where the wave is without them. Neither the title nor the artist moves for them.
    pub keys: Vec<(Rect, Role)>,
    /// The timeline, and where it can be taken hold of. It stays where it is when the buttons come.
    pub line: Rect,
    pub grip: Rect,
    /// Around the buttons, up to the end of the zone, and the timeline: nothing happens where not even `reach` goes, but whoever
    /// is as close as that does not want a panel.
    pub guard: [Rect; 2],
    /// Another player that is there too, between the zones: a small sign that brings it here.
    pub other: Option<Rect>,
    /// The rest.
    pub right: Rect,
    pub slots: Vec<Rect>,
    /// The name of a single playlist.
    pub name: Option<Rect>,
}
/// The side of a cover: of the song that plays, and of those that wait. Spotify wants them whole and with corners of 4.
pub const COVER: f32 = 30.0;
/// The picture of a film has a place of its own shape.
pub const FILM: (f32, f32) = (48.0, 27.0);
/// How much further on everything after the picture begins then.
pub fn shift(film: bool) -> f32 {
    if film {
        FILM.0 - COVER
    } else {
        0.0
    }
}
/// The picture of what plays, in a widget so high.
pub fn cover(h: f32, film: bool) -> Rect {
    let (w, tall) = if film { FILM } else { (COVER, COVER) };
    // Half a pixel up or down would blur it.
    rect(8.0, ((h - tall) / 2.0).round(), w, tall)
}
/// How the line is shared between a title of `title` and what it is by, `sub`: as much as they need, and if that is too
/// much, most of it for the title.
pub fn share(title: f32, sub: f32, room: f32) -> (f32, f32) {
    let sub = sub.min((room - title).max(room * 0.32)).floor();
    (title.min(room - sub), sub)
}
pub const SLOT: f32 = 26.0;
const BETWEEN: f32 = 7.0;
/// How far one cover is from the next.
pub const PITCH: f32 = SLOT + BETWEEN;
const ZONE: f32 = 330.0;
/// How wide a button is here. They touch each other, so the signs are close and no click falls between two.
const CLOSE: f32 = 28.0;
/// So much of its size the wave keeps beside them.
pub const LESS: f32 = 0.7;
/// So much more for the words when there is nothing on the right.
const ALONE: f32 = 60.0;
/// The room for the sign of another player.
const OTHER: f32 = 32.0;
/// And after it, if it is the last.
const LAST: f32 = 4.0;
/// How far they are from the zone on the left and from the end. The space alone keeps the two zones apart.
const BEFORE: f32 = 12.0;
const AFTER: f32 = 10.0;
/// The room for the name of a single playlist, and how far it is from its cover.
const NAME: f32 = 118.0;
const BESIDE: f32 = 8.0;

/// Only the playlists, while nothing plays. They keep their size and their height, so what begins to play finds them there.
pub fn pins(h: f32, n: usize) -> Wide {
    let tray = if n == 1 { Tray::One } else { Tray::Slots(n) };
    let mut p = wide(h, tray, Can::default(), false);
    let by = AFTER - p.slots.first().map_or(0.0, |r| r.x);
    p.slots.iter_mut().chain(&mut p.name).for_each(|r| *r = r.offset(by, 0.0));
    p.w = p.name.or(p.slots.last().copied()).map_or(0.0, |r| r.right() + AFTER);
    (p.left, p.right) = (Rect::default(), rect(0.0, 0.0, p.w, h));
    p
}

/// `other`: there is another player.
pub fn wide(h: f32, tray: Tray, can: Can, other: bool) -> Wide {
    let mid = h / 2.0;
    let left = rect(0.0, 0.0, ZONE + shift(can.film) + if tray == Tray::Shut { ALONE } else { 0.0 }, h);
    let from = 48.0 + shift(can.film);
    let wave = rect(left.right() - 42.0, mid - 14.0, 26.0, 16.0);
    let line = rect(from, mid + 9.0, wave.right() - from, 3.0);
    // Every one more takes something from the title. So repeating is in the menu of the widget.
    let (all, range) = row(Can { repeat: false, ..can });
    // The last sign ends where the timeline does, with the empty edge of its button behind that.
    let first = wave.right() + 7.0 - CLOSE * range.clone().count() as f32;
    let keys: Vec<_> = all.into_iter().map(|(at, role)| (rect(first + (at - range.start()) as f32 * CLOSE, mid - 18.0, CLOSE, KEY.1), role)).collect();
    let small = (wave.w * LESS, wave.h * LESS);
    let aside = rect((first - 3.0 - small.0).floor(), wave.cy() - small.1 / 2.0, small.0, small.1);
    let sign = other.then(|| rect(left.right() + 2.0, mid - 14.0, 28.0, 28.0));
    let edge = left.right() + if other { OTHER } else { 0.0 };
    let places = match tray {
        Tray::Shut => 0,
        Tray::Slots(n) => n.min(crate::train::SLOTS),
        Tray::One => 1,
    };
    let slots: Vec<Rect> = (0..places).map(|i| rect(edge + BEFORE + i as f32 * PITCH, mid - SLOT / 2.0, SLOT, SLOT)).collect();
    let name = slots.first().filter(|_| tray == Tray::One).map(|r| rect(r.right() + BESIDE, r.y, NAME, r.h));
    let w = name.or(slots.last().copied()).map_or(edge + if other { LAST } else { 0.0 }, |r| r.right() + AFTER);
    Wide {
        w,
        left,
        cover: cover(h, can.film),
        words: rect(from, mid - 16.0, wave.x - 8.0 - from, 20.0),
        wave,
        aside,
        guard: [rect(first - MISS, 0.0, left.right() - first + MISS, h), rect(from - 8.0, mid + 6.0, line.w + 16.0, h - mid - 6.0)],
        keys,
        grip: rect(from - 2.0, mid + 8.0, line.w + 4.0, h - mid - 8.0),
        line,
        other: sign,
        right: rect(edge, 0.0, w - edge, h),
        name,
        slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playlists_alone_stand_where_they_do_beside_the_music() {
        for h in [40.0, 46.0] {
            for n in 1..=3 {
                let p = pins(h, n);
                let beside = wide(h, if n == 1 { Tray::One } else { Tray::Slots(n) }, Can::default(), false);
                assert_eq!(p.slots.len(), beside.slots.len());
                assert!(p.slots.iter().zip(&beside.slots).all(|(a, b)| (a.y, a.w, a.h) == (b.y, b.w, b.h)));
                assert!(p.slots.iter().all(|r| r.x >= 0.0 && r.right() <= p.w) && p.w < beside.w, "{p:?}");
            }
        }
    }
    #[test]
    fn the_two_zones_have_nothing_in_common() {
        for (h, can, other) in [40.0, 46.0].into_iter().flat_map(|h| all_that_can().into_iter().flat_map(move |c| [(h, c, false), (h, c, true)])) {
            for tray in [Tray::Shut, Tray::Slots(1), Tray::Slots(2), Tray::Slots(3), Tray::One] {
                let p = wide(h, tray, can, other);
                assert_eq!((p.left.right() + if other { 32.0 } else { 0.0 }, p.right.right()), (p.right.x, p.w), "together they are all of it");
                assert!(p.other.map_or(!other, |o| other && o.x > p.left.right() && o.right() < p.right.x && o.y >= 4.0));
                let mine = [p.cover, p.words, p.wave, p.aside, p.line, p.grip].into_iter().chain(p.keys.iter().map(|k| k.0)).chain(p.guard);
                assert!(mine.into_iter().all(|r| r.x >= 0.0 && r.right() <= p.left.right() && r.y >= 0.0 && r.bottom() <= h), "{p:?}");
                for r in p.slots.iter().chain(&p.name) {
                    assert!(r.x >= p.right.x + 12.0 && r.right() <= p.w - 10.0 && r.y >= 2.0 && r.bottom() <= h - 2.0, "{r:?} in {tray:?}");
                }
                for s in p.slots.windows(2) {
                    assert_eq!(s[1].x - s[0].x, PITCH);
                }
                assert!(p.name.is_none_or(|n| n.x > p.slots[0].right() && n.w > 50.0));
                // Nothing in the left zone lies on anything else.
                assert!(p.cover.right() < p.words.x && p.words.right() <= p.wave.x && p.words.bottom() < p.line.y && p.wave.bottom() < p.line.y);
                assert!(p.keys.iter().all(|k| k.0.bottom() <= p.grip.y && p.guard[0].contains(k.0.x, k.0.y)));
                // Each button answers a little around itself and up to the edge, never where another one or the timeline does.
                let reach = reach(&p.keys);
                assert!(reach.iter().zip(&p.keys).all(|(r, k)| r.y == 0.0 && r.x <= k.0.x && r.right() >= k.0.right() && r.bottom() <= p.grip.y));
                assert!(reach.windows(2).all(|r| r[0].right() <= r[1].x));
                assert!(reach.iter().all(|r| r.x >= p.guard[0].x && r.right() <= p.left.right()), "{p:?}");
                // The wave stands before the buttons, on its line, and they end where it does without them.
                assert!(p.aside.right() <= p.guard[0].x && p.aside.cy() == p.wave.cy() && p.aside.x < p.wave.x);
                assert!(p.keys.windows(2).all(|k| k[0].0.right() <= k[1].0.x) && p.cover.w / p.cover.h == if can.film { 16.0 / 9.0 } else { 1.0 });
                assert!(p.grip.contains(p.line.x, p.line.cy()) && p.grip.contains(p.line.right() - 0.1, h - 0.1));
                // With the buttons out most of a title can still be read, and leads to the panel. Nothing after it does.
                assert!(p.aside.x - p.words.x >= if can.film { 135.0 } else { 160.0 } && p.guard[0].right() == p.left.right(), "{p:?}");
                // With nothing on the right there is more room for the words.
                assert!((p.words.w > 250.0) == (tray == Tray::Shut));
            }
        }
    }
    /// Every player there could be.
    fn all_that_can() -> Vec<Can> {
        let bit = |i: u32, n: u32| i >> n & 1 == 1;
        (0..32).map(|i| Can { previous: bit(i, 0), next: bit(i, 1), seek: bit(i, 2), repeat: bit(i, 3), film: bit(i, 4) }).collect()
    }
    #[test]
    fn there_is_a_button_for_what_can_be_done_and_none_else() {
        use Role::*;
        let roles = |can| row(can).0.into_iter().map(|r| r.1).collect::<Vec<_>>();
        let spotify = Can { previous: true, next: true, seek: true, repeat: true, film: false };
        assert_eq!(roles(spotify), [Previous, Play, Next, Repeat]);
        // A video, one in a list, a stream, a podcast.
        let film = Can { next: true, seek: true, film: true, ..Can::default() };
        assert_eq!(roles(film), [Back, Play, Ahead, Next]);
        assert_eq!(roles(Can { previous: true, ..film }), [Previous, Play, Next], "no room for all");
        assert_eq!(roles(Can { film: true, ..Can::default() }), [Play]);
        assert_eq!(roles(Can { seek: true, ..Can::default() }), [Back, Play, Ahead]);
        // Without a song before, play does not move.
        let (all, range) = row(Can { previous: false, ..spotify });
        assert_eq!((all[0], range), ((0, Play), -1..=2));
        for can in all_that_can() {
            let (all, range) = row(can);
            assert!(range.clone().count() <= MOST && all.windows(2).all(|w| w[0].0 < w[1].0) && all.iter().all(|a| range.contains(&a.0)), "{can:?} {all:?} {range:?}");
            assert!(
                all.contains(&(0, Play))
                    && all.iter().all(|a| match a.1 {
                        Previous => can.previous,
                        Next => can.next,
                        Repeat => can.repeat,
                        Back | Ahead => can.seek,
                        Play => true,
                    })
            );
        }
    }
    #[test]
    fn most_of_the_line_is_for_the_title() {
        assert_eq!(share(100.0, 80.0, 220.0), (100.0, 80.0));
        assert_eq!(share(400.0, 200.0, 300.0), (204.0, 96.0));
        assert_eq!(share(400.0, 40.0, 300.0), (260.0, 40.0));
        assert_eq!(share(120.0, 400.0, 300.0), (120.0, 180.0));
        assert_eq!(share(400.0, 0.0, 300.0), (300.0, 0.0));
    }
    #[test]
    fn between_two_covers_nothing_changes() {
        let (start, mut p) = (Instant::now(), Pointed::default());
        let mut go = |ms: u64, aim| {
            let now = start + Duration::from_millis(ms);
            p.tick(now);
            p.aim(aim, now);
            p.shown().copied()
        };
        assert_eq!(go(0, Aim::Between), None, "whoever comes in beside them has not pointed at any");
        assert_eq!(go(10, Aim::At(1)), Some(1), "at once");
        assert_eq!(go(400, Aim::Between), Some(1));
        assert_eq!(go(5000, Aim::At(2)), Some(1));
        assert_eq!(go(5041, Aim::At(2)), Some(2));
        // Over the next one in no time, and to rest behind it.
        assert_eq!((go(6000, Aim::At(3)), go(6010, Aim::Between), go(6050, Aim::Between)), (Some(2), Some(2), Some(3)));
        assert_eq!((go(7000, Aim::At(2)), go(7030, Aim::At(1)), go(7060, Aim::At(1)), go(7071, Aim::At(1))), (Some(3), Some(3), Some(3), Some(1)));
        // Away and back in time, and away for good.
        assert_eq!((go(8000, Aim::Away), go(8170, Aim::Between), go(9000, Aim::Between)), (Some(1), Some(1), Some(1)));
        assert_eq!((go(9100, Aim::Away), go(9200, Aim::Away), go(9281, Aim::Away)), (Some(1), Some(1), None));
        assert_eq!(p.due(), None, "and then nothing is waited for");
    }
    #[test]
    fn everything_is_inside_and_nothing_overlaps() {
        for (h, can) in [40.0, 46.0].into_iter().flat_map(|h| all_that_can().into_iter().map(move |c| (h, c))) {
            for w in [LEAST, 201.0, 233.0, 280.0, 314.0].map(|w| w + shift(can.film)) {
                let p = places(w, h, can);
                for r in p.keys.iter().map(|k| &k.0).chain([&p.line]) {
                    assert!(r.x >= p.area.x && r.right() <= w - 8.0 && r.y >= 1.0 && r.bottom() <= h, "{r:?} in {w}x{h}");
                }
                for k in p.keys.windows(2) {
                    assert!(k[0].0.right() <= k[1].0.x, "{k:?} in {w}x{h}");
                }
                assert!(p.keys.iter().all(|k| k.0.bottom() <= p.line.y));
                assert!(p.mid + 4.0 <= h && p.line.contains(100.0, h - 0.5) && p.line.w >= 110.0);
            }
        }
    }
    #[test]
    fn the_row_is_in_the_middle_of_its_line() {
        let p = places(314.0, 40.0, Can { previous: true, next: true, seek: true, repeat: true, film: false });
        assert!(((p.keys[0].0.x + p.keys[3].0.right()) / 2.0 - p.line.cx()).abs() <= 1.0);
    }
}
