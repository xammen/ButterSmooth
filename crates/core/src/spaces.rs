// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Workspaces: an arrangement of windows with a name. And whether one is worth suggesting, because the same apps have been
//! open together for days.
use crate::date::Date;
use crate::places::Stands;
use crate::resume::{Arrangement, Noted};
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// So many signs there are to choose from; `views/spaces.rs` has them.
pub const SIGNS: usize = 10;
/// More than nine have no key, and nobody finds their way among them.
pub const MOST: usize = 9;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub id: u64,
    pub name: String,
    pub sign: usize,
    pub what: Arrangement,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spaces {
    pub all: Vec<Space>,
    /// The one that was opened or saved last.
    pub here: Option<u64>,
    /// The sign-in that was of: after a restart none of them is open.
    pub session: String,
    pub days: Days,
}
impl Spaces {
    pub fn get(&self, id: u64) -> Option<&Space> {
        self.all.iter().find(|s| s.id == id)
    }
    /// A name nobody has yet: what somebody typed, or else one with a number.
    pub fn free_name(&self, typed: &str, plain: &str) -> String {
        let typed = typed.trim();
        let base = if typed.is_empty() { plain } else { typed };
        let taken = |n: &str| self.all.iter().any(|s| s.name.to_lowercase() == n.to_lowercase());
        if !taken(base) {
            return base.chars().take(40).collect();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !taken(n)).unwrap()
    }
    /// The next sign that is not used yet.
    pub fn free_sign(&self) -> usize {
        (0..SIGNS).find(|s| !self.all.iter().any(|x| x.sign == *s)).unwrap_or(0)
    }
    /// `None`: there are enough of them, or nothing is in it.
    pub fn save(&mut self, name: &str, plain: &str, sign: usize, what: Arrangement) -> Option<u64> {
        if self.all.len() >= MOST || what.windows.is_empty() {
            return None;
        }
        let id = self.all.iter().map(|s| s.id).max().unwrap_or(0).max(self.here.unwrap_or(0)) + 1;
        self.all.push(Space { id, name: self.free_name(name, plain), sign: sign % SIGNS, what });
        self.here = Some(id);
        Some(id)
    }
    /// Another name and another sign for it. Without a name it goes by the one of its sign.
    pub fn rename(&mut self, id: u64, name: &str, plain: &str, sign: usize) -> bool {
        let Some(i) = self.all.iter().position(|s| s.id == id) else { return false };
        // Its own name is not taken.
        let mut s = self.all.remove(i);
        (s.name, s.sign) = (self.free_name(name, plain), sign % SIGNS);
        self.all.insert(i, s);
        true
    }
    /// What is open now takes the place of what was in it. Apps somebody added by hand stay, open or not.
    pub fn update(&mut self, id: u64, mut what: Arrangement) -> bool {
        let Some(s) = self.all.iter_mut().find(|s| s.id == id).filter(|_| !what.windows.is_empty()) else { return false };
        let added = s.what.windows.iter().filter(|w| w.place.is_none() && !what.windows.iter().any(|n| n.app == w.app)).cloned().collect::<Vec<_>>();
        what.windows.extend(added);
        s.what = what;
        self.here = Some(id);
        true
    }
    /// Returns it with its place in the list, so that it can come back there.
    pub fn delete(&mut self, id: u64) -> Option<(usize, Space)> {
        let i = self.all.iter().position(|s| s.id == id)?;
        self.here = self.here.filter(|h| *h != id);
        Some((i, self.all.remove(i)))
    }
    pub fn put_back(&mut self, (i, s): (usize, Space)) {
        self.all.insert(i.min(self.all.len()), s);
    }
}

/// An app for a workspace that has no window now.
pub fn chosen(app: &str, name: &str, exe: &str) -> Noted {
    Noted { app: app.into(), name: name.into(), exe: exe.into(), ..Default::default() }
}

