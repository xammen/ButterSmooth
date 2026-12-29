// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Widgets of the bar that are joined into one, and what happens to them when they are moved, joined and separated.
use crate::config::{Island, Row};
use crate::layout::Placed;
use crate::zones::Zone;

/// Between what two joined widgets show. Each has air of its own around it, so on the way there they come closer.
pub const RHYTHM: f32 = 16.0;
/// How long a widget has to rest on another before letting go joins them, in milliseconds.
pub const DWELL: u64 = 200;
/// How far off the bar a joined widget is pulled out of the others.
pub const PULL: f32 = 40.0;
/// How far off the bar one still joins what it is over.
pub const NEAR: f32 = 26.0;

impl Row {
    /// Those a widget is joined with, itself included, from left to right. Alone it is only itself.
    pub fn mates(&self, i: Island) -> Vec<Island> {
        match self.joined.iter().find(|g| g.contains(&i)) {
            Some(g) => self.order.iter().copied().filter(|o| g.contains(o)).collect(),
            None => vec![i],
        }
    }
    pub fn together(&self, a: Island, b: Island) -> bool {
        self.joined.iter().any(|g| g.contains(&a) && g.contains(&b))
    }
    pub fn is_joined(&self, i: Island) -> bool {
        self.joined.iter().any(|g| g.contains(&i))
    }
    /// The row in pieces that move as one.
    pub fn blocks(&self) -> Vec<Vec<Island>> {
        let mut out: Vec<Vec<Island>> = vec![];
        for i in &self.order {
            match out.last_mut() {
                Some(b) if self.together(b[0], *i) => b.push(*i),
                _ => out.push(vec![*i]),
            }
        }
        out
    }
    /// The neighbour it could be joined with on that side: the next one that is not joined with it yet.
    /// Not one in another group, which may be at the other end of the screen.
    pub fn neighbour(&self, i: Island, right: bool) -> Option<Island> {
        let blocks = self.blocks();
        let at = blocks.iter().position(|b| b.contains(&i))?;
        let next = if right { blocks.get(at + 1)?.first() } else { blocks.get(at.checked_sub(1)?)?.last() };
        next.copied().filter(|n| self.zone(*n) == self.zone(i))
    }
    /// Joins `who`, with all it is joined with, to `to`: right beside it, on that side. What `to` is joined with stays so.
    /// Start leaves the apps for this, and stands in front of them.
    pub fn join(&mut self, who: Island, to: Island, right: bool) {
        if who == to || self.together(who, to) || ![who, to].iter().all(|i| self.order.contains(i) || *i == Island::Start) {
            return;
        }
        let (who, to, right) = if who == Island::Start { (to, who, true) } else { (who, to, right) };
        let (mut moving, theirs) = (self.mates(who), self.mates(to));
        moving.retain(|i| *i != to);
        // They go to the group of that one.
        let zone = self.zone(to);
        moving.iter().chain(&theirs).for_each(|i| self.set_zone(*i, zone));
        self.order.retain(|o| !moving.contains(o));
        if to == Island::Start && !self.order.contains(&to) {
            let at = self.order.iter().position(|o| *o == Island::Apps).unwrap_or(0);
            // In front of all that the apps are joined with, or it would tear that apart.
            let at = self.mates(Island::Apps).first().and_then(|f| self.order.iter().position(|o| o == f)).unwrap_or(at);
            self.order.insert(at, to);
        }
        let at = self.order.iter().position(|o| *o == to).map_or(self.order.len(), |at| at + right as usize);
        self.order.splice(at..at, moving.iter().copied());
        self.joined.retain(|g| !g.contains(&who) && !g.contains(&to));
        self.joined.push(theirs.into_iter().chain(moving).collect());
        self.tidy();
    }
    /// Takes one out of those it is joined with. It stands beside them, on the side it was nearer to; Start goes back to
    /// the apps.
    pub fn separate(&mut self, who: Island) {
        let all = self.mates(who);
        let Some(at) = all.iter().position(|i| *i == who).filter(|_| all.len() > 1) else { return };
        for g in &mut self.joined {
            g.retain(|i| *i != who);
        }
        self.order.retain(|o| *o != who);
        let left = at < all.len() / 2;
        let rest: Vec<_> = all.into_iter().filter(|i| *i != who).collect();
        let beside = if left { rest.first() } else { rest.last() };
        let to = beside.and_then(|b| self.order.iter().position(|o| o == b)).unwrap_or(0) + !left as usize;
        self.order.insert(to, who);
        self.tidy();
    }
    /// Is it one with what is right of it? Then `apart` parts them there, and otherwise `link` joins the two.
    pub fn linked(&self, i: Island) -> Option<Island> {
        let next = *self.order.get(self.order.iter().position(|o| *o == i)? + 1)?;
        self.together(i, next).then_some(next)
    }
    pub fn link(&mut self, i: Island) {
        if let Some(next) = self.neighbour(i, true).filter(|_| self.linked(i).is_none()) {
            self.join(next, i, true);
        }
    }
    pub fn part(&mut self, i: Island) {
        let all = self.mates(i);
        let Some(at) = all.iter().position(|o| *o == i) else { return };
        if let Some(n) = self.joined.iter().position(|g| g.contains(&i)) {
            self.joined.remove(n);
            self.joined.extend([all[..=at].to_vec(), all[at + 1..].to_vec()]);
            self.tidy();
        }
    }
    /// Every widget at most once, those that are joined next to each other, and Start only where it is joined.
    pub fn tidy(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for g in &mut self.joined {
            g.retain(|i| !matches!(i, Island::Tools | Island::Parcel) && (*i == Island::Start || self.order.contains(i)) && seen.insert(*i));
        }
        // Start in front of the apps is where it is anyway.
        self.joined.retain(|g| g.len() > 1 && !(g.len() == 2 && g.contains(&Island::Start) && g.contains(&Island::Apps)));
        match self.joined.iter().find(|g| g.contains(&Island::Start)) {
            None => self.order.retain(|o| *o != Island::Start),
            Some(g) if !self.order.contains(&Island::Start) => {
                let at = self.order.iter().position(|o| g.contains(o)).unwrap_or(0);
                self.order.insert(at, Island::Start);
            }
            _ => {}
        }
        for g in &mut self.joined {
            let all: Vec<_> = self.order.iter().copied().filter(|o| g.contains(o)).collect();
            let at = self.order.iter().position(|o| *o == all[0]).unwrap_or(0);
            self.order.retain(|o| !all.contains(o));
            self.order.splice(at..at, all.iter().copied());
            *g = all;
        }
        self.tidy_zones();
        let order = &self.order;
        self.joined.sort_by_key(|g| order.iter().position(|o| *o == g[0]));
    }
    /// The order once `who`, with all it is joined with, is let go with its middle at `x`. `row` is what the bar shows.
    /// It lands between the pieces of the bar, never inside one; widgets that found no room there keep their place next to
    /// the neighbour before them.
    /// `zone`: the group it is let go in, see `zone_at`.
    pub fn dropped(&self, row: &[Placed<Island>], who: Island, x: f32, zone: Zone) -> Vec<Island> {
        if !self.order.contains(&who) {
            return self.order.clone();
        }
        let moving = self.mates(who);
        let mut out: Vec<Island> = self.order.iter().copied().filter(|o| !moving.contains(o)).collect();
        let next = self.blocks().into_iter().find(|b| {
            let seen = || row.iter().filter(|p| b.contains(&p.kind));
            let (from, to) = seen().fold((f32::MAX, f32::MIN), |(a, z), p| (a.min(p.x), z.max(p.x + p.w)));
            !b.contains(&who) && self.zone(b[0]) == zone && seen().next().is_some() && x < (from + to) / 2.0
        });
        // The last of its group stands before the next group.
        let end = out.iter().position(|o| self.zone(*o) as u8 > zone as u8).unwrap_or(out.len());
        let at = next.and_then(|b| out.iter().position(|o| *o == b[0])).unwrap_or(end);
        out.splice(at..at, moving);
        out
    }
    /// The same, done.
    pub fn land(&mut self, row: &[Placed<Island>], who: Island, x: f32, zone: Zone) {
        self.order = self.dropped(row, who, x, zone);
        self.stand(who, zone);
    }
}

