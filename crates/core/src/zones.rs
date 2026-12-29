// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Left, centre and right: the three groups the widgets of a bar stand in, and where these go on a screen.
//!
//! `Row::order` stays one list from left to right. A widget is in the centre unless something else is said, so a bar from before is
//! what it was. As soon as one of them is elsewhere the bar is `spread`.
use crate::config::{Island, Row};
use crate::layout::{Item, Placed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Zone {
    Left,
    #[default]
    Centre,
    Right,
}
impl Zone {
    /// As they are on the screen.
    pub const ALL: [Zone; 3] = [Zone::Left, Zone::Centre, Zone::Right];
}

/// The arrangements that are ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    /// All in one row in the middle.
    Centre,
    /// The apps in the middle, and the clock with the icons at the right.
    Windows,
    /// The apps at the left, the music in the middle, and the rest at the right.
    Spread,
}
impl Ready {
    pub const ALL: [Ready; 3] = [Ready::Centre, Ready::Windows, Ready::Spread];
    fn zone(self, i: Island) -> Zone {
        match (self, i) {
            (Ready::Centre, _) | (Ready::Windows, Island::Apps) | (Ready::Spread, Island::Music) => Zone::Centre,
            (Ready::Windows, Island::Spaces) | (Ready::Spread, Island::Apps | Island::Spaces) => Zone::Left,
            _ => Zone::Right,
        }
    }
}

/// An odd one costs only itself.
pub fn known<'d, D: serde::Deserializer<'d>>(d: D) -> Result<BTreeMap<Island, Zone>, D::Error> {
    let all = BTreeMap::<String, toml::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(k, v)| Some((toml::Value::String(k).try_into().ok()?, v.try_into().ok()?))).collect())
}

/// Whoever is pushed this far beyond the edge of the screen belongs there, however full the bar is.
const PUSHED: f32 = 6.0;
/// By so much another group has to be nearer than the one it is in, or it would go to and fro between the two.
const STAYS: f32 = 24.0;