/// Which apps were open together, day by day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Days {
    /// Day → a set of apps → for how many minutes.
    seen: BTreeMap<String, BTreeMap<String, u32>>,
    /// Sets that were suggested once.
    told: Vec<String>,
    no: u32,
}
/// Between two apps of a set, which is written as one word.
const COMMA: char = '\u{1f}';
fn set(apps: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = apps.iter().map(|a| a.to_string()).collect();
    v.sort();
    v.dedup();
    v
}
/// How much two sets have in common, from 0 to 1.
fn alike(a: &[&str], b: &[&str]) -> f32 {
    let both = a.iter().filter(|x| b.contains(x)).count();
    both as f32 / (a.len() + b.len() - both).max(1) as f32
}
impl Days {
    /// With fewer apps a workspace saves nobody any time.
    const LEAST: usize = 3;
    /// It has to be so on so many days that somebody was here.
    const DAYS: usize = 4;
    /// And for so many minutes on each of them.
    const MINUTES: u32 = 30;
    /// A weekend may lie between two of them, but no holiday.
    const GAP: i64 = 4;

    pub fn add(&mut self, day: Date, apps: &[&str], minutes: u32) {
        let s = set(apps);
        // With twenty windows open nobody has chosen anything.
        if (Self::LEAST..=8).contains(&s.len()) && minutes > 0 {
            *self.seen.entry(day.key()).or_default().entry(s.join(&COMMA.to_string())).or_default() += minutes;
        }
        let oldest = day.add(-20).key();
        self.seen.retain(|k, _| *k >= oldest);
    }
    /// The set of a day that was there the longest.
    fn main(day: &BTreeMap<String, u32>) -> Option<Vec<&str>> {
        day.iter().filter(|d| *d.1 >= Self::MINUTES).max_by_key(|d| d.1).map(|d| d.0.split(COMMA).collect())
    }
    /// The apps that have been together for days and could be a workspace, if there is one worth a word. Never the same twice,
    /// and after two times no nobody is asked any more.
    pub fn suggest(&self, today: Date, spaces: &[Space]) -> Option<Vec<String>> {
        if self.no >= 2 || spaces.len() >= MOST {
            return None;
        }
        let last: Vec<(&String, Vec<&str>)> = self.seen.iter().rev().filter_map(|(k, d)| Some((k, Self::main(d)?))).take(Self::DAYS).collect();
        if last.len() < Self::DAYS || *last[0].0 != today.key() {
            return None;
        }
        let days: Vec<Date> = last.iter().filter_map(|d| Date::parse(d.0)).collect();
        if days.len() < Self::DAYS || days.windows(2).any(|d| d[1].add(Self::GAP) < d[0]) {
            return None;
        }
        // What was there on every one of them.
        let core: Vec<&str> = last[0].1.iter().copied().filter(|a| last.iter().all(|d| d.1.contains(a))).collect();
        if core.len() < Self::LEAST || last.iter().any(|d| alike(&core, &d.1) < 0.6) {
            return None;
        }
        let near = |other: &[&str]| alike(&core, other) >= 0.6;
        let known = spaces.iter().any(|s| near(&s.what.apps().iter().map(|w| w.app.as_str()).collect::<Vec<_>>()));
        let told = self.told.iter().any(|t| near(&t.split(COMMA).collect::<Vec<_>>()));
        (!known && !told).then(|| core.iter().map(|a| a.to_string()).collect())
    }
    pub fn told(&mut self, apps: &[String]) {
        self.told.push(set(&apps.iter().map(|a| a.as_str()).collect::<Vec<_>>()).join(&COMMA.to_string()));
    }
    pub fn answered(&mut self, yes: bool) {
        self.no = if yes { 0 } else { self.no + 1 };
    }
}

