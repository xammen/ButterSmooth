// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What flies in the welcome: drops of butter, bits of paper, confetti, notes, and a z or two. How many there are of each is said here
//! and nowhere else. A flight is worked out in one go before it begins, so nothing has to be reckoned while it is seen;
//! `shell/overlay/air.rs` hands it to the compositor. Lengths are units of the interface, times are seconds.

/// There are never more than so many at once. Who comes too late is left out.
pub const ROOM: usize = 40;
/// Where the block comes up out of the bar for the first time, and where it lands from then on.
pub const SPLASH: usize = 5;
pub const LANDS: usize = 4;
/// Of the paper, at each of three rips.
pub const SCRAPS: [usize; 3] = [3, 3, 2];
/// Out of the popper.
pub const POPS: usize = 10;
/// At the end: from both corners of the panel, then from the bar beside its middle, and the drops between those.
pub const CORNERS: usize = 7;
pub const BESIDE: usize = 4;
pub const LAST: usize = 5;
pub const NOTES: usize = 3;
/// How often it breathes out while it falls asleep, and how many come of that each time.
pub const BREATHS: usize = 2;
pub const DOZES: usize = 2;

/// How long a drop lies on the edge as a puddle, and how long anything else does.
const PUDDLE: f32 = 0.24;
const LIES: f32 = 0.42;
/// Whoever has not come down by then is gone.
const LONGEST: f32 = 1.5;
/// The points a flight is made of.
const POINTS: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Large, middling, small.
    Drop(u8),
    Scrap,
    /// In one of seven colours.
    Confetti(u8),
    Note(bool),
    Snore(bool),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Flight {
    pub kind: Kind,
    /// Where its foot is, each point as long after the last as the others.
    pub points: Vec<(f32, f32)>,
    pub time: f32,
    /// How long it lies where it has come down. Nothing if it has gone past everything.
    pub lies: f32,
    /// How long after the others it sets out.
    pub after: f32,
}
/// What there is to come down on: the upper edge of the panel with its round corners, and that of the bar.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ground {
    /// Left, right, top and how round.
    pub panel: Option<(f32, f32, f32, f32)>,
    /// Left, right and top.
    pub bar: Option<(f32, f32, f32)>,
}
impl Ground {
    pub fn at(&self, x: f32) -> Option<f32> {
        if let Some((l, r, y, round)) = self.panel.filter(|p| x > p.0 && x < p.1) {
            let d = (x - l).min(r - x);
            return Some(if d < round { y + round - (round * round - (round - d).powi(2)).max(0.0).sqrt() } else { y });
        }
        self.bar.filter(|b| x > b.0 + 4.0 && x < b.1 - 4.0).map(|b| b.2)
    }
}
/// The same numbers for the same start, and others for the next.
pub struct Dice(pub u64);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = (self.0.max(1) * 16807) % 2147483647;
        self.0 as f32 / 2147483647.0
    }
    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

