// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Where windows are, in whole pixels, and where they belong when the screens are others than they were.
//! A place is always what can be seen of a window. The edges Windows adds around it to be grabbed are the business of
//! `platform/places.rs`, which knows how wide they are on each screen.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub const fn area(x: i32, y: i32, w: i32, h: i32) -> Area {
    Area { x, y, w, h }
}
impl Area {
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn by(self, x: i32, y: i32) -> Area {
        area(self.x + x, self.y + y, self.w, self.h)
    }
    /// How much of the two is common, in pixels.
    pub fn common(self, o: Area) -> i64 {
        let w = self.right().min(o.right()) - self.x.max(o.x);
        let h = self.bottom().min(o.bottom()) - self.y.max(o.y);
        w.max(0) as i64 * h.max(0) as i64
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screen {
    /// The name Windows gives this very screen on this very socket, the same after a restart.
    pub id: String,
    pub all: Area,
    /// What is left for windows.
    pub work: Area,
    pub scale: f32,
    pub main: bool,
}
impl Screen {
    /// The make of it, the same on every socket: `\\?\DISPLAY#GSM5B09#…`.
    fn make(&self) -> Option<&str> {
        self.id.split('#').nth(1)
    }
    fn upright(&self) -> bool {
        self.all.h > self.all.w
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stands {
    #[default]
    Normal,
    Maximised,
    Minimised,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// The number of the screen.
    pub screen: usize,
    /// Counted from the corner of that screen. Of a window that is maximised or minimised, where it is otherwise.
    pub at: Area,
    pub stands: Stands,
    /// It takes a part of the screen, side by side with others.
    pub snapped: bool,
    /// Minimised, it comes back maximised.
    pub large: bool,
}

/// Where a window has to go, on the desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Goal {
    pub at: Area,
    pub stands: Stands,
    pub large: bool,
    /// The screen, for one that fills it.
    pub screen: usize,
}

/// Which of the screens of `now` stands for each of those of `was`: itself; or one of the same make; or one that is as
/// large and stands the same way; or else the main one. Two may come together on one.
pub fn screens(was: &[Screen], now: &[Screen]) -> Vec<usize> {
    let main = now.iter().position(|s| s.main).unwrap_or(0);
    let mut out: Vec<Option<usize>> = vec![None; was.len()];
    let rules: [fn(&Screen, &Screen) -> bool; 5] = [
        |a, b| a.id == b.id && !a.id.is_empty(),
        |a, b| a.make().is_some() && a.make() == b.make() && (a.all.w, a.all.h) == (b.all.w, b.all.h),
        |a, b| a.main == b.main && (a.all.w, a.all.h) == (b.all.w, b.all.h),
        |a, b| (a.all.w, a.all.h) == (b.all.w, b.all.h),
        |a, b| a.main == b.main && a.upright() == b.upright(),
    ];
    for rule in rules {
        for (i, a) in was.iter().enumerate() {
            if out[i].is_none() {
                out[i] = (0..now.len()).find(|n| !out.contains(&Some(*n)) && rule(a, &now[*n]));
            }
        }
    }
    // What is left goes to a free screen that stands the same way, or else to the main one.
    for (i, a) in was.iter().enumerate() {
        if out[i].is_none() {
            out[i] = (0..now.len()).find(|n| !out.contains(&Some(*n)) && a.upright() == now[*n].upright());
        }
    }
    out.into_iter().map(|o| o.unwrap_or(main)).collect()
}

/// Of what is seen of a window at least so much has to be on the screen, or nobody gets hold of it.
const GRIP: i32 = 48;

/// Where a window goes that was at `p` on the screen `was` and belongs on `now`, which has the number `n`. On the same
/// screen that is exactly where it was.
pub fn fit(p: &Place, was: &Screen, now: &Screen, n: usize) -> Goal {
    let goal = |at: Area| Goal { at, stands: p.stands, large: p.large, screen: n };
    let same = (was.all.w, was.all.h) == (now.all.w, now.all.h) && (was.scale - now.scale).abs() < 0.001;
    // The bar may be on the other side by now, and what was put side by side fills what is left between the edges.
    let inner = |s: &Screen| (s.work.x - s.all.x, s.work.y - s.all.y, s.work.w, s.work.h);
    if same && (!p.snapped || inner(was) == inner(now)) {
        return goal(reachable(p.at.by(now.all.x, now.all.y), now));
    }
    let (w, to) = (was.work.by(-was.all.x, -was.all.y), now.work);
    if p.snapped && w.w > 0 && w.h > 0 {
        // Each edge on its own: two windows that met in the middle meet again.
        let x = |x: i32| to.x + ((x - w.x) as f64 / w.w as f64 * to.w as f64).round() as i32;
        let y = |y: i32| to.y + ((y - w.y) as f64 / w.h as f64 * to.h as f64).round() as i32;
        let (l, t, r, b) = (x(p.at.x), y(p.at.y), x(p.at.right()), y(p.at.bottom()));
        return goal(area(l, t, r - l, b - t));
    }
    // As large to the eye as before, if there is room for it, and in the same part of the screen.
    let k = if was.scale > 0.0 { now.scale / was.scale } else { 1.0 };
    let size = |v: i32, most: i32| ((v as f32 * k).round() as i32).min(most).max(1);
    let (sw, sh) = (size(p.at.w, to.w), size(p.at.h, to.h));
    // Where its middle was, from 0 at one edge to 1 at the other, counted in the room it could move in.
    let along = |v: i32, len: i32, from: i32, room: i32| if room - len > 0 { ((v - from) as f64 / (room - len) as f64).clamp(0.0, 1.0) } else { 0.5 };
    let (fx, fy) = (along(p.at.x, p.at.w, w.x, w.w), along(p.at.y, p.at.h, w.y, w.h));
    let at = |f: f64, from: i32, room: i32, len: i32| from + (f * (room - len) as f64).round() as i32;
    goal(area(at(fx, to.x, to.w, sw), at(fy, to.y, to.h, sh), sw, sh))
}
/// It may hang over an edge, where somebody left it, but its upper part has to be within reach.
fn reachable(a: Area, s: &Screen) -> Area {
    let x = a.x.min(s.all.right() - GRIP).max(s.all.x + GRIP - a.w.max(GRIP));
    let y = a.y.clamp(s.all.y, (s.all.bottom() - GRIP).max(s.all.y));
    area(x, y, a.w, a.h)
}

/// All windows of `was` on the screens of `now`.
pub fn fit_all(places: &[Option<Place>], was: &[Screen], now: &[Screen]) -> Vec<Option<Goal>> {
    let map = screens(was, now);
    let one = |p: &Option<Place>| {
        let p = p.as_ref()?;
        let (from, n) = (was.get(p.screen)?, *map.get(p.screen)?);
        Some(fit(p, from, now.get(n)?, n))
    };
    places.iter().map(one).collect()
}

/// The place of something that is `at` on the desktop: on the screen that has most of it.
pub fn place(at: Area, stands: Stands, snapped: bool, large: bool, all: &[Screen]) -> Place {
    let near = |s: &Screen| {
        let (dx, dy) = (at.x + at.w / 2 - s.all.x - s.all.w / 2, at.y + at.h / 2 - s.all.y - s.all.h / 2);
        (at.common(s.all), -(dx as i64 * dx as i64 + dy as i64 * dy as i64))
    };
    let screen = (0..all.len()).max_by_key(|n| near(&all[*n])).unwrap_or(0);
    let s = all.get(screen).map_or(Area::default(), |s| s.all);
    Place { screen, at: at.by(-s.x, -s.y), stands, snapped, large }
}

/// What the desk is made of, whatever the order: the same screens on the same sockets, as large and in the same place.
pub fn desk(all: &[Screen]) -> String {
    let mut v: Vec<String> = all.iter().map(|s| format!("{} {:?} {}", s.id, s.all, s.scale)).collect();
    v.sort();
    v.join("|")
}

/// Screens went and came back, and Windows has pushed all windows together meanwhile. Those that are not where they were
/// with these screens have to go back; what is minimised stays so.
pub fn homecoming(was: &[(isize, Goal)], now: &[(isize, Goal)]) -> Vec<(isize, Goal)> {
    let off = |a: Area, b: Area| (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.w - b.w).abs()).max((a.h - b.h).abs());
    was.iter()
        .filter(|(h, w)| {
            let Some((_, n)) = now.iter().find(|n| n.0 == *h) else { return false };
            if n.stands == Stands::Minimised || w.stands == Stands::Minimised {
                return false;
            }
            // Windows does this too, and is right most of the time.
            n.stands != w.stands || if w.stands == Stands::Maximised { n.screen != w.screen } else { off(n.at, w.at) > 1 }
        })
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: &str, x: i32, y: i32, w: i32, h: i32, scale: f32) -> Screen {
        let bar = (48.0 * scale) as i32;
        Screen { id: format!(r"\\?\DISPLAY#{id}#5&1&0&UID1"), all: area(x, y, w, h), work: area(x, y, w, h - bar), scale, main: (x, y) == (0, 0) }
    }
    /// Two wide ones and one that stands upright, each with a scale of its own.
    fn desk3() -> Vec<Screen> {
        vec![screen("AOC1", 0, 0, 2560, 1440, 1.0), screen("AOC2", 2560, 0, 2560, 1440, 1.25), screen("DEL3", -1440, -560, 1440, 2560, 1.5)]
    }
    fn at(screen: usize, a: Area) -> Place {
        Place { screen, at: a, ..Default::default() }
    }

    #[test]
    fn on_the_same_screens_all_is_where_it_was_to_the_pixel() {
        let d = desk3();
        for (n, s) in d.iter().enumerate() {
            for a in [area(0, 0, 1280, 700), area(17, 33, 801, 603), area(-9, 5, 700, 500), area(s.all.w - 100, 40, 900, 700)] {
                let seen = a.by(s.all.x, s.all.y);
                let p = Place { screen: n, at: a, ..Default::default() };
                assert_eq!(fit(&p, s, s, n).at, seen);
            }
        }
        // And what is read is what goes back.
        let read = place(area(-1400, -500, 900, 800), Stands::Normal, false, false, &d);
        assert_eq!((read.screen, read.at), (2, area(40, 60, 900, 800)));
        assert_eq!(fit(&read, &d[2], &d[2], 2).at, area(-1400, -500, 900, 800));
    }
    #[test]
    fn screens_are_found_again_wherever_they_are_now() {
        let was = desk3();
        // Another number, another place on the desktop.
        let mut now = vec![was[2].clone(), was[0].clone(), was[1].clone()];
        now[0].all.x = 5120;
        assert_eq!(screens(&was, &now), [1, 2, 0]);
        let p = at(2, area(40, 60, 900, 800));
        assert_eq!(fit_all(&[Some(p)], &was, &now)[0].unwrap().at, area(5160, -500, 900, 800));
    }
    #[test]
    fn a_screen_on_another_socket_is_known_by_its_make() {
        let was = desk3();
        let mut now = desk3();
        now[1].id = r"\\?\DISPLAY#AOC2#7&9&0&UID9".into();
        assert_eq!(screens(&was, &now), [0, 1, 2]);
        // Another make of the same size will do as well.
        now[1].id = r"\\?\DISPLAY#LG7#7&9&0&UID9".into();
        assert_eq!(screens(&was, &now), [0, 1, 2]);
    }
    #[test]
    fn with_one_screen_left_everything_is_on_it_and_within_reach() {
        let was = desk3();
        let now = vec![screen("LAP", 0, 0, 1920, 1080, 1.25)];
        assert_eq!(screens(&was, &now), [0, 0, 0]);
        let places: Vec<_> = [(0, area(1500, 800, 1000, 560)), (1, area(0, 0, 2560, 1380)), (2, area(100, 1900, 1200, 600)), (2, area(1300, 2300, 500, 400))].map(|(s, a)| Some(at(s, a))).into();
        for g in fit_all(&places, &was, &now) {
            let (a, w) = (g.unwrap().at, now[0].work);
            assert!(a.x >= w.x && a.y >= w.y && a.right() <= w.right() && a.bottom() <= w.bottom(), "{a:?} in {w:?}");
        }
    }
    #[test]
    fn halves_stay_halves_and_still_meet() {
        let (was, now) = (screen("A", 0, 0, 2560, 1440, 1.0), screen("B", 0, 0, 1921, 1080, 1.25));
        let half = |x: i32| Place { snapped: true, ..at(0, area(x, 0, 1280, 1392)) };
        let (l, r) = (fit(&half(0), &was, &now, 0).at, fit(&half(1280), &was, &now, 0).at);
        assert_eq!((l.x, l.right(), r.right()), (0, r.x, 1921));
        assert_eq!((l.h, r.h), (now.work.h, now.work.h));
        // The bar has moved to the top: the halves go under it, and a window that lies there freely does not move.
        let mut top = was.clone();
        top.work = area(0, 48, 2560, 1392);
        assert_eq!(fit(&half(0), &was, &top, 0).at, area(0, 48, 1280, 1392));
        assert_eq!(fit(&at(0, area(10, 100, 800, 600)), &was, &top, 0).at, area(10, 100, 800, 600));
    }
    #[test]
    fn a_window_is_as_large_to_the_eye_as_before() {
        let (was, now) = (screen("A", 0, 0, 2560, 1440, 1.0), screen("B", 0, 0, 3840, 2160, 1.5));
        let g = fit(&at(0, area(880, 396, 800, 600)), &was, &now, 0).at;
        assert_eq!((g.w, g.h), (1200, 900));
        assert_eq!((g.x, g.y), (1320, 594), "still in the middle");
    }
    #[test]
    fn one_nobody_could_reach_comes_back() {
        let s = screen("A", 0, 0, 2560, 1440, 1.0);
        let g = |a| fit(&at(0, a), &s, &s, 0).at;
        assert_eq!(g(area(2700, 100, 800, 600)).x, 2560 - GRIP);
        assert_eq!(g(area(-900, 100, 800, 600)).right(), GRIP);
        assert_eq!(g(area(100, -300, 800, 600)).y, 0, "its title would be above the screen");
        assert_eq!(g(area(100, 1500, 800, 600)).y, 1440 - GRIP);
    }
    #[test]
    fn how_it_stands_goes_along() {
        let s = desk3();
        let p = Place { stands: Stands::Minimised, large: true, ..at(1, area(10, 10, 800, 600)) };
        let g = fit_all(&[Some(p), None], &s, &s);
        assert_eq!((g[0].unwrap().stands, g[0].unwrap().large, g[0].unwrap().screen, g[1]), (Stands::Minimised, true, 1, None));
    }
    #[test]
    fn between_two_screens_it_belongs_to_the_one_with_most_of_it() {
        let d = desk3();
        assert_eq!(place(area(2300, 100, 800, 600), Stands::Normal, false, false, &d).screen, 1);
        assert_eq!(place(area(1900, 100, 800, 600), Stands::Normal, false, false, &d).screen, 0);
        assert_eq!(place(area(9000, 100, 800, 600), Stands::Normal, false, false, &d).screen, 1, "on none of them: the nearest");
        assert_eq!(place(area(0, 0, 10, 10), Stands::Normal, false, false, &[]).screen, 0);
    }
    #[test]
    fn a_desk_is_the_same_in_any_order() {
        let d = desk3();
        let other: Vec<_> = d.iter().rev().cloned().collect();
        assert_eq!(desk(&d), desk(&other));
        assert_ne!(desk(&d), desk(&d[..2]));
    }
    #[test]
    fn after_the_screens_are_back_only_what_is_elsewhere_moves() {
        let g = |a, stands, screen| Goal { at: a, stands, large: false, screen };
        let (n, m) = (Stands::Normal, Stands::Maximised);
        let was =
            [(1, g(area(3000, 100, 800, 600), n, 1)), (2, g(area(100, 100, 800, 600), n, 0)), (3, g(area(0, 0, 0, 0), m, 1)), (4, g(area(5, 5, 90, 90), n, 0)), (5, g(area(3000, 0, 9, 9), n, 1))];
        let now = [(1, g(area(900, 100, 800, 600), n, 0)), (2, g(area(101, 100, 800, 600), n, 0)), (3, g(area(0, 0, 0, 0), m, 0)), (4, g(area(5, 5, 90, 90), Stands::Minimised, 0))];
        assert_eq!(homecoming(&was, &now).iter().map(|h| h.0).collect::<Vec<_>>(), [1, 3]);
        assert!(homecoming(&was, &was).is_empty());
    }
}
