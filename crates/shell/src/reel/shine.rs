// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The light in the ground while the butter passes: a sweep on a bar at the edge of the screen, a beat on what floats.
//! `SMOOTH_FILM_ONLY` picks films by their whole names.
use super::news::{bar, news, raw};
use super::*;
use crate::layout;
use smooth_core::config::{BarStyle, Glass as Made};
use std::collections::HashSet;

/// Something large on the screen, for the films: as many units high.
const HIGH: i32 = 110;
/// So much is told from the ground at rest: the same thing painted twice may be a step or two apart.
const SEEN: i32 = 4;

/// A bar on which the light can be looked at.
struct Lit {
    set: Set,
    k: f32,
    film: Vec<Frame>,
    /// How many of the frames are from before.
    first: usize,
    time: u64,
    joined: bool,
}
impl Lit {
    fn new(style: BarStyle, dark: bool, k: f32, joined: bool, high: i32) -> Lit {
        Lit::of(style, Made::Solid, dark, k, joined, high)
    }
    fn of(style: BarStyle, made: Made, dark: bool, k: f32, joined: bool, high: i32) -> Lit {
        let mut st = bar(dark);
        (st.cfg.bar.style, st.cfg.look.glass) = (style, made);
        news(&mut st);
        let mut set = Set::high(st, k, high).unwrap();
        set.o.join_edge(joined);
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        let mut film = vec![];
        set.roll(900, &mut film).unwrap();
        film.drain(..film.len() - 1);
        Lit { set, k, film, first: 1, time: 0, joined }
    }
    /// As the program does it: what else is new is painted right after.
    fn go(&mut self) {
        self.set.st.update.landing = false;
        let since = Instant::now();
        self.time = self.set.o.butter(&self.set.st, self.set.motion).unwrap().as_millis() as u64;
        println!("begun in {:.2} ms", since.elapsed().as_secs_f64() * 1000.0);
        self.set.o.refresh(&self.set.st, self.set.motion, &Shown::default(), topic::UPDATE).unwrap();
    }
    fn roll(&mut self, ms: u64) {
        self.set.roll(ms, &mut self.film).unwrap();
    }
    /// A window comes down to the edge, or leaves it.
    fn joins(&mut self, on: bool) {
        self.joined = on;
        self.set.o.join_edge(on);
        self.set.o.refresh(&self.set.st, self.set.motion, &Shown::default(), topic::PLACES).unwrap();
    }
    fn high(&self) -> usize {
        self.film[0].px.len() / 4 / SCREEN.0 as usize
    }
    /// The row of the screen that lies so many units below the upper edge of the ground.
    fn row(&self, below: f32) -> usize {
        if let (BarStyle::Islands, Some(r)) = (self.set.st.cfg.bar.style, self.set.o.island(Island::Status)) {
            return ((r.y + below) * self.k).round() as usize + self.high() - SCREEN.1 as usize;
        }
        let up = layout::strip(&self.set.st) + if self.joined { 0.0 } else { layout::MARGIN };
        self.high() - ((up - below) * self.k).round() as usize
    }
    /// Columns with nothing but ground in a row, away from the block that falls through it.
    fn ground(&self, rest: &Frame, y: usize) -> Vec<usize> {
        // Islands are tinted, so it is whatever there is most of.
        let mut many = std::collections::HashMap::<[u8; 4], usize>::new();
        (0..SCREEN.0 as usize).map(|x| rest.at(x, y)).filter(|p| p[3] == 255).for_each(|p| *many.entry(p).or_default() += 1);
        let c = many.into_iter().max_by_key(|m| m.1).unwrap().0.map(i32::from);
        let block = self.set.o.packet().unwrap();
        let near = |x: usize| (x as f32 / self.k - block.cx()).abs() < block.w;
        (0..SCREEN.0 as usize).filter(|x| !near(*x) && (0..3).all(|i| (rest.at(*x, y)[i] as i32 - c[i]).abs() <= 1)).collect()
    }
}
/// By how much a pixel differs.
fn apart(a: [u8; 4], b: [u8; 4]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap()
}

