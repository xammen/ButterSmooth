// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What flies in the welcome, see `core/crumbs.rs` for how much of it and where to. All pictures lie on one small sheet, one pixel for
//! each of theirs, and each of those that fly is a window onto that. Where it is when, and which picture is seen, is handed over in one
//! go when it sets out; nothing is painted, and no timer runs until all of them are gone.
use crate::logo;
use smooth_compose::glass::span;
use smooth_compose::table::run;
use smooth_compose::{Bitmap, Gfx, Layer};
use smooth_core::color::{rgb, Color};
use smooth_core::crumbs::{Flight, Kind, ROOM};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The room each picture has on the sheet. It stands in the middle of the lower end of that.
const W: usize = 10;
const H: usize = 8;
/// How many units a pixel of it is.
const CELL: f32 = 2.0;
/// Letters as in `core/butter.rs`: the butter, and its paper. `k` is the ink, the numbers are light and shade of confetti.
const DROPS: [&[&str]; 4] = [&["..b.", ".bc.", "bccd", "bcdd", "cdde", ".ee."], &[".bb.", "bccd", "bcdd", "cdde", ".ee."], &[".b.", "bcd", "cde", ".e."], &["bc", "de"]];
const POOLS: [&[&str]; 7] = [&["..bbb..", ".bccdd.", "ccddddee"], &["..bbbbb...", "cccddddee."], &[".bbccccdd."], &["...cd..."], &[".bb.", "cdde"], &["bccdd"], &[".cd."]];
const SCRAPS: [&[&str]; 3] = [&[".pwo.", "pwwoo", ".ppon", "..on."], &[".pwwp", "oonno"], &[".wp.", "wpo.", ".pon", "..n."]];
const NOTES: [&[&str]; 2] = [&["..kk.", "..k.k", "..k..", "..k..", ".kk..", "kkk..", ".k..."], &["..kkkk", "..k..k", "..k..k", "..k..k", ".kk.kk", "kkkkkk", ".k..k."]];
const SNORES: [&[&str]; 2] = [&["kkk", ".k.", "kkk"], &["kkkk", "..k.", ".k..", "kkkk"]];
const TURNS: [&[&str]; 4] = [&["1111", "1111", "2222"], &["2222"], &["111", "111", "111"], &["22", "22", "22", "22"]];
const COLOURS: [(u32, u32); 7] = [(0xf28c28, 0xc96a12), (0xd93a3f, 0xa5252c), (0x35b45a, 0x1f8a40), (0x9a5ce0, 0x7440b4), (0x3b8cf5, 0x1f56d6), (0xfdd96e, 0xf2bf52), (0xf4fbff, 0xb5d9f7)];
const POOL: usize = DROPS.len();
const SCRAP: usize = POOL + POOLS.len();
const NOTE: usize = SCRAP + SCRAPS.len();
const SNORE: usize = NOTE + NOTES.len();
const TURN: usize = SNORE + SNORES.len();
const COUNT: usize = TURN + TURNS.len() * COLOURS.len();

/// One after the other: how long, in seconds, and which picture.
type Turns = Vec<(f32, usize)>;
/// What is seen of it on its way, and once it lies there.
fn turns(f: &Flight, sways: usize) -> Turns {
    // As paper that turns in the air: another side every so often.
    let tumbles = |first: usize, n: usize, each: f32| (0..(f.time / each).ceil() as usize).map(move |i| (each.min(f.time - i as f32 * each), first + (i + sways) % n));
    let mut all: Turns = match f.kind {
        Kind::Drop(0) => vec![(f.time * 0.3, 0), (f.time * 0.45, 1), (f.time * 0.25, 0)],
        Kind::Drop(n) => vec![(f.time, 1 + n.min(2) as usize)],
        Kind::Scrap => tumbles(SCRAP, 3, 0.11).collect(),
        Kind::Confetti(c) => tumbles(TURN + TURNS.len() * c as usize, 4, 0.085).collect(),
        Kind::Note(two) => vec![(f.time, NOTE + two as usize)],
        Kind::Snore(large) => vec![(f.time, SNORE + large as usize)],
    };
    if f.lies > 0.0 {
        match f.kind {
            Kind::Drop(2) => all.extend((4..7).map(|i| (f.lies / 3.0, POOL + i))),
            Kind::Drop(_) => all.extend((0..4).map(|i| (f.lies / 4.0, POOL + i))),
            Kind::Scrap => all.push((f.lies, SCRAP + 1)),
            Kind::Confetti(c) => all.push((f.lies, TURN + TURNS.len() * c as usize + 1)),
            _ => {}
        }
    }
    all
}