impl Row {
    /// Among the apps Start is where they are. The parcel of downloads, which nobody has put anywhere, is as far right as there is
    /// something.
    pub fn zone(&self, i: Island) -> Zone {
        if i == Island::Parcel {
            return self.order.last().map_or(Zone::Centre, |l| self.zone(*l));
        }
        let i = if i == Island::Start && !self.order.contains(&i) { Island::Apps } else { i };
        self.zones.get(&i).copied().unwrap_or_default()
    }
    /// Not all of them stand in the middle.
    pub fn spread(&self) -> bool {
        self.order.iter().any(|i| self.zone(*i) != Zone::Centre)
    }
    /// Where the parcel of downloads comes in. At the right end of the screen it is the first of its group, so that nothing goes aside
    /// for it; elsewhere it is the last, but the button for the desktop stays in its corner.
    pub fn parcel_at(&self) -> usize {
        if self.zone(Island::Parcel) == Zone::Right {
            return self.order.iter().position(|i| self.zone(*i) == Zone::Right).unwrap_or(0);
        }
        self.order.len() - (self.order.last() == Some(&Island::ShowDesktop)) as usize
    }
    /// Those of a group, from left to right.
    pub fn group(&self, z: Zone) -> impl DoubleEndedIterator<Item = Island> + '_ {
        self.order.iter().copied().filter(move |i| self.zone(*i) == z)
    }
    pub(crate) fn set_zone(&mut self, i: Island, z: Zone) {
        if z == Zone::Centre {
            self.zones.remove(&i);
        } else {
            self.zones.insert(i, z);
        }
    }
    /// Moves a widget, with all it is joined with, to another group. There it is the one nearest to where it was.
    pub fn stand(&mut self, who: Island, z: Zone) {
        for i in self.mates(who) {
            self.set_zone(i, z);
        }
        self.tidy();
    }
    /// One of the arrangements that are ready. What is joined stays so, and goes where the one of them goes that matters most.
    pub fn ready(&mut self, r: Ready) {
        self.zones.clear();
        for b in self.blocks() {
            let first = [Island::Apps, Island::Status, Island::System].into_iter().find(|i| b.contains(i)).unwrap_or(b[0]);
            b.iter().for_each(|i| self.set_zone(*i, r.zone(first)));
        }
        // At the end of the screen the time is the last thing, as everywhere, but for the button of the desktop in the corner.
        if r != Ready::Centre {
            for i in [Island::System, Island::Status, Island::ShowDesktop] {
                if !self.together(i, Island::Apps) {
                    self.put_before(i, None);
                }
            }
        }
        self.tidy();
    }
    /// Is this what the bar is now, whatever the order?
    pub fn is_ready(&self, r: Ready) -> bool {
        let mut other = self.clone();
        other.ready(r);
        self.order.iter().all(|i| self.zone(*i) == other.zone(*i))
    }
    /// Those of one group next to each other, the left ones first. What is joined is in one group.
    pub(crate) fn tidy_zones(&mut self) {
        self.zones.retain(|i, z| *z != Zone::Centre && *i != Island::Tools && (*i != Island::Start || self.order.contains(i)));
        for g in self.joined.clone() {
            let z = g.iter().find(|i| **i != Island::Start).map_or(Zone::Centre, |i| self.zone(*i));
            g.iter().for_each(|i| self.set_zone(*i, z));
        }
        let zones = &self.zones;
        self.order.sort_by_key(|i| zones.get(i).copied().unwrap_or_default() as u8);
    }
    /// Can it go one place further? On a bar that is spread the way goes on in the next group.
    pub fn can_shift(&self, i: Island, right: bool) -> bool {
        let Some(at) = self.order.iter().position(|o| *o == i) else { return false };
        let last = if right { at + 1 == self.order.len() } else { at == 0 };
        !last || self.spread() && self.zone(i) != if right { Zone::Right } else { Zone::Left } && !self.is_joined(i)
    }
    /// The group something is let go in with its middle at `x`, `w` wide, on a screen that is `width` wide. An empty group is where
    /// its first widget would be. `row` is what the bar shows.
    pub fn zone_at(&self, row: &[Placed<Island>], who: Island, x: f32, w: f32, width: f32) -> Zone {
        if x - w / 2.0 < -PUSHED {
            return Zone::Left;
        }
        if x + w / 2.0 > width + PUSHED {
            return Zone::Right;
        }
        // Its own place counts as well, or it would leave a full bar at the first touch.
        let far = |z: Zone| {
            let there = row.iter().filter(|p| p.w > 0.0 && p.kind != Island::Start && self.zone(p.kind) == z);
            let (a, b) = there.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x + p.w)));
            let (a, b) = match (a < b, z) {
                (true, Zone::Left) => (0.0, b),
                (true, Zone::Centre) => (a, b),
                (true, Zone::Right) => (a, width),
                (false, Zone::Left) => (0.0, w),
                (false, Zone::Centre) => (width / 2.0, width / 2.0),
                (false, Zone::Right) => (width - w, width),
            };
            (a - x).max(x - b).max(0.0) - if self.zone(who) == z { STAYS } else { 0.0 }
        };
        // Equally near: it stays, or else goes to the middle.
        [self.zone(who), Zone::Centre, Zone::Left, Zone::Right].into_iter().reduce(|a, b| if far(b) < far(a) { b } else { a }).unwrap_or_default()
    }
}