fn fly(kind: Kind, from: (f32, f32), v: (f32, f32), ground: &Ground, sways: f32) -> Flight {
    // How fast it gets faster, and how fast it can fall at most: paper hangs in the air.
    let (pull, most) = match kind {
        Kind::Drop(_) => (1500.0, f32::MAX),
        Kind::Scrap => (640.0, 120.0),
        _ => (560.0, 135.0),
    };
    const STEP: f32 = 1.0 / 240.0;
    let ((mut x, mut y), (mut vx, mut vy), mut t) = (from, v, 0.0);
    let (mut all, mut lies) = (vec![(x, y)], 0.0);
    while t < LONGEST {
        t += STEP;
        vy += pull * STEP;
        if most < f32::MAX {
            if vy > most {
                vy += (most - vy) * (STEP * 9.0).min(1.0);
            }
            vx *= 1.0 - STEP * 1.5;
            x += if vy > 0.0 { (t / 0.17 + sways * 9.0).sin() * 22.0 * STEP } else { 0.0 };
        }
        let was = y;
        (x, y) = (x + vx * STEP, y + vy * STEP);
        if let Some(edge) = ground.at(x).filter(|e| vy > 0.0 && y >= *e && was <= *e + 1.0) {
            y = edge;
            all.push((x, y));
            lies = if matches!(kind, Kind::Drop(_)) { PUDDLE } else { LIES };
            break;
        }
        all.push((x, y));
    }
    let last = all.len() - 1;
    let points = (0..POINTS).map(|i| all[(i * last + (POINTS - 1) / 2) / (POINTS - 1)]).collect();
    Flight { kind, points, time: t, lies, after: 0.0 }
}
/// Drops to both sides, `wide` apart at most. `hard`: 1 is as high as they go.
pub fn drops(d: &mut Dice, (x, y): (f32, f32), n: usize, wide: f32, hard: f32, ground: &Ground) -> Vec<Flight> {
    (0..n)
        .map(|i| {
            let side = if n < 2 { 0.0 } else { i as f32 / (n - 1) as f32 * 2.0 - 1.0 };
            let v = ((side * 150.0 + d.between(-40.0, 40.0)) * hard, -d.between(210.0, 380.0) * hard * (1.0 - 0.25 * side.abs()));
            fly(Kind::Drop([0, 2, 1][i % 3]), (x + side * wide, y), v, ground, 0.0)
        })
        .collect()
}
/// Bits of paper, more of them to the side they are torn to.
pub fn scraps(d: &mut Dice, (x, y): (f32, f32), n: usize, side: f32, ground: &Ground) -> Vec<Flight> {
    let one = |_| {
        let from = (x + d.between(-24.0, 24.0), y + d.between(-26.0, 8.0));
        let v = (d.between(-170.0, 170.0) + side * 120.0, -d.between(120.0, 330.0));
        fly(Kind::Scrap, from, v, ground, d.roll())
    };
    (0..n).map(one).collect()
}
pub fn confetti(d: &mut Dice, from: (f32, f32), n: usize, (vx, vy): (f32, f32), wide: f32, ground: &Ground) -> Vec<Flight> {
    let one = |_| {
        let v = (vx + d.between(-wide, wide), vy * d.between(0.55, 1.1));
        fly(Kind::Confetti((d.roll() * 7.0) as u8 % 7), from, v, ground, d.roll())
    };
    (0..n).map(one).collect()
}
/// Something that only rises, swaying, and is gone.
fn rises(kind: Kind, (x, y): (f32, f32), fast: f32, time: f32, sways: f32, after: f32) -> Flight {
    let at = |i: usize| {
        let t = time * i as f32 / (POINTS - 1) as f32;
        (x + (t / 0.26 + sways * 6.0).sin() * 7.0, y - fast * t)
    };
    Flight { kind, points: (0..POINTS).map(at).collect(), time, lies: 0.0, after }
}
pub fn notes(d: &mut Dice, (x, y): (f32, f32)) -> Vec<Flight> {
    let one = |i: usize| {
        let x = x + d.between(-20.0, 20.0) + (i as f32 - (NOTES - 1) as f32 / 2.0) * 22.0;
        rises(Kind::Note(i % 2 == 1), (x, y), d.between(58.0, 82.0), d.between(1.1, 1.4), d.roll(), i as f32 * 0.17)
    };
    (0..NOTES).map(one).collect()
}
pub fn snores(d: &mut Dice, (x, y): (f32, f32)) -> Vec<Flight> {
    (0..DOZES).map(|i| rises(Kind::Snore(i % 2 == 1), (x + i as f32 * 7.0, y - i as f32 * 6.0), 26.0, 1.4, d.roll(), i as f32 * 0.43)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const G: Ground = Ground { panel: Some((300.0, 900.0, 400.0, 18.0)), bar: Some((100.0, 1100.0, 600.0)) };
    #[test]
    fn the_edge_is_round_at_the_corners_and_goes_on_as_the_bar() {
        assert_eq!((G.at(600.0), G.at(200.0), G.at(50.0)), (Some(400.0), Some(600.0), None));
        assert!((400.0..419.0).contains(&G.at(301.0).unwrap()) && G.at(301.0) > G.at(310.0));
        assert_eq!(Ground::default().at(5.0), None);
    }
    /// Whatever comes down does so on the edge, soon, and does not stay for long.
    #[test]
    fn all_of_them_come_down_on_the_edge_and_are_gone_soon() {
        let mut d = Dice(77);
        let all = [drops(&mut d, (600.0, 398.0), 40, 60.0, 1.0, &G), scraps(&mut d, (600.0, 340.0), 40, 0.6, &G), confetti(&mut d, (340.0, 398.0), 40, (-60.0, -430.0), 210.0, &G)].concat();
        for f in &all {
            assert!(f.points.len() == POINTS && f.time <= LONGEST + 0.01 && f.lies < 0.5, "{f:?}");
            let last = f.points[POINTS - 1];
            assert!(f.lies == 0.0 || G.at(last.0).is_some_and(|y| (y - last.1).abs() < 0.01), "{f:?}");
        }
        assert!(all.iter().filter(|f| f.lies > 0.0).count() > 90);
    }
    /// The most there ever is at one time: the end, right after the paper or the popper.
    #[test]
    fn there_is_room_for_everything_that_belongs_together() {
        assert!(2 * CORNERS + 2 * BESIDE + LAST + LANDS <= ROOM && SPLASH + SCRAPS.iter().sum::<usize>() + POPS <= ROOM);
    }
    #[test]
    fn notes_and_snores_only_rise() {
        let mut d = Dice(3);
        for f in notes(&mut d, (10.0, 100.0)).into_iter().chain(snores(&mut d, (10.0, 100.0))) {
            assert!(f.points.windows(2).all(|p| p[1].1 < p[0].1) && f.lies == 0.0);
        }
    }
}
