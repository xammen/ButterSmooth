// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Which screen has which bar. `Bar::row` belongs to the main screen, whichever that is at the moment. Every other one is like
//! it, or has a row of its own, or no bar at all.
//!
//! A screen is known by the name Windows gives this very monitor on this very socket. Its number and its handle change with
//! every cable that is pulled.
use crate::config::{Bar, Island, Others, Row, Width};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// What somebody has decided about a screen that is not the main one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnScreen {
    pub id: String,
    /// There is no bar on it.
    pub off: bool,
    /// Its own widgets. Without them it is like the main screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<Row>,
}
/// A broken one costs only itself.
pub fn known<'d, D: serde::Deserializer<'d>>(d: D) -> Result<Vec<OnScreen>, D::Error> {
    let all = toml::Value::deserialize(d)?;
    Ok(all.as_array().into_iter().flatten().filter_map(|v| v.clone().try_into().ok()).collect())
}

/// A screen that is there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plug {
    pub monitor: isize,
    /// See `platform::places::lasting`.
    pub id: String,
    pub main: bool,
}
/// What counts for a change: this screen, with all that are like the main one if it is one of those, or every screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    Here,
    Everywhere,
}

/// The apps with Start, and the clock.
static LIGHT: LazyLock<Row> = LazyLock::new(|| Row { order: vec![Island::Apps, Island::Status], ..Default::default() });

/// The make of it, the same on every socket: `\\?\DISPLAY#GSM5B09#…`.
fn make(id: &str) -> Option<&str> {
    id.split('#').nth(1).filter(|m| !m.is_empty())
}
/// As many as anybody has ever plugged in; those that were changed last stay.
const MOST: usize = 24;