/// Two of them so close together are a jump. Much closer, and the compositor takes them for one.
const JUMP: f32 = 0.004;
/// These numbers at these times, straight from one to the next.
fn keys(o: &impl Interface, name: &HSTRING, all: &[(f32, f32)], after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    let (a, even) = (c.CreateScalarKeyFrameAnimation()?, c.CreateLinearEasingFunction()?);
    let whole = all.last().map_or(0.0, |l| l.0).max(0.001);
    for (t, v) in all {
        a.InsertKeyFrameWithEasingFunction((t / whole).clamp(0.0, 1.0), *v, &even)?;
    }
    a.SetDuration(span(Duration::from_secs_f32(whole)))?;
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}

pub struct Air {
    gfx: Rc<Gfx>,
    sheet: Layer,
    ink: Color,
    /// Until when each of them is seen, and what it is in.
    all: Vec<(Visual, ContainerVisual, Instant)>,
}
impl Air {
    pub fn new(gfx: &Rc<Gfx>, ink: Color) -> Result<Air> {
        let mut a = Air { gfx: gfx.clone(), sheet: gfx.layer()?, ink, all: vec![] };
        a.paint()?;
        Ok(a)
    }
    fn paint(&mut self) -> Result<()> {
        let paper = logo::coat("butter", Color::BLACK);
        let ink = self.ink;
        let mut px = vec![0u8; W * COUNT * H * 4];
        let mut put = |n: usize, rows: &[&str], both: (u32, u32)| {
            let wide = rows.iter().map(|r| r.len()).max().unwrap_or(0);
            for (y, r) in rows.iter().enumerate() {
                for (x, c) in r.chars().enumerate().filter(|c| c.1 != '.') {
                    let c = match c {
                        'k' => ink,
                        '1' => rgb(both.0),
                        '2' => rgb(both.1),
                        _ => "lmnopw".find(c).map(|i| paper[i]).or_else(|| logo::cut("butter", c)).unwrap_or(ink),
                    };
                    let at = (H - rows.len() + y) * W * COUNT + n * W + (W - wide) / 2 + x;
                    px[at * 4..][..4].copy_from_slice(&[c.b, c.g, c.r, 1.0].map(|v| (v * 255.0).round() as u8));
                }
            }
        };
        let plain = DROPS.iter().chain(&POOLS).chain(&SCRAPS).chain(&NOTES).chain(&SNORES);
        plain.enumerate().for_each(|(n, rows)| put(n, rows, (0, 0)));
        for (c, both) in COLOURS.iter().enumerate() {
            TURNS.iter().enumerate().for_each(|(i, rows)| put(TURN + c * TURNS.len() + i, rows, *both));
        }
        let b = Bitmap::new((W * COUNT) as u32, H as u32, px);
        self.sheet.paint((W * COUNT) as f32, H as f32, 1.0, |p| p.pixels(&b, p.area(), 1))?;
        self.sheet.stretch()?;
        self.sheet.brush().SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)
    }
    /// Another theme, or the pictures were lost.
    pub fn wears(&mut self, ink: Color) -> Result<()> {
        if ink == self.ink && !self.sheet.stale() {
            return Ok(());
        }
        self.ink = ink;
        self.paint()
    }
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.all.len()
    }
    /// All of these set out in `on`, `after` a while. Units become pixels here.
    pub fn send(&mut self, on: &ContainerVisual, flights: Vec<Flight>, after: Duration, scale: f32) -> Result<()> {
        let c = self.gfx.compositor.clone();
        let q = (CELL * scale).round().max(1.0);
        let now = Instant::now();
        let kids = on.Children()?;
        let free = ROOM.saturating_sub(self.all.len());
        for (i, f) in flights.into_iter().take(free).enumerate() {
            let (v, s) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
            v.SetSize(Vector2 { X: W as f32, Y: H as f32 })?;
            v.SetClip(&c.CreateInsetClip()?)?;
            v.SetScale(Vector3 { X: q, Y: q, Z: 1.0 })?;
            s.SetSize(Vector2 { X: (W * COUNT) as f32, Y: H as f32 })?;
            s.SetBrush(self.sheet.brush())?;
            v.Children()?.InsertAtTop(&s)?;
            let (wait, time) = (after + Duration::from_secs_f32(f.after), Duration::from_secs_f32(f.time));
            let xs: Vec<f32> = f.points.iter().map(|p| (p.0 * scale - W as f32 * q / 2.0).round()).collect();
            let ys: Vec<f32> = f.points.iter().map(|p| (p.1 * scale - H as f32 * q).round() + if f.lies > 0.0 { q / 2.0 } else { 0.0 }).collect();
            run(&v, h!("Offset.X"), &xs, time, wait)?;
            run(&v, h!("Offset.Y"), &ys, time, wait)?;
            let all = turns(&f, i);
            let whole: f32 = all.iter().map(|t| t.0).sum();
            // Nothing is seen of it before it sets out, nor afterwards.
            v.SetOpacity(0.0)?;
            let begins = wait.as_secs_f32();
            let total = Duration::from_secs_f32(begins + whole);
            // Whoever has come down nowhere does not go out like a lamp.
            let fades = if f.lies > 0.0 { 0.0 } else { whole * 0.25 };
            let mut seen = vec![(0.0, (begins == 0.0) as u8 as f32)];
            if begins > 0.0 {
                seen.extend([(begins - JUMP, 0.0), (begins, 1.0)]);
            }
            seen.extend([(begins + whole - fades.max(JUMP), 1.0), (begins + whole, 0.0)]);
            keys(&v, h!("Opacity"), &seen, Duration::ZERO)?;
            let place = |n: usize| -((n * W) as f32);
            let (mut pages, mut gone) = (vec![(0.0, place(all[0].1))], 0.0);
            for (t, next) in all.iter().zip(all.iter().skip(1)).filter(|t| t.0 .0 > 2.0 * JUMP) {
                gone += t.0;
                pages.extend([(gone - JUMP, pages[pages.len() - 1].1), (gone, place(next.1))]);
            }
            pages.push((whole, pages[pages.len() - 1].1));
            keys(&s, h!("Offset.X"), &pages, wait)?;
            kids.InsertAtTop(&v)?;
            self.all.push((v.cast()?, on.clone(), now + total));
        }
        Ok(())
    }
    /// Those that have gone by are let go of, together, so that nobody wakes up for each. Says when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let last = self.all.iter().map(|a| a.2).max()?;
        if now < last {
            return Some(last);
        }
        self.clear();
        None
    }
    pub fn clear(&mut self) {
        for (v, on, _) in self.all.drain(..) {
            let _ = on.Children().and_then(|k| k.Remove(&v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::crumbs::{self, Dice, Ground};
    #[test]
    fn every_picture_fits_and_every_flight_knows_which_ones_it_needs() {
        for rows in DROPS.iter().chain(&POOLS).chain(&SCRAPS).chain(&NOTES).chain(&SNORES).chain(&TURNS) {
            assert!(rows.len() <= H && rows.iter().all(|r| r.len() <= W));
        }
        let (mut d, g) = (Dice(5), Ground { panel: None, bar: Some((-900.0, 900.0, 100.0)) });
        let all = [
            crumbs::drops(&mut d, (0.0, 98.0), 9, 40.0, 1.0, &g),
            crumbs::scraps(&mut d, (0.0, 40.0), 9, 0.0, &g),
            crumbs::confetti(&mut d, (0.0, 98.0), 20, (0.0, -400.0), 100.0, &g),
            crumbs::notes(&mut d, (0.0, 0.0)),
            crumbs::snores(&mut d, (0.0, 0.0)),
        ];
        for f in all.iter().flatten() {
            let t = turns(f, 3);
            assert!(t.iter().all(|t| t.1 < COUNT && t.0 >= 0.0) && (t.iter().map(|t| t.0).sum::<f32>() - f.time - f.lies).abs() < 0.01, "{f:?}");
        }
    }
}