/// The widget that something with its middle at `x` lies on so squarely that this one is meant and not the gap beside it.
/// Start is a small place next to the apps, so all of it counts.
pub fn over(row: &[Placed<Island>], moving: &[Island], x: f32) -> Option<Island> {
    let zone = |p: &Placed<Island>| if p.kind == Island::Start { p.w / 2.0 } else { (p.w * 0.25).min(56.0).max(p.w.min(20.0) / 2.0) };
    let off = |p: &Placed<Island>| (x - p.x - p.w / 2.0).abs();
    let on = row.iter().filter(|p| p.w > 0.0 && !matches!(p.kind, Island::Tools | Island::Parcel) && !moving.contains(&p.kind) && off(p) <= zone(p));
    on.min_by(|a, b| off(a).total_cmp(&off(b))).map(|p| p.kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Island::*;

    fn bar(order: &[Island]) -> Row {
        Row { order: order.to_vec(), joined: vec![], ..Default::default() }
    }
    #[test]
    fn two_become_one_and_two_again() {
        let mut b = bar(&[Memory, Apps, Music, System, Status]);
        b.join(Status, Music, true);
        assert_eq!((&b.order[..], &b.joined[..]), (&[Memory, Apps, Music, Status, System][..], &[vec![Music, Status]][..]));
        assert_eq!(b.blocks(), [vec![Memory], vec![Apps], vec![Music, Status], vec![System]]);
        // A third one goes where it is wanted, also between them.
        b.join(Memory, Status, false);
        assert_eq!((&b.order[..], b.joined.len()), (&[Apps, Music, Memory, Status, System][..], 1));
        assert!(b.together(Music, Status) && b.together(Memory, Music) && !b.together(Apps, Music));
        b.separate(Memory);
        assert_eq!((&b.order[..], &b.joined[..]), (&[Apps, Music, Status, Memory, System][..], &[vec![Music, Status]][..]));
        b.separate(Music);
        assert_eq!((&b.order[..], b.joined.len()), (&[Apps, Music, Status, Memory, System][..], 0));
        let was = b.clone();
        b.separate(Music);
        b.join(Music, Music, true);
        b.join(Disk, Music, true);
        assert_eq!(b, was, "nothing to do");
    }
    #[test]
    fn all_that_is_joined_goes_along() {
        let mut b = bar(&[Memory, Cpu, Apps, Music, Status]);
        b.join(Cpu, Memory, true);
        b.join(Music, Status, false);
        b.join(Memory, Status, true);
        assert_eq!((&b.order[..], &b.joined[..]), (&[Apps, Music, Status, Memory, Cpu][..], &[vec![Music, Status, Memory, Cpu]][..]));
    }
    #[test]
    fn start_leaves_the_apps_only_when_it_is_joined() {
        for right in [false, true] {
            let mut b = bar(&[Memory, Apps, Music, Status]);
            b.join(Status, Start, right);
            assert!(b.together(Start, Status) && !b.together(Start, Apps));
            assert_eq!(b.order, if right { [Memory, Start, Status, Apps, Music] } else { [Memory, Status, Start, Apps, Music] });
            b.separate(if right { Start } else { Status });
            assert!(b.joined.is_empty() && !b.order.contains(&Start), "{b:?}");
        }
        let mut b = bar(&[Cpu, Apps, Status]);
        b.join(Cpu, Apps, false);
        b.join(Start, Status, false);
        assert_eq!((&b.order[..], b.joined.len()), (&[Start, Status, Cpu, Apps][..], 2));
        // In front of the apps it is anyway.
        let mut b = bar(&[Apps, Status]);
        b.join(Apps, Start, true);
        assert_eq!((&b.order[..], b.joined.len()), (&[Apps, Status][..], 0));
        // Of three the other two stay joined.
        b.join(Status, Start, true);
        b.join(Apps, Status, true);
        assert_eq!(b.order, [Start, Status, Apps]);
        b.separate(Status);
        assert!(b.joined.is_empty() && !b.order.contains(&Start));
    }
    #[test]
    fn whatever_is_done_nobody_is_lost_or_there_twice() {
        let all = [Memory, Cpu, Apps, Music, System, Status, Disk];
        let mut b = bar(&all);
        let mut seed = 7u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) as usize % n
        };
        for step in 0..4000 {
            let pick = |n: usize| if n == 7 { Start } else { all[n] };
            let (who, to, right) = (pick(next(8)), pick(next(8)), next(2) == 1);
            match next(4) {
                0 => b.join(who, to, right),
                1 => b.separate(who),
                2 => b.shift(who, right),
                _ => {
                    let row: Vec<_> = b.order.iter().enumerate().map(|(n, k)| Placed { kind: *k, x: n as f32 * 50.0, w: 50.0 }).collect();
                    b.order = b.dropped(&row, who, next(400) as f32, Zone::Centre);
                    b.tidy();
                }
            }
            let was = b.clone();
            b.tidy();
            assert_eq!(b, was, "step {step} left something to tidy up");
            let mut now: Vec<_> = b.order.iter().copied().filter(|i| *i != Start).collect();
            now.sort();
            let mut want = all.to_vec();
            want.sort();
            assert_eq!(now, want);
            assert_eq!(b.order.contains(&Start), b.is_joined(Start));
            assert_eq!(b.blocks().iter().filter(|g| g.len() > 1).count(), b.joined.len(), "{b:?}");
        }
    }
    #[test]
    fn it_lands_beside_what_is_joined_and_not_inside() {
        let mut b = bar(&[Memory, Cpu, Apps, Music]);
        b.join(Cpu, Memory, true);
        let row: Vec<_> = [(Memory, 0.0), (Cpu, 100.0), (Apps, 200.0), (Music, 300.0)].map(|(kind, x)| Placed { kind, x, w: 100.0 }).to_vec();
        assert_eq!(b.dropped(&row, Music, 60.0, Zone::Centre), [Music, Memory, Cpu, Apps]);
        assert_eq!(b.dropped(&row, Music, 120.0, Zone::Centre), [Memory, Cpu, Music, Apps]);
        assert_eq!(b.dropped(&row, Cpu, 360.0, Zone::Centre), [Apps, Music, Memory, Cpu], "together");
    }
    #[test]
    fn on_a_widget_is_not_beside_it() {
        let row: Vec<_> = [(Memory, 0.0, 100.0), (Apps, 100.0, 400.0), (Music, 500.0, 100.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        let on = |x: f32| over(&row, &[Music], x);
        assert_eq!([0.0, 24.0, 26.0, 74.0, 76.0, 101.0].map(on), [None, None, Some(Memory), Some(Memory), None, None]);
        // On many apps it does not take half of them.
        assert_eq!([243.0, 245.0, 356.0, 357.0].map(on), [None, Some(Apps), Some(Apps), None]);
        assert_eq!(on(550.0), None, "not on itself");
        let row: Vec<_> = [(Start, 0.0, 40.0), (Apps, 0.0, 200.0)].map(|(kind, x, w)| Placed { kind, x, w }).to_vec();
        assert_eq!([3.0, 38.0, 100.0].map(|x| over(&row, &[Music], x)), [Some(Start), Some(Start), Some(Apps)]);
    }
    #[test]
    fn neighbours_are_linked_and_parted_where_it_is_said() {
        let mut b = bar(&[Memory, Cpu, Disk, Apps, Music]);
        b.link(Memory);
        b.link(Cpu);
        b.link(Memory);
        assert_eq!((b.joined.clone(), b.linked(Memory), b.linked(Disk)), (vec![vec![Memory, Cpu, Disk]], Some(Cpu), None));
        b.link(Disk);
        b.part(Cpu);
        assert_eq!((&b.joined[..], &b.order[..]), (&[vec![Memory, Cpu], vec![Disk, Apps]][..], &[Memory, Cpu, Disk, Apps, Music][..]));
        b.part(Memory);
        b.part(Music);
        b.link(Music);
        assert_eq!(b.joined, [vec![Disk, Apps]]);
        // Start goes back to the apps when nothing is left beside it.
        b.join(Music, Start, true);
        b.part(Start);
        assert_eq!(b.order, [Memory, Cpu, Music, Disk, Apps]);
    }
}