impl Bar {
    /// What is known about each of the screens that are there. One that hangs on another socket is known by its make, as
    /// long as nobody else is meant; of several that are alike the first is the first.
    fn told(&self, plugs: &[Plug]) -> Vec<Option<usize>> {
        let exact = |id: &str| self.screens.iter().position(|s| s.id == id);
        let mut out: Vec<Option<usize>> = plugs.iter().map(|p| exact(&p.id)).collect();
        let mut new: Vec<usize> = (0..plugs.len()).filter(|n| out[*n].is_none()).collect();
        new.sort_by(|a, b| plugs[*a].id.cmp(&plugs[*b].id));
        for n in new {
            let Some(m) = make(&plugs[n].id) else { continue };
            let free = (0..self.screens.len()).filter(|i| make(&self.screens[*i].id) == Some(m) && !out.contains(&Some(*i)));
            out[n] = free.min_by(|a, b| self.screens[*a].id.cmp(&self.screens[*b].id));
        }
        out
    }
    fn entry(&self, plugs: &[Plug], monitor: isize) -> Option<&OnScreen> {
        let at = plugs.iter().position(|p| p.monitor == monitor)?;
        // The bar belongs to whichever is the main one. What is known about it waits until it is no longer that.
        (!plugs[at].main).then(|| self.told(plugs)[at]).flatten().map(|i| &self.screens[i])
    }
    fn is_main(plugs: &[Plug], monitor: isize) -> bool {
        plugs.iter().find(|p| p.monitor == monitor).is_none_or(|p| p.main)
    }
    /// The widgets of a screen.
    pub fn row_on(&self, plugs: &[Plug], monitor: isize) -> &Row {
        if self.screens.is_empty() && self.others == Others::Same || Self::is_main(plugs, monitor) {
            return &self.row;
        }
        match self.entry(plugs, monitor) {
            Some(e) => e.own.as_ref().unwrap_or(&self.row),
            None if self.others == Others::Light => &LIGHT,
            None => &self.row,
        }
    }
    /// It is not the main one and does as that does.
    pub fn follows(&self, plugs: &[Plug], monitor: isize) -> bool {
        !Self::is_main(plugs, monitor) && std::ptr::eq(self.row_on(plugs, monitor), &self.row)
    }
    /// Is there to be a bar? The main screen always has one, or nobody would get back to the settings.
    pub fn on(&self, plugs: &[Plug], monitor: isize) -> bool {
        Self::is_main(plugs, monitor) || self.all_screens && !self.entry(plugs, monitor).is_some_and(|e| e.off)
    }
    /// What is known about this screen, to be changed. From now on it is known by the socket it is on.
    fn note(&mut self, plugs: &[Plug], monitor: isize) -> Option<&mut OnScreen> {
        let at = plugs.iter().position(|p| p.monitor == monitor && !p.main)?;
        let told = self.told(plugs);
        let rule = (self.others == Others::Light).then(|| LIGHT.clone());
        // One just like it is written down as well. Or it would be taken for this one as soon as this one is unplugged.
        let twins = plugs.iter().zip(&told).filter(|(p, t)| t.is_none() && !p.main && p.id != plugs[at].id && make(&p.id).is_some() && make(&p.id) == make(&plugs[at].id));
        let twins: Vec<OnScreen> = twins.map(|(p, _)| OnScreen { id: p.id.clone(), own: rule.clone(), off: false }).collect();
        let own = match told[at] {
            Some(i) => self.screens.remove(i),
            None => OnScreen { own: rule, ..Default::default() },
        };
        self.screens.extend(twins);
        self.screens.push(OnScreen { id: plugs[at].id.clone(), ..own });
        self.screens.last_mut()
    }
    /// Changes the widgets of this screen, or of every one. Another screen gets a row of its own with its first change.
    pub fn arrange(&mut self, plugs: &[Plug], monitor: isize, reach: Reach, f: impl Fn(&mut Row)) {
        if reach == Reach::Everywhere {
            // Each of those that are there and have only the rule keeps it, and what is changed.
            if self.others == Others::Light {
                plugs.iter().for_each(|p| _ = self.note(plugs, p.monitor));
            }
            self.on_main(&f);
            self.screens.iter_mut().filter_map(|s| s.own.as_mut()).for_each(|r| {
                f(r);
                r.repair(false);
            });
        } else if Self::is_main(plugs, monitor) {
            self.on_main(&f);
        } else {
            let mut row = self.row_on(plugs, monitor).clone();
            let was = row.clone();
            f(&mut row);
            row.repair(false);
            if row != was {
                if let Some(e) = self.note(plugs, monitor) {
                    e.own = Some(row);
                }
            }
        }
    }
    /// The main one keeps its music, and where it was.
    fn on_main(&mut self, f: &impl Fn(&mut Row)) {
        let was = self.row.clone();
        f(&mut self.row);
        if was.has(Island::Music) && !self.row.has(Island::Music) {
            self.row = was;
        }
        self.row.repair(true);
    }
    /// Back to what the main screen has.
    pub fn follow(&mut self, plugs: &[Plug], monitor: isize) {
        if let Some(e) = self.note(plugs, monitor) {
            e.own = None;
        }
    }
    /// It keeps what it has, whatever happens on the main screen from now on.
    pub fn part_from(&mut self, plugs: &[Plug], monitor: isize) {
        let row = self.row_on(plugs, monitor).clone();
        if let Some(e) = self.note(plugs, monitor) {
            e.own = Some(row);
        }
    }
    /// With a bar, or without.
    pub fn switch(&mut self, plugs: &[Plug], monitor: isize, on: bool) {
        if on && !self.all_screens {
            // Until now that was one switch for all of them.
            self.all_screens = true;
            plugs.iter().for_each(|p| {
                if let Some(e) = self.note(plugs, p.monitor) {
                    e.off = true;
                }
            });
        }
        if let Some(e) = self.note(plugs, monitor) {
            e.off = !on;
        }
    }
    /// The widgets of one screen on another as well.
    pub fn copy(&mut self, plugs: &[Plug], from: isize, to: isize) {
        let row = self.row_on(plugs, from).clone();
        if Self::is_main(plugs, to) {
            self.row = row;
            self.row.repair(true);
        } else if let Some(e) = self.note(plugs, to) {
            e.own = Some(row);
        }
    }
    /// Only here: every other screen goes without it. Those that were like the main one have a bar of their own then.
    pub fn only_on(&mut self, plugs: &[Plug], monitor: isize, i: Island) {
        for p in plugs.iter().filter(|p| p.monitor != monitor && !p.main) {
            self.arrange(plugs, p.monitor, Reach::Here, |r| r.take_off(i));
        }
    }
    /// The apps and the clock are enough for the others, also for those that are still to come.
    pub fn lighten(&mut self, plugs: &[Plug]) {
        (self.others, self.others_offered) = (Others::Light, true);
        let light = self.light_row();
        for p in plugs.iter().filter(|p| !p.main) {
            if let Some(e) = self.note(plugs, p.monitor) {
                e.own = Some(light.clone());
            }
        }
    }
    /// They stand where they do on the main one.
    fn light_row(&self) -> Row {
        let zones = self.row.zones.iter().filter(|z| LIGHT.has(*z.0)).map(|(i, z)| (*i, *z)).collect();
        let mut row = Row { zones, ..LIGHT.clone() };
        row.tidy();
        row
    }
    /// The same for one of them.
    pub fn lighten_one(&mut self, plugs: &[Plug], monitor: isize) {
        let light = self.light_row();
        if let Some(e) = self.note(plugs, monitor) {
            e.own = Some(light);
        }
    }
    /// The screen on which to ask whether the others could do with less: all of them are still like the main one, and that
    /// has more than they would keep. Whoever has begun to arrange them knows about it already.
    pub fn could_be_lighter(&self, plugs: &[Plug]) -> Option<isize> {
        let others = || plugs.iter().filter(|p| !p.main);
        let main = plugs.iter().find(|p| p.main)?.monitor;
        let alike = self.others == Others::Same && others().all(|p| self.follows(plugs, p.monitor));
        others().find(|p| alike && !self.light(plugs, main) && self.on(plugs, p.monitor)).map(|p| p.monitor)
    }
    /// There is nothing on it but the apps and the clock.
    pub fn light(&self, plugs: &[Plug], monitor: isize) -> bool {
        self.row_on(plugs, monitor).order.iter().all(|i| matches!(i, Island::Apps | Island::Status | Island::Start))
    }
    /// Whether one of these screens shows it.
    pub fn anywhere(&self, plugs: &[Plug], i: Island) -> bool {
        self.row.has(i) || plugs.iter().any(|p| self.on(plugs, p.monitor) && self.row_on(plugs, p.monitor).has(i))
    }
    pub(crate) fn repair_screens(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.screens.retain(|s| !s.id.is_empty() && seen.insert(s.id.clone()));
        let over = self.screens.len().saturating_sub(MOST);
        self.screens.drain(..over);
        self.screens.iter_mut().filter_map(|s| s.own.as_mut()).for_each(|r| r.repair(false));
    }
}