/// A small picture of the screens with the windows on them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sketch {
    pub screens: Vec<Rect>,
    /// The number of the window, and where it is; from back to front. What is minimised is not on it.
    pub windows: Vec<(usize, Rect)>,
}
/// How it fits into `room`, with `gap` between the screens.
pub fn sketch(a: &Arrangement, room: Rect, gap: f32) -> Sketch {
    let all = a.screens.iter().map(|s| s.all);
    let Some((l, t, r, b)) = all.map(|s| (s.x, s.y, s.right(), s.bottom())).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))) else { return Sketch::default() };
    let k = (room.w / (r - l).max(1) as f32).min(room.h / (b - t).max(1) as f32);
    let (w, h) = ((r - l) as f32 * k, (b - t) as f32 * k);
    let (ox, oy) = (room.x + (room.w - w) / 2.0, room.y + (room.h - h) / 2.0);
    let place = |x: i32, y: i32, w: i32, h: i32| rect(ox + (x - l) as f32 * k, oy + (y - t) as f32 * k, w as f32 * k, h as f32 * k);
    let screens: Vec<Rect> = a.screens.iter().map(|s| place(s.all.x, s.all.y, s.all.w, s.all.h).inset(gap / 2.0, gap / 2.0)).collect();
    let one = |(i, w): (usize, &Noted)| {
        let p = w.place.filter(|p| p.stands != Stands::Minimised)?;
        let (s, on) = (a.screens.get(p.screen)?, screens.get(p.screen)?);
        let at = if p.stands == Stands::Maximised { s.work } else { p.at.by(s.all.x, s.all.y) };
        let r = place(at.x, at.y, at.w, at.h).inset(gap / 2.0, gap / 2.0);
        // Never over the edge of its screen, and never too small to be seen.
        let (x, y) = (r.x.min(on.right() - 6.0).max(on.x), r.y.min(on.bottom() - 6.0).max(on.y));
        let r = rect(x, y, (r.right().min(on.right()) - x).max(6.0), (r.bottom().min(on.bottom()) - y).max(6.0));
        Some((i, r))
    };
    let mut windows: Vec<(usize, Rect)> = a.windows.iter().enumerate().filter_map(one).collect();
    windows.reverse();
    Sketch { screens, windows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::{area, Place, Screen};
    use crate::resume::tests::noted;

    fn with(apps: &[&str]) -> Arrangement {
        Arrangement { windows: apps.iter().map(|a| noted(a)).collect(), ..Default::default() }
    }

    #[test]
    fn a_tiny_screen_beside_large_ones_is_drawn_too() {
        let screen = |x, w, h| Screen { all: area(x, 0, w, h), work: area(x, 0, w, h), ..Default::default() };
        let mut a = with(&["A"]);
        a.screens = vec![screen(0, 640, 480), screen(640, 7680, 4320), screen(8320, 7680, 4320)];
        a.windows[0].place = Some(Place { screen: 0, at: area(0, 0, 640, 480), ..Default::default() });
        assert_eq!(sketch(&a, rect(0.0, 0.0, 160.0, 84.0), 2.0).windows.len(), 1);
    }
    #[test]
    fn saving_updating_and_deleting() {
        let mut s = Spaces::default();
        assert_eq!(s.save("Work", "Workspace", 0, Arrangement::default()), None, "nothing is open");
        let a = s.save(" Work ", "Workspace", 1, with(&["A", "B"])).unwrap();
        let b = s.save("work", "Workspace", 12, with(&["C"])).unwrap();
        let c = s.save("", "Workspace", 0, with(&["C"])).unwrap();
        assert_eq!(s.all.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Work", "work 2", "Workspace"]);
        assert_eq!((s.get(b).unwrap().sign, s.here), (2, Some(c)));
        // What somebody added stays when the rest is brought up to date.
        s.all[0].what.windows.push(chosen("Spotify", "Spotify", ""));
        assert!(s.update(a, with(&["A", "D"])));
        assert_eq!(s.get(a).unwrap().what.windows.iter().map(|w| w.app.as_str()).collect::<Vec<_>>(), ["A", "D", "Spotify"]);
        assert!(!s.update(a, Arrangement::default()) && !s.update(99, with(&["A"])));
        let gone = s.delete(a).unwrap();
        assert_eq!((s.all.len(), s.here), (2, None));
        s.put_back(gone);
        assert_eq!(s.all[0].id, a);
        assert!(s.delete(77).is_none());
        assert!(s.rename(a, "work", "Workspace", 3) && !s.rename(77, "", "", 0));
        assert_eq!((&s.all[0].name[..], s.all[0].sign), ("work", 3));
        assert!(s.rename(a, "WORK 2", "Workspace", 3));
        assert_eq!(s.all[0].name, "WORK 2 2");
    }
    #[test]
    fn there_are_never_more_than_there_are_keys() {
        let mut s = Spaces::default();
        let saved = (0..12).filter(|_| s.save("", "Workspace", 0, with(&["A"])).is_some()).count();
        assert_eq!(saved, MOST);
        let mut ids: Vec<_> = s.all.iter().map(|x| x.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), MOST);
    }
    #[test]
    fn a_set_that_comes_back_every_day_is_suggested_once() {
        let mut d = Days::default();
        let monday = Date::new(2026, 12, 21);
        let work = ["Code", "Edge", "Figma", "Slack"];
        for n in 0..3 {
            d.add(monday.add(n), &work, 90);
            assert_eq!(d.suggest(monday.add(n), &[]), None);
        }
        // Something else was open too on the fourth day, and for shorter another set.
        d.add(monday.add(3), &["Code", "Edge", "Figma", "Slack", "Word"], 60);
        d.add(monday.add(3), &["Doom", "Discord", "Steam"], 40);
        let s = d.suggest(monday.add(3), &[]).unwrap();
        assert_eq!(s, work);
        // There is such a workspace.
        assert_eq!(d.suggest(monday.add(3), &[Space { what: with(&work), ..Default::default() }]), None);
        d.told(&s);
        assert_eq!(d.suggest(monday.add(3), &[]), None);
    }
    #[test]
    fn a_weekend_is_no_gap_but_a_holiday_is() {
        let of = |days: &[i64]| {
            let mut d = Days::default();
            let first = Date::new(2026, 12, 1);
            days.iter().for_each(|n| d.add(first.add(*n), &["A", "B", "C"], 60));
            d.suggest(first.add(*days.last().unwrap()), &[]).is_some()
        };
        assert!(of(&[0, 1, 2, 3]) && of(&[2, 3, 6, 7]));
        assert!(!of(&[0, 1, 2]) && !of(&[0, 1, 2, 12]));
    }
    #[test]
    fn what_is_different_every_day_or_short_is_not() {
        let day = Date::new(2026, 12, 21);
        let mut d = Days::default();
        for (n, set) in [["A", "B", "C"], ["A", "D", "E"], ["F", "B", "G"], ["A", "B", "H"]].iter().enumerate() {
            d.add(day.add(n as i64), set, 200);
        }
        assert_eq!(d.suggest(day.add(3), &[]), None);
        let mut d = Days::default();
        (0..5).for_each(|n| d.add(day.add(n), &["A", "B", "C"], 10));
        assert_eq!(d.suggest(day.add(4), &[]), None, "ten minutes");
        let mut d = Days::default();
        (0..5).for_each(|n| d.add(day.add(n), &["A", "B"], 100));
        assert_eq!(d.suggest(day.add(4), &[]), None, "two apps are no workspace");
        // Whoever said no twice is left alone.
        let mut d = Days::default();
        (0..5).for_each(|n| d.add(day.add(n), &["A", "B", "C"], 100));
        assert!(d.suggest(day.add(4), &[]).is_some());
        (0..2).for_each(|_| d.answered(false));
        assert_eq!(d.suggest(day.add(4), &[]), None);
    }
    #[test]
    fn the_picture_of_it_lies_in_its_room() {
        let s = |x, y, w, h| Screen { all: area(x, y, w, h), work: area(x, y, w, h - 48), scale: 1.0, ..Default::default() };
        let at = |screen, a, stands| Noted { place: Some(Place { screen, at: a, stands, ..Default::default() }), ..noted("A") };
        let a = Arrangement {
            at: 0,
            screens: vec![s(0, 0, 2560, 1440), s(2560, 0, 2560, 1440), s(-1440, -560, 1440, 2560)],
            windows: vec![
                at(0, area(100, 100, 1200, 900), Stands::Normal),
                at(1, area(0, 0, 10, 10), Stands::Maximised),
                at(2, area(-300, 2500, 900, 900), Stands::Normal),
                at(0, area(0, 0, 9, 9), Stands::Minimised),
            ],
        };
        let room = rect(10.0, 10.0, 300.0, 100.0);
        let k = sketch(&a, room, 2.0);
        assert_eq!((k.screens.len(), k.windows.iter().map(|w| w.0).collect::<Vec<_>>()), (3, vec![2, 1, 0]));
        let within = |r: &Rect, o: &Rect| r.x >= o.x - 0.1 && r.y >= o.y - 0.1 && r.right() <= o.right() + 0.1 && r.bottom() <= o.bottom() + 0.1;
        assert!(k.screens.iter().all(|r| within(r, &room)), "{k:?}");
        assert!(k.windows.iter().zip([2, 1, 0]).all(|(w, s)| within(&w.1, &k.screens[s])), "{k:?}");
        assert_eq!(sketch(&Arrangement::default(), room, 2.0), Sketch::default());
    }
}