/// On a bar at the edge the light goes from the right to the left with the tip of the line, inside the screen and down to its last rows.
fn sweeps_at(k: f32) {
    on_stage();
    for dark in [true, false] {
        let mut l = Lit::new(BarStyle::Dock, dark, k, true, 60);
        l.go();
        assert_eq!(l.set.o.lights(), (1, true));
        l.roll(l.time + 400);
        assert_eq!(l.set.o.lights(), (0, false), "it is still there");
        let (rest, y) = (&l.film[l.first - 1], l.row(4.0));
        let ground = l.ground(rest, y);
        let low = l.high() - (12.0 * k) as usize;
        let lowest = l.ground(rest, low);
        let (mut lit, mut below, mut most, mut before, mut back) = (HashSet::<usize>::new(), HashSet::<usize>::new(), 0, f32::MAX, 0.0f32);
        let mut off = vec![];
        for f in &l.film[l.first..] {
            let by: Vec<(usize, i32)> = ground.iter().map(|x| (*x, apart(f.at(*x, y), rest.at(*x, y)))).collect();
            let peak = by.iter().map(|b| b.1).max().unwrap();
            most = most.max(peak);
            lit.extend(by.iter().filter(|b| b.1 > SEEN).map(|b| b.0));
            below.extend(lowest.iter().filter(|x| apart(f.at(**x, low), rest.at(**x, low)) > SEEN));
            // Where it is brightest, and where the tip of the line is.
            let last = l.high() - 1;
            let tip = (0..SCREEN.0 as usize).find(|x| apart(f.at(*x, last), rest.at(*x, last)) > 100);
            let bright: Vec<f32> = by.iter().filter(|b| b.1 >= peak - 1).map(|b| b.0 as f32).collect();
            let mid = bright.iter().sum::<f32>() / bright.len() as f32;
            if let Some(tip) = tip.filter(|t| peak > 12 && *t > 60 && *t < SCREEN.0 as usize - (150.0 * k) as usize) {
                off.push((mid - tip as f32) / k);
                back = back.max(mid - before);
                before = mid;
            }
        }
        // What stands on the bar splits what is bright now and then, so single frames are further off.
        off.sort_by(f32::total_cmp);
        let far = off[off.len() / 2];
        println!("== edge {k} {dark}: {most} steps, on {} of {} columns, and {} of {} low ones; {far:.0} units behind the tip, {back:.0} px back", lit.len(), ground.len(), below.len(), lowest.len());
        assert!(most >= 20 && lit.len() * 100 >= ground.len() * 95 && below.len() * 100 >= lowest.len() * 95, "it is not seen");
        assert!(off.len() > 15 && (-20.0..60.0).contains(&far) && off[0] > -60.0 && off[off.len() - 1] < 100.0 && back < 12.0 * k, "it does not go along with the line: {off:?}");
        let end = l.film.last().unwrap();
        assert!(ground.iter().all(|x| apart(end.at(*x, y), rest.at(*x, y)) <= 1), "something of it stays");
    }
}
#[test]
#[ignore = "needs a desktop"]
fn it_sweeps_over_a_bar_at_the_edge_at_100() {
    sweeps_at(1.0);
}
#[test]
#[ignore = "needs a desktop"]
fn it_sweeps_over_a_bar_at_the_edge_at_125() {
    sweeps_at(1.25);
}
#[test]
#[ignore = "needs a desktop"]
fn it_sweeps_over_a_bar_at_the_edge_at_150() {
    sweeps_at(1.5);
}
#[test]
#[ignore = "needs a desktop"]
fn it_sweeps_over_a_bar_at_the_edge_at_200() {
    sweeps_at(2.0);
}