impl Row {
    /// Like `remove`, but the music goes as well: only the main screen has to keep it, and there it comes back by itself.
    pub fn take_off(&mut self, i: Island) {
        if i == Island::Music {
            self.order.retain(|o| *o != i);
            self.tidy();
        }
        self.remove(i);
    }
    /// Moves a widget, with all it is joined with, in front of `next`, or to the end. A row where one of them is missing is left
    /// alone.
    pub fn put_before(&mut self, who: Island, next: Option<Island>) {
        let moving = self.mates(who);
        if !self.has(who) || next.is_some_and(|n| moving.contains(&n) || !self.has(n)) {
            return;
        }
        // Never into the middle of what is joined.
        let next = next.map(|n| self.mates(n)[0]);
        self.order.retain(|o| !moving.contains(o));
        let at = next.and_then(|n| self.order.iter().position(|o| *o == n)).unwrap_or(self.order.len());
        self.order.splice(at..at, moving.iter().copied());
        // In front of one of another group it belongs to that one.
        if let Some(z) = next.map(|n| self.zone(n)) {
            moving.into_iter().for_each(|i| self.set_zone(i, z));
        }
        self.tidy();
    }
    /// Another size, for those that have it.
    pub fn size(&mut self, i: Island, w: Width) {
        if self.has(i) {
            self.resize(i, w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use Island::*;

    fn id(make: &str, uid: u32) -> String {
        format!(r"\\?\DISPLAY#{make}#5&1&0&UID{uid}#{{e6f07b5f}}")
    }
    fn plug(monitor: isize, id: String) -> Plug {
        Plug { monitor, id, main: monitor == 1 }
    }
    /// Three screens, the last two of one make.
    fn desk() -> Vec<Plug> {
        vec![plug(1, id("AOC1", 1)), plug(2, id("DEL3", 2)), plug(3, id("DEL3", 3))]
    }
    fn bar() -> Bar {
        let mut c = Config::default();
        c.bar.order = vec![Apps, Memory, Cpu, Music, System, Status];
        c.bar
    }
    fn on(b: &Bar, p: &[Plug], m: isize) -> Vec<Island> {
        b.row_on(p, m).order.clone()
    }
    /// The upright one shows only a few things, the other one is like the main screen.
    fn mine() -> Bar {
        let mut b = bar();
        b.arrange(&desk(), 3, Reach::Here, |r| {
            [Memory, Cpu, Music, System].into_iter().for_each(|i| r.take_off(i));
        });
        b
    }

    #[test]
    fn a_file_from_before_is_the_same_bar_everywhere() {
        let c = Config::parse("[bar]\norder = [\"cpu\", \"apps\", \"pill\", \"system\", \"status\"]\njoined = [[\"system\", \"status\"]]\nicon_size = 24.0\n[bar.sizes]\npill = \"wide\"");
        assert_eq!((&c.bar.order[..], c.bar.width(Music), c.bar.joined.len(), c.bar.icon_size), (&[Cpu, Apps, Music, System, Status][..], Width::Wide, 1, 24.0));
        for p in desk() {
            assert!(std::ptr::eq(c.bar.row_on(&desk(), p.monitor), &c.bar.row) && c.bar.on(&desk(), p.monitor));
        }
        assert!(!c.bar.others_offered && c.bar.others == Others::Same && c.bar.screens.is_empty());
        // One screen only, as it was.
        let c = Config::parse("[bar]\nall_screens = false");
        assert_eq!(desk().iter().map(|p| c.bar.on(&desk(), p.monitor)).collect::<Vec<_>>(), [true, false, false]);
    }
    #[test]
    fn it_is_written_and_read_again() {
        let mut c = Config { bar: mine(), ..Default::default() };
        c.bar.arrange(&desk(), 2, Reach::Here, |r| {
            r.size(Memory, Width::Wide);
            r.join(Cpu, Memory, true);
        });
        c.bar.switch(&desk(), 3, false);
        c.bar.others = Others::Light;
        let text = toml::to_string_pretty(&c).unwrap();
        assert_eq!(Config::parse(&text), c, "{text}");
        // What is odd about one costs only that one.
        let odd = text.replacen("off = true", "off = \"maybe\"", 1);
        let back = Config::parse(&odd);
        assert_eq!((back.bar.screens.len(), back.bar.order.len()), (1, 6), "{odd}");
        let c = Config::parse("[bar]\nscreens = 7\nothers = \"none\"\nicon_size = 30.0");
        assert_eq!((c.bar.screens.len(), c.bar.others, c.bar.icon_size), (0, Others::Same, 30.0));
        let c = Config::parse("[[bar.screens]]\nid = \"a\"\n[bar.screens.own]\norder = [\"cpu\", \"cpu\", \"later\"]");
        assert_eq!(c.bar.screens[0].own.as_ref().unwrap().order, [Status, Cpu, Apps], "never without the way to Start and to the clock");
    }
    #[test]
    fn one_screen_is_changed_and_the_others_are_not() {
        let (b, p) = (mine(), desk());
        assert_eq!((on(&b, &p, 1), on(&b, &p, 2), on(&b, &p, 3)), (bar().order.clone(), bar().order.clone(), vec![Apps, Status]));
        assert!(b.follows(&p, 2) && !b.follows(&p, 3) && !b.follows(&p, 1));
        // What happens on the main one happens on those that are like it.
        let mut b = mine();
        b.arrange(&p, 1, Reach::Here, |r| r.take_off(Cpu));
        assert_eq!((on(&b, &p, 2).contains(&Cpu), on(&b, &p, 3)), (false, vec![Apps, Status]));
        b.follow(&p, 3);
        assert_eq!(on(&b, &p, 3), on(&b, &p, 1));
        // Nothing done is no reason to go another way.
        b.arrange(&p, 2, Reach::Here, |r| r.take_off(Disk));
        assert!(b.follows(&p, 2));
        b.part_from(&p, 2);
        assert!(!b.follows(&p, 2) && on(&b, &p, 2) == on(&b, &p, 1));
    }
    #[test]
    fn whoever_has_never_touched_the_others_is_asked_about_them() {
        let p = desk();
        assert_eq!((bar().could_be_lighter(&p), bar().could_be_lighter(&p[..1])), (Some(2), None));
        assert_eq!(mine().could_be_lighter(&p), None);
        let mut b = bar();
        b.switch(&p, 2, false);
        assert_eq!(b.could_be_lighter(&p), Some(3), "not where there is no bar");
        b.lighten(&p);
        assert!(b.could_be_lighter(&p).is_none() && b.others_offered);
        let mut b = bar();
        b.order = vec![Apps, Status];
        assert_eq!(b.could_be_lighter(&p), None);
    }
    #[test]
    fn everywhere_is_everywhere() {
        let (mut b, p) = (mine(), desk());
        b.arrange(&p, 3, Reach::Everywhere, |r| r.add(Clips));
        assert!([1, 2, 3].iter().all(|m| on(&b, &p, *m).contains(&Clips)));
        b.arrange(&p, 3, Reach::Everywhere, |r| r.put_before(Clips, Some(Apps)));
        assert_eq!((on(&b, &p, 1)[0], on(&b, &p, 3)[0]), (Clips, Clips));
        // Where its neighbour is missing it stays where it is.
        b.arrange(&p, 1, Reach::Everywhere, |r| r.put_before(Clips, Some(Music)));
        assert_eq!((on(&b, &p, 1), on(&b, &p, 3)), (vec![Apps, Memory, Cpu, Clips, Music, System, Status], vec![Clips, Apps, Status]));
        // The main one keeps its music.
        b.follow(&p, 3);
        let was = on(&b, &p, 1);
        b.arrange(&p, 3, Reach::Everywhere, |r| r.take_off(Music));
        assert_eq!(on(&b, &p, 1), was);
        b.only_on(&p, 1, Memory);
        assert_eq!([1, 2, 3].map(|m| on(&b, &p, m).contains(&Memory)), [true, false, false]);
    }
    #[test]
    fn nobody_loses_the_clock_or_start() {
        let (mut b, p) = (bar(), desk());
        for i in Island::ALL {
            for reach in [Reach::Here, Reach::Everywhere] {
                for m in [1, 2, 3] {
                    b.arrange(&p, m, reach, |r| r.take_off(*i));
                    b.switch(&p, m, false);
                }
            }
        }
        for m in [1, 2, 3] {
            assert!([Apps, Status].iter().all(|i| on(&b, &p, m).contains(i)));
        }
        assert_eq!([1, 2, 3].map(|m| b.on(&p, m)), [true, false, false], "and there is one bar at least");
    }
    #[test]
    fn a_screen_is_known_whatever_its_number() {
        let b = mine();
        // Another order, other handles, after sleep.
        let p = vec![Plug { main: false, ..plug(70, id("DEL3", 3)) }, Plug { main: true, ..plug(71, id("AOC1", 1)) }, plug(72, id("DEL3", 2))];
        assert_eq!((on(&b, &p, 70), b.follows(&p, 72)), (vec![Apps, Status], true));
        // Gone, and there again.
        assert_eq!(on(&b, &desk()[..2], 2), bar().order);
        assert_eq!(on(&b, &desk(), 3), [Apps, Status]);
    }
    #[test]
    fn two_that_are_alike_keep_their_own() {
        let (mut b, p) = (mine(), desk());
        b.arrange(&p, 2, Reach::Here, |r| r.take_off(Cpu));
        assert_eq!((on(&b, &p, 2).len(), on(&b, &p, 3).len()), (5, 2));
        // On other sockets both, the first is still the first.
        let q = vec![p[0].clone(), plug(2, id("DEL3", 12)), plug(3, id("DEL3", 13))];
        assert_eq!((on(&b, &q, 2).len(), on(&b, &q, 3).len()), (5, 2));
        // One of them moves: the other is known for sure, so it is this one.
        let q = vec![p[0].clone(), p[1].clone(), plug(3, id("DEL3", 1))];
        assert_eq!((on(&b, &q, 2).len(), on(&b, &q, 3).len()), (5, 2));
        // Changed there, it is known by the new socket, once.
        b.arrange(&q, 3, Reach::Here, |r| r.add(Clips));
        assert_eq!((b.screens.len(), on(&b, &q, 3), on(&b, &q, 2).len()), (2, vec![Apps, Status, Clips], 5));
    }
    #[test]
    fn a_laptop_goes_into_a_dock_and_out_again() {
        let panel = |main| Plug { main, ..plug(9, id("BOE1", 7)) };
        let docked = vec![Plug { main: true, ..plug(1, id("AOC1", 1)) }, panel(false)];
        let mut b = bar();
        b.arrange(&docked, 9, Reach::Here, |r| r.take_off(Cpu));
        b.switch(&docked, 9, false);
        assert!(!b.on(&docked, 9));
        // On its own it is the main screen, with all that belongs there.
        assert!(b.on(&[panel(true)], 9) && on(&b, &[panel(true)], 9) == bar().order);
        // Another dock with other sockets.
        let other = vec![Plug { main: true, ..plug(1, id("AOC1", 88)) }, Plug { id: id("BOE1", 99), ..panel(false) }];
        assert!(!b.on(&other, 9) && !on(&b, &other, 9).contains(&Cpu));
    }
    #[test]
    fn another_one_becomes_the_main_screen() {
        let b = mine();
        let main = |m: isize| desk().into_iter().map(|p| Plug { main: p.monitor == m, ..p }).collect::<Vec<_>>();
        assert_eq!((on(&b, &main(3), 3), on(&b, &main(3), 1)), (bar().order.clone(), bar().order.clone()));
        assert_eq!(on(&b, &main(1), 3), [Apps, Status], "what it had waits for it");
    }
    #[test]
    fn a_new_one_does_as_the_others() {
        let mut p = desk();
        let new = plug(4, id("NEW1", 4));
        let mut b = bar();
        p.push(new.clone());
        assert!(b.follows(&p, 4), "nothing was asked for");
        b.lighten(&desk());
        assert_eq!([1, 2, 3, 4].map(|m| on(&b, &p, m).len()), [6, 2, 2, 2]);
        assert!(b.others_offered && b.screens.len() == 2 && b.light(&p, 3) && !b.light(&p, 1));
        b.follow(&p, 4);
        assert!(b.follows(&p, 4), "one click is enough");
        // Without a name of its own it goes by its place.
        let mut q = vec![p[0].clone(), plug(5, "2560,0".into())];
        assert_eq!(on(&b, &q, 5), [Apps, Status]);
        b.arrange(&q, 5, Reach::Everywhere, |r| r.add(Clips));
        assert_eq!(on(&b, &q, 5), [Apps, Status, Clips]);
        q[1].id = "0,1440".into();
        assert_eq!(on(&b, &q, 5), [Apps, Status], "that is another one");
    }
    #[test]
    fn one_switch_for_all_becomes_one_for_each() {
        let (mut b, p) = (bar(), desk());
        b.all_screens = false;
        b.switch(&p, 3, true);
        assert_eq!([1, 2, 3].map(|m| b.on(&p, m)), [true, false, true]);
        b.switch(&p, 1, false);
        assert!(b.on(&p, 1));
        b.copy(&p, 1, 3);
        b.arrange(&p, 3, Reach::Here, |r| r.take_off(Music));
        b.copy(&p, 3, 1);
        assert!(b.has(Music) && b.has(Cpu));
    }
    #[test]
    fn what_stands_nowhere_is_nowhere() {
        let (mut b, p) = (bar(), desk());
        b.arrange(&p, 2, Reach::Here, |r| r.add(Ai));
        assert!(b.anywhere(&p, Ai) && !b.anywhere(&p, Disk) && !b.anywhere(&p[..1], Ai));
        b.switch(&p, 2, false);
        assert!(!b.anywhere(&p, Ai));
    }
    #[test]
    fn it_does_not_grow_for_ever() {
        let mut b = bar();
        for n in 0..60 {
            let p = vec![plug(1, id("AOC1", 1)), plug(2, format!("{n},0"))];
            b.switch(&p, 2, false);
            b.repair_screens();
        }
        assert!(b.screens.len() == MOST && b.screens.last().unwrap().id == "59,0");
    }
}