/// Where the three groups go. The outer ones begin at the edges, `margin` from them. The one in the middle is in the true middle of
/// the screen and gives way only to a neighbour that comes closer than `between`. Within a group there is `gap(a, b)`.
/// The items are in the order of the groups.
pub fn spread<K: Copy>(items: &[(Zone, Item<K>)], width: f32, margin: f32, between: f32, gap: impl Fn(K, K) -> f32) -> Vec<Placed<K>> {
    let of = |z: Zone| {
        let mut out: Vec<Placed<K>> = vec![];
        for i in items.iter().filter(|i| i.0 == z).map(|i| i.1) {
            let x = out.last().map_or(0.0, |l| l.x + l.w + gap(l.kind, i.kind));
            out.push(Placed { kind: i.kind, x, w: i.w });
        }
        let w = out.last().map_or(0.0, |l| l.x + l.w);
        (out, w)
    };
    let [(left, l), (centre, c), (right, r)] = Zone::ALL.map(of);
    let room = |w: f32| if w > 0.0 { margin + w + between } else { margin };
    let (from, to) = (room(l), width - room(r) - c);
    let middle = ((width - c) / 2.0).round();
    // Too much of it goes over to the right, as a row that is too long always did; whoever measures sees to it that it is not.
    let at = middle.min(to).max(from);
    let end = width - margin - r;
    left.into_iter().map(|p| (margin, p)).chain(centre.into_iter().map(|p| (at, p))).chain(right.into_iter().map(|p| (end, p))).map(|(by, p)| Placed { x: p.x + by, ..p }).collect()
}