/// What floats gets brighter once, all of it, and dark again; islands one after the other from the right. Nothing gets out of the outline.
fn beats_at(k: f32) {
    on_stage();
    for (style, dark) in [(BarStyle::Dock, true), (BarStyle::Dock, false), (BarStyle::Islands, true)] {
        let mut l = Lit::new(style, dark, k, false, 60);
        l.go();
        let (n, sweeps) = l.set.o.lights();
        assert!(!sweeps && if style == BarStyle::Dock { n == 1 } else { n > 1 }, "{n}");
        l.roll(l.time + 800);
        assert_eq!(l.set.o.lights().0, 0, "it is still there");
        let (rest, y) = (&l.film[l.first - 1], l.row(4.0));
        let mut ground = l.ground(rest, y);
        // One piece after the other, from the right.
        let mut parts: Vec<Vec<usize>> = vec![];
        ground.reverse();
        for x in ground {
            match parts.last_mut().filter(|p| style == BarStyle::Dock || rest.at((p[p.len() - 1] + x) / 2, y)[3] == 255 && p[p.len() - 1] - x < (90.0 * k) as usize) {
                Some(p) => p.push(x),
                None => parts.push(vec![x]),
            }
        }
        parts.retain(|p| p.len() > (8.0 * k) as usize);
        let mut last = 0.0;
        for p in &parts {
            let how: Vec<(f32, i32, usize)> = l.film[l.first..]
                .iter()
                .map(|f| {
                    let by: Vec<i32> = p.iter().map(|x| apart(f.at(*x, y), rest.at(*x, y))).collect();
                    (f.ms - l.film[l.first].ms, by.iter().sum::<i32>() / by.len() as i32, by.iter().filter(|b| **b > SEEN).count())
                })
                .collect();
            let top = how.iter().max_by_key(|h| h.1).unwrap();
            let all = how.iter().map(|h| h.2).max().unwrap();
            // Up, and then only down.
            let (mut up, mut down) = (0, 0);
            for w in how.windows(2) {
                if w[1].0 <= top.0 {
                    up = up.max(w[0].1 - w[1].1);
                } else {
                    down = down.max(w[1].1 - w[0].1);
                }
            }
            println!("== {style:?} {k} {dark}: {} steps at {:.0} ms, on {all} of {} columns", top.1, top.0, p.len());
            assert!(top.1 >= 14 && all * 100 >= p.len() * 90, "it is not seen");
            assert!(up <= 2 && down <= 2, "it is more than one beat: {how:?}");
            assert!(top.0 > last, "not from the right to the left");
            last = top.0;
            assert!(how.last().unwrap().1 <= 1, "something of it stays");
        }
        assert!(style == BarStyle::Dock || parts.len() > 1);
        // Two pixels away from the ground nothing of what is behind is covered any more than before. The block falls in from above.
        let (wide, high, block) = (SCREEN.0 as usize, l.high(), l.set.o.packet().unwrap());
        let solid = |x: usize, y: usize| rest.at(x, y)[3] == 255;
        let far = |x: usize, y: usize| !(y.saturating_sub(2)..(y + 3).min(high)).any(|y| (x.saturating_sub(2)..(x + 3).min(wide)).any(|x| solid(x, y)));
        let beyond: Vec<(usize, usize)> = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).filter(|(x, y)| (*x as f32 / k - block.cx()).abs() > block.w && far(*x, *y)).collect();
        assert!(beyond.len() > wide);
        let out = l.film[l.first..].iter().map(|f| beyond.iter().filter(|(x, y)| (0..4).any(|i| f.at(*x, *y)[i].abs_diff(rest.at(*x, *y)[i]) > 1)).count()).max().unwrap();
        println!("   {out} pixels beyond the outline");
        assert!(out == 0, "it gets out of the outline");
    }
}
#[test]
#[ignore = "needs a desktop"]
fn it_is_one_beat_on_what_floats_at_100() {
    beats_at(1.0);
}
#[test]
#[ignore = "needs a desktop"]
fn it_is_one_beat_on_what_floats_at_125() {
    beats_at(1.25);
}
#[test]
#[ignore = "needs a desktop"]
fn it_is_one_beat_on_what_floats_at_150() {
    beats_at(1.5);
}
#[test]
#[ignore = "needs a desktop"]
fn it_is_one_beat_on_what_floats_at_200() {
    beats_at(2.0);
}