/// One of them is a panel now, `w` wide. Those of the left group open to the right and those of the right one to the left, one in the
/// middle to both sides, as long as it stays on the screen. The others go out of its way, each no further than it has to, and who no longer
/// fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[(Zone, Placed<K>)], who: K, w: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.1.kind == who) else { return row.iter().map(|p| p.1).collect() };
    let (zone, old) = row[at];
    let hold = match zone {
        Zone::Left => 0.0,
        Zone::Centre => 0.5,
        Zone::Right => 1.0,
    };
    let x = (old.x + (old.w - w) * hold).round().clamp(margin, (width - margin - w).max(margin));
    let mut out = vec![Placed { x, w, ..old }];
    // Within the group they keep their distance, and between the groups at least `gap`.
    let mut last = (old.x, x);
    for (z, p) in row[..at].iter().rev() {
        let to = if *z == zone { p.x + last.1 - last.0 } else { p.x };
        let to = to.min(last.1 - gap - p.w);
        if to < margin {
            break;
        }
        out.insert(0, Placed { x: to, ..*p });
        last = (p.x, to);
    }
    let mut last = (old.x + old.w, x + w);
    for (z, p) in &row[at + 1..] {
        let to = if *z == zone { p.x + last.1 - last.0 } else { p.x };
        let to = to.max(last.1 + gap);
        if to + p.w > width - margin {
            break;
        }
        out.push(Placed { x: to, ..*p });
        last = (p.x + p.w, to + p.w);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use Island::*;

    fn bar(order: &[Island]) -> Row {
        Row { order: order.to_vec(), ..Default::default() }
    }
    fn mine() -> Row {
        let mut b = bar(&[Apps, Music, Cpu, System, Status]);
        b.ready(Ready::Spread);
        b
    }
    fn all(b: &Row) -> [Vec<Island>; 3] {
        Zone::ALL.map(|z| b.group(z).collect())
    }

    #[test]
    fn a_bar_from_before_says_nothing_about_it() {
        let c = Config::default();
        assert!(!c.bar.spread() && !toml::to_string_pretty(&c).unwrap().contains("zones"));
        let c = Config::parse("[bar]\norder = [\"status\", \"apps\", \"pill\", \"system\"]\n[bar.zones]\nstatus = \"right\"\napps = \"up\"\nnone = \"left\"\ntools = \"left\"");
        assert_eq!(all(&c.bar), [vec![], vec![Apps, Music, System], vec![Status]]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        // Something else entirely costs only this.
        assert!(!Config::parse("[bar.zones]\napps = 3\n").bar.spread());
    }
    #[test]
    fn it_goes_to_the_near_end_of_the_next_group() {
        let mut b = bar(&[Cpu, Apps, Music, System, Status]);
        b.stand(Status, Zone::Right);
        b.stand(System, Zone::Right);
        b.stand(Apps, Zone::Left);
        assert_eq!(all(&b), [vec![Apps], vec![Cpu, Music], vec![System, Status]]);
        b.stand(Music, Zone::Right);
        assert_eq!(b.order, [Apps, Cpu, Music, System, Status]);
        // One step after the other through all three.
        assert!(b.can_shift(Apps, true) && !b.can_shift(Apps, false) && !b.can_shift(Status, true));
        b.shift(Apps, true);
        assert_eq!(all(&b), [vec![], vec![Apps, Cpu], vec![Music, System, Status]]);
        b.shift(Apps, true);
        b.shift(Apps, true);
        assert_eq!(all(&b), [vec![], vec![Cpu], vec![Apps, Music, System, Status]]);
        for _ in 0..9 {
            b.shift(Status, false);
        }
        assert_eq!(all(&b), [vec![Status], vec![Cpu], vec![Apps, Music, System]]);
        // Where all stand in the middle the last one is the last one.
        let mut b = bar(&[Apps, Status]);
        assert!(!b.can_shift(Status, true));
        b.shift(Status, true);
        assert!(!b.spread());
    }
    #[test]
    fn what_is_joined_is_in_one_group() {
        let mut b = mine();
        b.join(Music, Status, false);
        assert_eq!(all(&b), [vec![Apps], vec![], vec![Cpu, System, Music, Status]]);
        b.stand(Status, Zone::Left);
        assert_eq!(all(&b), [vec![Apps, Music, Status], vec![], vec![Cpu, System]]);
        assert_eq!((b.neighbour(Status, true), b.neighbour(Music, false)), (None, Some(Apps)), "not across the screen");
        // Start is with the apps until it is joined with something.
        let mut b = mine();
        assert_eq!(b.zone(Start), Zone::Left);
        b.join(Status, Start, true);
        assert_eq!(all(&b), [vec![Start, Status, Apps], vec![Music], vec![Cpu, System]]);
        b.stand(Start, Zone::Right);
        assert_eq!((b.zone(Start), b.zone(Apps)), (Zone::Right, Zone::Left));
        b.separate(Start);
        assert_eq!((b.zone(Start), b.zones.contains_key(&Start)), (Zone::Left, false));
    }
    #[test]
    fn a_new_one_stands_with_the_icons() {
        let mut b = mine();
        b.add(Memory);
        assert_eq!(all(&b)[2], [Memory, Cpu, System, Status]);
        b.remove(Cpu);
        b.add(Cpu);
        assert_eq!(b.zone(Cpu), Zone::Right, "it comes back to where it was");
        let mut b = bar(&[Apps, Status]);
        b.add(Cpu);
        assert_eq!((b.spread(), b.order.last()), (false, Some(&Cpu)));
    }
    #[test]
    fn what_comes_beside_another_one_joins_its_group() {
        let mut b = mine();
        b.beside(Keyboard, Status);
        assert_eq!(all(&b)[2], [Cpu, System, Keyboard, Status]);
        let mut b = bar(&[Apps, Status]);
        b.beside(Keyboard, Status);
        assert!(!b.spread() && b.order == [Apps, Keyboard, Status]);
    }
    #[test]
    fn the_ready_ones_are_what_they_say() {
        let mut b = bar(&[Status, Memory, Apps, Music, System, Spaces]);
        b.join(Memory, Status, true);
        b.ready(Ready::Windows);
        assert_eq!(all(&b), [vec![Spaces], vec![Apps], vec![Music, System, Status, Memory]]);
        assert_eq!(Ready::ALL.map(|r| b.is_ready(r)), [false, true, false]);
        b.ready(Ready::Spread);
        assert_eq!(all(&b), [vec![Spaces, Apps], vec![Music], vec![System, Status, Memory]]);
        b.ready(Ready::Centre);
        assert!(!b.spread() && b.is_ready(Ready::Centre) && b.joined.len() == 1);
        // Another order is still the same arrangement, another group is not.
        b.ready(Ready::Windows);
        b.shift(Status, false);
        assert!(b.is_ready(Ready::Windows));
        b.stand(Apps, Zone::Left);
        assert!(!Ready::ALL.iter().any(|r| b.is_ready(*r)));
    }
    #[test]
    fn it_lands_where_it_is_nearest_to() {
        let b = bar(&[Apps, Music, Status]);
        let row: Vec<_> = [(Apps, 660.0, 300.0), (Music, 960.0, 200.0), (Status, 1160.0, 100.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        let at = |x: f32| b.zone_at(&row, Status, x, 100.0, 1920.0);
        assert_eq!([0.0, 200.0, 500.0, 1000.0, 1300.0, 1450.0, 1600.0, 1900.0].map(at), [Zone::Left, Zone::Left, Zone::Centre, Zone::Centre, Zone::Centre, Zone::Centre, Zone::Right, Zone::Right]);
        // There it stays, a little further than it came.
        let mut there = b.clone();
        there.stand(Status, Zone::Right);
        let row: Vec<_> = [(Apps, 710.0, 300.0), (Music, 1010.0, 200.0), (Status, 1812.0, 100.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        assert_eq!([1520.0, 1450.0].map(|x| there.zone_at(&row, Status, x, 100.0, 1920.0)), [Zone::Right, Zone::Centre]);
        // The bar is full: only against the edge.
        let row: Vec<_> = [(Apps, 8.0, 1500.0), (Music, 1508.0, 300.0), (Status, 1808.0, 104.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        assert_eq!([1860.0, 1866.0, 1880.0].map(|x| b.zone_at(&row, Status, x, 104.0, 1920.0)), [Zone::Centre, Zone::Centre, Zone::Right]);
    }
    #[test]
    fn dropped_into_a_group_it_stands_among_those() {
        let b = mine();
        let row: Vec<_> = [(Apps, 8.0, 300.0), (Music, 860.0, 200.0), (Cpu, 1600.0, 100.0), (System, 1700.0, 100.0), (Status, 1800.0, 112.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        let drop = |who, x| {
            let mut b = b.clone();
            b.land(&row, who, x, b.zone_at(&row, who, x, 100.0, 1920.0));
            b
        };
        assert_eq!(all(&drop(Music, 1760.0)), [vec![Apps], vec![], vec![Cpu, System, Music, Status]]);
        assert_eq!(all(&drop(Status, 1500.0)), [vec![Apps], vec![Music], vec![Status, Cpu, System]]);
        assert_eq!(all(&drop(Status, 900.0)), [vec![Apps], vec![Status, Music], vec![Cpu, System]]);
        assert_eq!(all(&drop(Status, 1000.0)), [vec![Apps], vec![Music, Status], vec![Cpu, System]]);
        assert_eq!(all(&drop(Cpu, 320.0)), [vec![Apps, Cpu], vec![Music], vec![System, Status]]);
    }
    #[test]
    fn the_middle_gives_way_and_nothing_lies_on_anything() {
        let kinds = |l: f32, c: f32, r: f32| [(Zone::Left, 0, l), (Zone::Centre, 1, c), (Zone::Centre, 2, c), (Zone::Right, 3, r)].map(|(z, kind, w)| (z, Item { kind, w }));
        let at = |l: f32, c: f32, r: f32, w: f32| spread(&kinds(l, c, r), w, 9.0, 10.0, |_, _| 0.0);
        let p = at(300.0, 200.0, 250.0, 1920.0);
        assert_eq!(p.iter().map(|p| p.x).collect::<Vec<_>>(), [9.0, 760.0, 960.0, 1661.0]);
        // It never jumps, however the neighbours grow.
        let mut was = 760.0;
        for l in 300..1200 {
            let p = at(l as f32, 200.0, 250.0, 1920.0);
            assert!((0.0..=1.0).contains(&(p[1].x - was)), "{l}");
            assert!(p[1].x + 0.01 >= 9.0 + l as f32 + 10.0 && p[2].x + p[2].w <= p[3].x - 10.0 + 0.01 || l as f32 > 1920.0 - 250.0 - 400.0 - 38.0);
            was = p[1].x;
        }
        // From the other side, too.
        assert_eq!(at(100.0, 200.0, 900.0, 1920.0)[1].x, 1920.0 - 9.0 - 900.0 - 10.0 - 400.0);
        // An empty group takes no room.
        let one = spread(&[(Zone::Right, Item { kind: 1, w: 100.0 })], 500.0, 8.0, 10.0, |_, _| 0.0);
        assert_eq!(one[0].x, 392.0);
    }
    #[test]
    fn a_panel_opens_away_from_its_edge() {
        let row = [(Zone::Left, 0, 8.0, 100.0), (Zone::Left, 1, 116.0, 200.0), (Zone::Centre, 2, 860.0, 200.0), (Zone::Right, 3, 1700.0, 100.0), (Zone::Right, 4, 1808.0, 104.0)]
            .map(|(z, kind, x, w)| (z, Placed { kind, x, w }));
        let of = |who, w| grow(&row, who, w, 1920.0, 8.0, 8.0).iter().map(|p| (p.kind, p.x)).collect::<Vec<_>>();
        assert_eq!(of(4, 400.0), [(0, 8.0), (1, 116.0), (2, 860.0), (3, 1404.0), (4, 1512.0)]);
        assert_eq!(of(0, 400.0), [(0, 8.0), (1, 416.0), (2, 860.0), (3, 1700.0), (4, 1808.0)]);
        assert_eq!(of(2, 456.0), [(0, 8.0), (1, 116.0), (2, 732.0), (3, 1700.0), (4, 1808.0)]);
        // The middle gives way, no further than it has to.
        assert_eq!(of(4, 900.0)[2], (2, 696.0));
        for who in 0..5 {
            for w in [50.0, 300.0, 900.0, 1500.0, 1904.0] {
                let g = grow(&row, who, w, 1920.0, 8.0, 8.0);
                assert!(g.windows(2).all(|p| p[0].x + p[0].w + 7.9 <= p[1].x) && g[0].x >= 8.0 && g.last().unwrap().x + g.last().unwrap().w <= 1912.0, "{who} {w}: {g:?}");
            }
        }
    }
    #[test]
    fn whatever_is_done_the_groups_stay_in_order() {
        let kinds = [Memory, Cpu, Apps, Music, System, Status, Disk];
        let mut b = bar(&kinds);
        let mut seed = 11u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as usize % n
        };
        for step in 0..6000 {
            let pick = |n: usize| if n == 7 { Start } else { kinds[n] };
            let (who, to, right) = (pick(next(8)), pick(next(8)), next(2) == 1);
            match next(7) {
                0 => b.join(who, to, right),
                1 => b.separate(who),
                2 => b.shift(who, right),
                3 => b.stand(who, Zone::ALL[next(3)]),
                4 => b.ready(Ready::ALL[next(3)]),
                5 => {
                    b.remove(Disk);
                    b.add(Disk);
                }
                _ => {
                    let row: Vec<_> = b.order.iter().enumerate().map(|(n, k)| Placed { kind: *k, x: n as f32 * 50.0, w: 50.0 }).collect();
                    let x = next(400) as f32;
                    let z = b.zone_at(&row, who, x, 50.0, 400.0);
                    b.land(&row, who, x, z);
                    assert!(!b.has(who) || b.zone(who) == z);
                }
            }
            let was = b.clone();
            b.tidy();
            assert_eq!(b, was, "step {step} left something to tidy up");
            assert!(b.order.windows(2).all(|p| b.zone(p[0]) as u8 <= b.zone(p[1]) as u8), "{b:?}");
            assert!(b.joined.iter().all(|g| g.iter().all(|i| b.zone(*i) == b.zone(g[0]))), "{b:?}");
            assert!(!b.zones.values().any(|z| *z == Zone::Centre));
            assert_eq!(b.blocks().iter().filter(|g| g.len() > 1).count(), b.joined.len(), "{b:?}");
        }
    }
}