/// With animations off there is neither. And a bar that joins the edge or leaves it meanwhile takes its light along, and none of it stays.
#[test]
#[ignore = "needs a desktop"]
fn it_stays_away_and_goes_along() {
    on_stage();
    for joined in [true, false] {
        let mut l = Lit::new(BarStyle::Dock, true, 1.25, joined, 60);
        l.set.motion.reduced = true;
        l.go();
        assert!(l.time == 0 && l.set.o.lights() == (0, false));
        l.roll(500);
        let (rest, y) = (&l.film[l.first - 1], l.row(4.0));
        assert!(l.film.iter().all(|f| l.ground(rest, y).iter().all(|x| apart(f.at(*x, y), rest.at(*x, y)) <= 1)), "it is lit all the same");
    }
    for joined in [false, true] {
        let mut l = Lit::new(BarStyle::Dock, true, 1.25, joined, 60);
        l.go();
        let had = l.set.o.lights();
        l.roll(if joined { 550 } else { 330 });
        let from = l.film.len();
        l.joins(!joined);
        l.roll(l.time + 700);
        assert_eq!(had, (1, joined), "at the edge it sweeps");
        assert_eq!(l.set.o.lights(), (0, false), "it is still there");
        // At rest again it is the plain ground of its new shape, and on the way there it was lit.
        let (end, y) = (l.film.last().unwrap(), l.row(4.0));
        let ground = l.ground(end, y);
        let c = end.at(ground[0], y);
        let lit = l.film[from..].iter().map(|f| ground.iter().filter(|x| f.at(**x, y)[3] == 255 && apart(f.at(**x, y), c) > SEEN).count()).max().unwrap();
        println!("== joined {joined}, then not: lit on {lit} of {} columns", ground.len());
        assert!(ground.len() > 300 && lit > 200, "the light is lost");
        assert!(ground.iter().all(|x| apart(end.at(*x, y), c) <= 1), "something of it stays");
    }
}

/// Islands that are joined lie on one ground, and that is what is lit: once, and not each of them.
#[test]
#[ignore = "needs a desktop"]
fn joined_islands_are_one() {
    on_stage();
    let mut l = Lit::new(BarStyle::Islands, true, 1.25, false, 60);
    let apart_ones = {
        l.go();
        l.set.o.lights().0
    };
    let mut l = Lit::new(BarStyle::Islands, true, 1.25, false, 60);
    l.set.st.cfg.bar.join(Island::System, Island::Status, false);
    l.set.st.update.landing = true;
    l.set.o.refresh(&l.set.st, l.set.motion, &Shown::default(), topic::ALL).unwrap();
    l.roll(900);
    l.film.drain(..l.film.len() - 1);
    l.go();
    assert_eq!(l.set.o.lights(), (apart_ones - 1, false));
    l.roll(l.time + 800);
    let (rest, y) = (&l.film[0], l.row(4.0));
    let (a, b) = (l.set.o.island(Island::System).unwrap(), l.set.o.island(Island::Status).unwrap());
    // From the one into the other, and where they meet as well.
    let ground: Vec<usize> = l.ground(rest, y).into_iter().filter(|x| ((a.x + 20.0) * l.k..(b.right() - 20.0) * l.k).contains(&(*x as f32))).collect();
    let lit = |f: &Frame| ground.iter().filter(|x| apart(f.at(**x, y), rest.at(**x, y)) > SEEN).count();
    let most = l.film[1..].iter().map(lit).max().unwrap();
    println!("== joined: at one time {most} of {} columns", ground.len());
    assert!(ground.len() > 200 && most * 100 >= ground.len() * 95 && lit(l.film.last().unwrap()) == 0 && l.set.o.lights().0 == 0);
}

/// `shine-<name>`, for the script that makes moving pictures of them.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_light() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    let cases = [
        ("shine-edge-dark", BarStyle::Dock, true, true),
        ("shine-edge-light", BarStyle::Dock, false, true),
        ("shine-floating-dark", BarStyle::Dock, true, false),
        ("shine-floating-light", BarStyle::Dock, false, false),
        ("shine-islands-dark", BarStyle::Islands, true, false),
        ("shine-islands-light", BarStyle::Islands, false, false),
        ("shine-islands-glass", BarStyle::Islands, true, false),
    ];
    for (name, style, dark, joined) in cases {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut l = Lit::of(style, if name.contains("glass") { Made::Live } else { Made::Solid }, dark, 1.25, joined, HIGH);
        l.go();
        l.roll(l.time + 450);
        let writes = l.set.o.say(&l.set.st, l.set.motion, smooth_core::packet::Say::Done, |_| true).unwrap().expect("it cannot say it");
        l.roll(writes.as_millis() as u64);
        l.set.o.said(&l.set.st);
        l.roll(1200);
        l.set.o.hush(l.set.motion).unwrap();
        l.roll(350);
        let t = l.film[1].ms;
        l.film.iter_mut().for_each(|f| f.ms -= t);
        println!("== {name}: {} frames in {:.0} ms", l.film.len(), l.film.last().unwrap().ms);
        raw(name, &l.film, l.high());
    }
}
