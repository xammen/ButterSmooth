//! What a cover looks like: like text that was made into squares. The text is made up, and what is under the cover is never looked at.
//!
//! Everything that is known of the picture goes through `Eye`, and that has no pixel for a place under any cover or beyond the crop. What
//! is seen around a cover says what colour the page has, how its lines lie and how dark they are; the letters come from a number that
//! belongs to the cover. They lie still on the picture, and a cover that is moved goes over them.
use super::Area;
use std::sync::OnceLock;

/// So far around a cover something can make a difference to it, in units of the interface: up and down, and to the sides.
const REACH: (f32, f32) = (120.0, 200.0);
/// All that is looked at for this cover lies in here.
pub fn reach(a: Area, k: f32) -> Area {
    let (x, y) = ((REACH.1 * k).ceil() as i32, (REACH.0 * k).ceil() as i32 + 1);
    Area { x: a.x - x, y: a.y - y, w: a.w + 2 * x, h: a.h + 2 * y }
}

/// The only one who has the picture. Nobody else in here can read a pixel of it.
mod eye {
    use super::Area;
    pub struct Eye<'a> {
        bgra: &'a [u8],
        w: i32,
        /// Beyond this nothing is seen, and nothing in any of those.
        part: Area,
        hidden: Vec<Area>,
    }
    impl<'a> Eye<'a> {
        pub fn new(bgra: &'a [u8], (w, h): (i32, i32), part: Area, hidden: impl Iterator<Item = Area>) -> Eye<'a> {
            assert_eq!(bgra.len(), w as usize * h as usize * 4);
            let part = part.meet(Area::new(0, 0, w, h));
            Eye { bgra, w, part, hidden: hidden.filter(|o| !o.meet(part).is_empty()).collect() }
        }
        pub fn at(&self, x: i32, y: i32) -> Option<[u8; 3]> {
            if !self.part.contains(x, y) || self.hidden.iter().any(|o| o.contains(x, y)) {
                return None;
            }
            let i = (y as usize * self.w as usize + x as usize) * 4;
            Some([self.bgra[i], self.bgra[i + 1], self.bgra[i + 2]])
        }
        /// What can be seen of this row between two places, piece by piece, each with where it begins.
        pub fn row(&self, y: i32, from: i32, to: i32, mut f: impl FnMut(i32, &[[u8; 4]])) {
            if y < self.part.y || y >= self.part.bottom() {
                return;
            }
            let (mut x, to) = (from.max(self.part.x), to.min(self.part.right()));
            let here = |o: &&Area| y >= o.y && y < o.bottom() && !o.is_empty();
            while x < to {
                if let Some(o) = self.hidden.iter().filter(here).find(|o| x >= o.x && x < o.right()) {
                    x = o.right();
                    continue;
                }
                let end = self.hidden.iter().filter(here).filter(|o| o.x > x).map(|o| o.x).min().unwrap_or(to).min(to);
                let row = y as usize * self.w as usize;
                f(x, self.bgra[(row + x as usize) * 4..(row + end as usize) * 4].as_chunks::<4>().0);
                x = end;
            }
        }
    }
}
use eye::Eye;

/// Blue, green and red.
type Tone = [f32; 3];
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn blend(a: Tone, b: Tone, t: f32) -> Tone {
    std::array::from_fn(|i| mix(a[i], b[i], t))
}
fn far(a: Tone, b: Tone) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}
fn tone(c: [u8; 3]) -> Tone {
    c.map(|v| v as f32)
}
fn bytes(c: Tone) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}
/// Pixels of a row, eight by eight, without those eights that are nothing but this ground. A page is mostly that.
fn inked(s: &[[u8; 4]], g: [u8; 3]) -> impl Iterator<Item = (usize, &[[u8; 4]])> {
    let g = u32::from_le_bytes([g[0], g[1], g[2], 0]);
    let bare = move |c: &[[u8; 4]]| c.iter().fold(0, |a, p| a | (u32::from_le_bytes(*p) & 0xff_ffff ^ g)) == 0;
    s.chunks(8).enumerate().filter(move |c| !bare(c.1)).map(|(i, c)| (i * 8, c))
}
/// How many of them are further than that from the ground, for two distances at once.
fn beyond(s: &[[u8; 4]], g: [u8; 3], far: [u8; 2]) -> [u32; 2] {
    let mut n = [0; 2];
    #[cfg(target_arch = "x86_64")]
    let s = {
        use std::arch::x86_64::*;
        let (all, rest) = s.as_chunks::<4>();
        // Safety: every x86-64 has SSE2, and each load takes the 16 bytes of its four pixels.
        unsafe {
            let ground = _mm_set1_epi32(i32::from_le_bytes([g[0], g[1], g[2], 0]));
            // The fourth byte is never far from anything.
            let colours = _mm_set1_epi32(0xff_ffff);
            let far = far.map(|v| _mm_set1_epi8(v as i8));
            let mut sums = [_mm_setzero_si128(); 2];
            for c in all {
                let c = _mm_and_si128(_mm_loadu_si128(c.as_ptr().cast()), colours);
                let d = _mm_or_si128(_mm_subs_epu8(c, ground), _mm_subs_epu8(ground, c));
                for (sum, far) in sums.iter_mut().zip(far) {
                    let near = _mm_cmpeq_epi32(_mm_subs_epu8(d, far), _mm_setzero_si128());
                    *sum = _mm_sub_epi32(*sum, near);
                }
            }
            for (n, sum) in n.iter_mut().zip(sums) {
                let mut near = [0u32; 4];
                _mm_storeu_si128(near.as_mut_ptr().cast(), sum);
                *n = all.len() as u32 * 4 - near.iter().sum::<u32>();
            }
        }
        rest
    };
    for p in s {
        let d = off(p, g);
        n.iter_mut().zip(far).for_each(|(n, far)| *n += (d > far) as u32);
    }
    n
}
fn off(p: &[u8; 4], g: [u8; 3]) -> u8 {
    p[0].abs_diff(g[0]).max(p[1].abs_diff(g[1])).max(p[2].abs_diff(g[2]))
}
/// From 0 to 1, always the same for the same numbers.
fn chance<const N: usize>(of: [i32; N]) -> f32 {
    let mut h = 2_166_136_261u32;
    for v in of {
        h = (h ^ v as u32).wrapping_mul(16_777_619);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
    }
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The colour most of a small place has, and how much of it is about that.
#[derive(Clone, Copy)]
struct Patch {
    c: Tone,
    plain: f32,
}
fn patch(eye: &Eye, a: Area, k: f32) -> Option<Patch> {
    // Letters never are what there is most of. So many places are enough, however large it is.
    let step = |long: i32| (k.round() as i32).max(1).max(long / 40);
    let (sx, sy) = (step(a.w), step(a.h));
    let mut seen: Vec<[u8; 3]> = Vec::with_capacity(128);
    for y in (a.y..a.bottom()).step_by(sy as usize) {
        seen.extend((a.x..a.right()).step_by(sx as usize).filter_map(|x| eye.at(x, y)));
    }
    let first = *seen.first()?;
    if seen.iter().all(|c| *c == first) {
        return Some(Patch { c: tone(first), plain: 1.0 });
    }
    let mut kinds: Vec<([u8; 3], u32, [u32; 3])> = Vec::with_capacity(16);
    for c in &seen {
        let of = c.map(|v| v >> 4);
        let n = kinds.iter().position(|q| q.0 == of).unwrap_or_else(|| {
            kinds.push((of, 0, [0; 3]));
            kinds.len() - 1
        });
        kinds[n].1 += 1;
        (0..3).for_each(|i| kinds[n].2[i] += c[i] as u32);
    }
    let mean = |q: &([u8; 3], u32, [u32; 3])| q.2.map(|v| v as f32 / q.1 as f32);
    let best = kinds.iter().rev().max_by_key(|q| q.1)?;
    let c = mean(best);
    let near: Vec<_> = kinds.iter().filter(|q| far(mean(q), c) < 18.0).collect();
    let n = near.iter().map(|q| q.1).sum::<u32>() as f32;
    let about = std::array::from_fn(|i| near.iter().map(|q| q.2[i]).sum::<u32>() as f32 / n);
    // A page is of exactly one colour, and that is the one to go on with: letters with coloured edges would tint the mean.
    let mut same: Vec<[u8; 3]> = seen.iter().filter(|c| c.map(|v| v >> 4) == best.0).copied().collect();
    same.sort_unstable();
    let top = same.chunk_by(|a, b| a == b).max_by_key(|r| r.len())?;
    Some(Patch { c: if top.len() as f32 > best.1 as f32 * 0.4 { tone(top[0]) } else { about }, plain: n / seen.len() as f32 })
}

/// A line of text that can be seen: its rows, where its small letters begin and what they stand on.
#[derive(Clone)]
struct Line {
    a: i32,
    b: i32,
    x: f32,
    base: f32,
    ink: Tone,
    ground: Tone,
    /// How much of its place is ink.
    dense: f32,
    /// Where on it something is written.
    spans: Vec<(f32, f32)>,
    cut: bool,
}
impl Line {
    fn body(&self) -> f32 {
        self.base - self.x
    }
    fn like(&self, o: &Line, k: f32) -> bool {
        (self.body() - o.body()).abs() <= (1.5 * k).max(0.2 * self.body())
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Up,
    Down,
    /// Beside the cover: all of it, whatever is there.
    Along,
}
/// The lines in this part, and how far it goes on in the same colour that way.
fn lines(eye: &Eye, a: Area, ground: Tone, way: Way, k: f32) -> (Vec<Line>, i32) {
    let (g, unit) = (bytes(ground), |v: f32| (v * k).round().max(1.0));
    let mut rows: Vec<(i32, u32)> = vec![];
    let (mut odd, mut end) = (0, a.h);
    for i in 0..a.h {
        let y = if way == Way::Up { a.bottom() - 1 - i } else { a.y + i };
        let (mut n, mut much, mut other) = (0, 0u32, 0u32);
        eye.row(y, a.x, a.right(), |_, s| {
            n += s.len();
            let [m, o] = beyond(s, g, [34, 12]);
            (much, other) = (much + m, other + o);
        });
        let full = n > 0 && other as f32 > n as f32 * 0.86;
        if way != Way::Along && full {
            odd += 1;
            if odd as f32 > unit(3.0) {
                // Another ground begins there.
                rows.truncate(rows.len() + 1 - odd);
                end = i + 1 - odd as i32;
                break;
            }
        } else {
            odd = 0;
        }
        rows.push((y, if full { 0 } else { much }));
    }
    if way == Way::Up {
        rows.reverse();
    }
    // Rows with ink in them, one below the other.
    let mut runs: Vec<(i32, Vec<u32>)> = vec![];
    let (mut open, mut gap) = (false, 0);
    for (y, m) in rows {
        if m > 0 {
            if !open {
                runs.push((y, vec![]));
                open = true;
            }
            let r = runs.last_mut().unwrap();
            r.1.resize((y - r.0) as usize, 0);
            r.1.push(m);
            gap = 0;
        } else if open {
            gap += 1;
            open = gap as f32 <= unit(1.6);
        }
    }
    let of = |(y, m): (i32, Vec<u32>)| -> Option<Line> {
        let high = m.len() as f32;
        if high < unit(4.5) || high > unit(70.0) {
            return None;
        }
        let top = *m.iter().max()? as f32 * 0.45;
        let (i, j) = (m.iter().position(|v| *v as f32 >= top)? as i32, m.iter().rposition(|v| *v as f32 >= top)? as i32);
        let (a0, b0) = (y, y + m.len() as i32 - 1);
        // The ink is the darkest of it, or the lightest: what is furthest from the ground.
        let (mut count, mut inner) = ([0u32; 256], [0u32; 256]);
        let mut sums = vec![[0u32; 3]; 256];
        let mut cols = vec![false; a.w as usize];
        // On a fine screen every second row says as much. Which ones that are belongs to the picture.
        let fine = (k.round() as i32).clamp(1, 3);
        let mut looked = 0;
        for y in (a0..=b0).filter(|y| y % fine == 0 || j - i < 3 * fine) {
            let body = y >= a0 + i && y <= a0 + j;
            looked += body as i32;
            eye.row(y, a.x, a.right(), |x, s| {
                for (i, some) in inked(s, g) {
                    for (p, c) in some.iter().zip(&mut cols[(x - a.x) as usize + i..]) {
                        let d = off(p, g);
                        inner[d as usize] += body as u32;
                        if d > 34 {
                            count[d as usize] += 1;
                            (0..3).for_each(|n| sums[d as usize][n] += p[n] as u32);
                            *c |= body;
                        }
                    }
                }
            });
        }
        let want = (count.iter().sum::<u32>() as f32 * 0.15).max(1.0);
        let (mut n, mut ink) = (0, [0u32; 3]);
        for d in (0..256).rev() {
            if n as f32 >= want {
                break;
            }
            n += count[d];
            (0..3).for_each(|q| ink[q] += sums[d][q]);
        }
        let ink = ink.map(|v| v as f32 / n.max(1) as f32);
        let body = ((j - i + 1) as f32).max(unit(3.0));
        // The room between words is no end of what is written.
        let mut spans: Vec<(i32, i32)> = vec![];
        for x in (0..a.w).filter(|x| cols[*x as usize]) {
            match spans.last_mut() {
                Some(s) if ((x - s.1) as f32) < body * 1.15 => s.1 = x,
                _ => spans.push((x, x)),
            }
        }
        let wide = spans.iter().map(|s| s.1 - s.0 + 1).sum::<i32>();
        let full = far(ink, ground).max(1.0);
        let much = inner.iter().enumerate().map(|(d, n)| (d as f32 / full).min(1.0) * *n as f32).sum::<f32>();
        let dense = much / (wide as f32 * (looked as f32).max(unit(3.0) / fine as f32)).max(1.0);
        if dense >= 0.72 || ((j - i + 1) as f32) < unit(3.0) {
            return None;
        }
        // It may go on beyond what is seen of it here.
        let cut = a0 <= a.y || b0 >= a.bottom() - 1;
        Some(Line { a: a0, b: b0, x: (a0 + i) as f32, base: (a0 + j + 1) as f32, ink, ground, dense, spans: spans.iter().map(|s| ((s.0 + a.x) as f32, (s.1 + a.x + 1) as f32)).collect(), cut })
    };
    (runs.into_iter().filter_map(of).collect(), end)
}

/// Beside a cover: so tall are the lines that are looked at, and so far a letter may stick out of it, in units of the interface.
const MORE: f32 = 24.0;
const LETTER: f32 = 24.0;
/// What makes a difference to `rests` lies in here: a letter, the ground it lies on, and the covers that may hide a letter of that.
pub fn beside(a: Area, k: f32) -> Area {
    a.grown(((MORE.max(LETTER) + LETTER) * k).ceil() as i32 + 2)
}
/// What is left beside this cover of the letters it cuts through. It would help to guess them, so it goes as well, and nobody else may look
/// at it. So this is found before anything else and all by itself: beside the ground it only reads what hangs together with the cover.
pub fn rests(picture: &[u8], size: (i32, i32), a: Area, hidden: &[Area], keep: Area, k: f32) -> Vec<Area> {
    let unit = |v: f32| ((v * k).round() as i32).max(1);
    let (deep, wide, more) = (unit(5.0), unit(LETTER), unit(MORE));
    let part = beside(a, k).meet(keep);
    let others = hidden.iter().filter(|o| **o != a);
    // What the others may paint over makes no difference to the ground.
    let calm = Eye::new(picture, size, part, others.map(|o| Area::new(o.x - wide - 1, o.y, o.w + 2 * wide + 2, o.h)).chain([a]));
    let eye = Eye::new(picture, size, part, hidden.iter().copied().chain([a]));
    let ground = |r: Area| patch(&calm, r, k).filter(|p| p.plain > 0.45).map(|p| p.c);
    let along = || ground(Area::new(a.x, a.y - deep, a.w, deep)).or_else(|| ground(Area::new(a.x, a.bottom(), a.w, deep)));
    let mut out: Vec<Area> = vec![];
    for way in [-1, 1] {
        let first = if way < 0 { a.x - 1 } else { a.right() };
        let Some(g) = ground(Area::new(if way < 0 { a.x - deep } else { a.right() }, a.y, deep, a.h)).or_else(along) else { continue };
        let ink = |n: i32, y: i32| eye.at(first + n * way, y).is_some_and(|c| far(tone(c), g) > 30.0);
        // A letter begins at the cover and ends soon. What goes on is a line, a picture or the edge of something.
        let (top, high) = (a.y - more, a.h + 2 * more);
        let mut been: Vec<bool> = vec![];
        let mut next: Vec<(i32, i32)> = vec![];
        // How far to the side, up and down that goes on which begins here. Nothing if somebody was there already.
        let mut piece = |n: i32, y: i32| -> Option<(i32, i32, i32)> {
            if !ink(n, y) {
                return None;
            }
            been.resize((high * (wide + 1)) as usize, false);
            let mut all: Option<(i32, i32, i32)> = None;
            next.push((n, y));
            while let Some((n, y)) = next.pop() {
                if n < 0 || n > wide || y < top || y >= top + high {
                    continue;
                }
                let was = &mut been[((y - top) * (wide + 1) + n) as usize];
                if *was || !ink(n, y) {
                    continue;
                }
                *was = true;
                all = Some(all.map_or((n, y, y), |a| (a.0.max(n), a.1.min(y), a.2.max(y))));
                next.extend([(n - 1, y - 1), (n, y - 1), (n + 1, y - 1), (n - 1, y), (n + 1, y), (n - 1, y + 1), (n, y + 1), (n + 1, y + 1)]);
            }
            all
        };
        for y in a.y..a.bottom() {
            let Some((far, up, down)) = piece(0, y) else { continue };
            let tall = down - up + 1;
            if up == top || down == top + high - 1 || far + 1 > (tall * 17 / 10).clamp(unit(9.0), wide) {
                continue;
            }
            // With the dot or the accent over it, which is no wider than the letter.
            let (mut end, mut head) = (far, up);
            for y in ((up - unit(5.0)).max(a.y)..up).rev() {
                for n in 0..=far {
                    if let Some(o) = piece(n, y).filter(|o| o.0 <= end + unit(2.0) && o.1 > y - unit(5.0)) {
                        (end, head) = (end.max(o.0), head.min(o.1));
                    }
                }
            }
            let (from, to) = ((head - 1).max(a.y), (down + 2).min(a.bottom()));
            let one = Area::new(if way < 0 { a.x - end - 2 } else { a.right() }, from, end + 2, to - from).meet(keep);
            if !one.is_empty() {
                out.push(one);
            }
        }
    }
    out
}

/// All that is known about a cover, and none of it is from under one.
struct Around {
    /// The ground at places along each edge: above, below, left and right.
    edge: [Vec<Option<Patch>>; 4],
    /// What most of it lies on, if that is of one colour.
    page: Option<Tone>,
    up: Vec<Line>,
    down: Vec<Line>,
    left: Vec<Line>,
    right: Vec<Line>,
    /// Thin lines that go in on one side and come out on the other: down or across, from where to where in the cover, and the colour.
    rules: Vec<(bool, i32, i32, Tone)>,
    /// The cover with all that goes beside it. From there on to the sides something can be seen.
    sides: (i32, i32),
    /// Somebody has written something near it, on whatever ground, and so tall are the small letters there.
    written: Option<f32>,
}
fn round_up(a: i32, b: i32) -> usize {
    (a + b - 1).div_euclid(b).max(1) as usize
}
fn look(eye: &Eye, r: Area, rests: &[Area], k: f32) -> Around {
    let unit = |v: f32| ((v * k).round() as i32).max(1);
    let bottom = r.bottom();
    let (x0, x1) = rests.iter().fold((r.x, r.right()), |a, o| (a.0.min(o.x), a.1.max(o.right())));
    let (step, deep, wide) = (unit(7.0), unit(5.0), unit(9.0));
    // Along a very long side they are further apart, and still leave nothing out.
    let places = |long: i32| (round_up(long, step.max(long / 72)) + 1).max(2);
    let (nx, ny) = (places(r.w), places(r.h));
    let along = |n: usize, from: i32, long: i32| move |i: usize| (from + (i as i64 * long as i64 / (n as i64 - 1)) as i32, from, from + long);
    let part = |(at, from, to): (i32, i32, i32)| {
        let wide = wide.max((to - from) / 140);
        (from.max(at - wide), to.min(at + wide))
    };
    let across = |y: i32| -> Vec<_> { (0..nx).map(along(nx, r.x, r.w)).map(part).map(|(a, b)| patch(eye, Area::new(a, y, b - a, deep), k)).collect() };
    let down_ = |x: i32| -> Vec<_> { (0..ny).map(along(ny, r.y, r.h)).map(part).map(|(a, b)| patch(eye, Area::new(x, a, deep, b - a), k)).collect() };
    let edge = [across(r.y - deep), across(bottom), down_(x0 - deep), down_(x1)];
    // The ground of a side, if most of it is of one.
    let most = |e: &[Option<Patch>]| -> Option<Tone> {
        let plain: Vec<Tone> = e.iter().flatten().filter(|p| p.plain > 0.5).map(|p| p.c).collect();
        let (n, c) = plain.iter().map(|c| (plain.iter().filter(|o| far(**o, *c) < 14.0).count(), *c)).fold((0, [0.0; 3]), |a, b| if b.0 > a.0 { b } else { a });
        (n > 0 && n as f32 >= e.len() as f32 * 0.45).then_some(c)
    };
    let sides = [most(&edge[0]), most(&edge[1]), most(&edge[2]), most(&edge[3])];
    let known: Vec<Tone> = sides.iter().flatten().copied().collect();
    let page =
        known.iter().map(|c| (known.iter().filter(|o| far(**o, *c) < 14.0).count(), *c)).fold(None, |a: Option<(usize, Tone)>, b| if a.is_none_or(|a| b.0 > a.0) { Some(b) } else { a }).map(|p| p.1);
    let own = |l: &Line| page.is_some_and(|p| far(l.ground, p) < 20.0);

    let mut written: Option<f32> = None;
    // Around a very large cover there are enough lines close to it.
    let high = unit(if r.w > unit(400.0) { 0.6 * REACH.0 } else { REACH.0 });
    // Above and below: first on the ground beside the cover, and then only whether there is anything at all.
    let mut beyond = |way: Way, ground: Option<Tone>| -> Vec<Line> {
        // The whole of the lines tells more than the piece of them that lies over the cover, and does not change with every step to the side.
        // So it is looked at as far as the page goes, in columns that belong to the picture.
        let col = unit(24.0);
        let y = if way == Way::Up { r.y - unit(40.0) } else { bottom };
        let same = |x: i32| ground.is_some_and(|g| patch(eye, Area::new(x, y, col, unit(40.0)), k).is_some_and(|p| far(p.c, g) < 20.0));
        let (first, last) = (r.x.div_euclid(col), (r.right() - 1).div_euclid(col) + 1);
        let from = first - (1..=4).take_while(|n| same((first - n) * col)).count() as i32;
        let to = last + (0..4).take_while(|n| same((last + n) * col)).count() as i32;
        let (l, w) = if from < first { (from * col, r.right() - from * col) } else { (r.x, r.w) };
        let w = if to > last { to * col - l } else { w };
        let at = |from: i32, h: i32| if way == Way::Up { Area::new(l, r.y - from - h, w, h) } else { Area::new(l, bottom + from, w, h) };
        let (mut found, mut from, mut ground, known) = (vec![], 0, ground, ground.is_some());
        for n in 0..4 {
            if from >= high {
                break;
            }
            let g = match ground.take() {
                Some(g) => g,
                None => match patch(eye, at(from, deep.min(high - from)), k) {
                    Some(p) if p.plain > 0.5 => p.c,
                    _ => break,
                },
            };
            let (l, long) = lines(eye, at(from, high - from), g, way, k);
            // The nearest one.
            let one = if way == Way::Up { l.last() } else { l.first() };
            written = written.or(one.map(|l| l.body()));
            if n == 0 && known {
                found = l;
            }
            from += long.max(1) + unit(1.0);
            if written.is_some() {
                break;
            }
        }
        found.retain(|l| !l.cut && if way == Way::Up { l.b < r.y - 1 } else { l.a > bottom });
        found
    };
    let up = beyond(Way::Up, sides[0]);
    let mut down = beyond(Way::Down, sides[1]);
    down.retain(own);
    // Beside it all of a line can be seen, and that of which the cover has only a piece is as tall as the rest.
    let more = unit(MORE);
    // A letter ends above and below, and what does not is the edge of something else.
    let ends = |x: i32, g: Tone| {
        let (top, long) = (r.y - more, r.h + 2 * more);
        let seen = (0..24).filter_map(|i| eye.at(x, top + (i * long + long / 2) / 24));
        let (n, odd) = seen.fold((0, 0), |a, c| (a.0 + 1, a.1 + (far(tone(c), g) > 12.0) as i32));
        n > 0 && odd * 10 > n * 8
    };
    // To a side as far as its ground goes.
    let goes = |mut x: i32, way: i32, g: Tone| {
        let col = unit(12.0);
        for _ in 0..if r.h > unit(200.0) { 8 } else { 16 } {
            let next = if way < 0 { (x - 1).div_euclid(col) * col } else { (x.div_euclid(col) + 1) * col };
            match patch(eye, Area::new(x.min(next), r.y, (x - next).abs(), r.h), k) {
                Some(p) if far(p.c, g) <= 20.0 => {
                    let mut all = if way < 0 { (next..x).rev().collect::<Vec<_>>() } else { (x..next).collect() }.into_iter();
                    if let Some(n) = all.position(|x| ends(x, g)) {
                        return x + n as i32 * way;
                    }
                    x = next
                }
                _ => break,
            }
        }
        x
    };
    let (from, to) = (sides[2].map_or(x0, |g| goes(x0, -1, g)), sides[3].map_or(x1, |g| goes(x1, 1, g)));
    // What is cut at the far end and as wide as it is high is the corner of something, and no word. Beside the cover it is a letter
    // that is cut, and nobody knows how tall that is.
    let real = |l: &Line, end: &dyn Fn(&(f32, f32)) -> bool| l.spans.iter().any(|s| !end(s) || s.1 - s.0 > 1.6 * l.body());
    let beside = |x: i32, w: i32, g: Option<Tone>| -> Vec<Line> {
        let all = g.filter(|_| w > 0).map_or(vec![], |g| lines(eye, Area::new(x, r.y - more, w, r.h + 2 * more), g, Way::Along, k).0);
        all.into_iter().filter(|l| l.x + 0.25 * l.body() < bottom as f32 && l.base - 0.25 * l.body() > r.y as f32).collect()
    };
    let mut left = beside(from, x0 - from, sides[2]);
    let mut right_ = beside(x1, to - x1, sides[3]);

    written = written.or(left.first().or(right_.first()).map(|l| l.body()));
    left.retain(|l| own(l) && real(l, &|s| s.0 <= from as f32 + 1.0 || s.1 >= x0 as f32 - 1.0));
    right_.retain(|l| own(l) && real(l, &|s| s.1 >= to as f32 - 1.0 || s.0 <= x1 as f32 + 1.0));

    let mut rules = vec![];
    let thin = |n: i32, at: &dyn Fn(i32, i32) -> (i32, i32), g: Option<Tone>| -> Vec<(i32, i32, Tone)> {
        let mut l: Vec<(i32, i32, Tone)> = vec![];
        let mut open = false;
        let Some(g) = g else { return l };
        for i in 0..n {
            // It goes straight on away from the cover, or it is part of a letter.
            let two = [0, unit(3.0)].map(|out| at(i, out)).map(|(x, y)| eye.at(x, y).map(tone));
            let c = if let [Some(a), Some(b)] = two { (far(a, b) < 5.0).then_some(a) } else { None };
            match c.filter(|c| far(*c, g) > 7.0) {
                Some(_) if open => l.last_mut().unwrap().1 = i,
                Some(c) => {
                    l.push((i, i, c));
                    open = true;
                }
                None => open = false,
            }
        }
        l.retain(|v| ((v.1 - v.0) as f32) < 2.5 * k && v.0 > 0 && v.1 < n - 1);
        l
    };
    let mut pairs = |a: Vec<(i32, i32, Tone)>, b: Vec<(i32, i32, Tone)>, down: bool| {
        for p in &a {
            rules.extend(b.iter().filter(|q| (p.0 - q.0).abs() <= 1 && far(p.2, q.2) < 12.0).take(1).map(|_| (down, p.0, p.1 + 1, p.2)));
        }
    };
    pairs(thin(r.h, &|i, out| (x0 - 1 - out, r.y + i), sides[2]), thin(r.h, &|i, out| (x1 + out, r.y + i), sides[3]), false);
    pairs(thin(r.w, &|i, out| (r.x + i, r.y - 1 - out), sides[0]), thin(r.w, &|i, out| (r.x + i, bottom + out), sides[1]), true);
    Around { edge, page, up, down, left, right: right_, rules, sides: (x0, x1), written }
}

/// A line of text that is made up.
struct Row {
    x: f32,
    base: f32,
    ink: Tone,
    dense: f32,
    ground: Option<Tone>,
    spans: Vec<(f32, f32)>,
    /// Its letters belong to this, so they stay the same as long as it is the same line.
    key: i32,
}
/// What is known of one while it is not decided yet how far it goes.
struct Plan {
    x: f32,
    base: f32,
    ink: Tone,
    dense: f32,
    ground: Option<Tone>,
    cut: bool,
    /// Something goes on there, beside the cover: right at its edge, or after a gap.
    ends: [Option<bool>; 2],
    alone: bool,
    made: bool,
}
/// The middles of lines that far apart. While the cover gets larger they stay where they are.
fn spread(top: f32, high: f32, step: f32) -> impl Iterator<Item = f32> {
    let n = (high / step).round().max(1.0);
    let first = if n == 1.0 { high / 2.0 } else { (step / 2.0).min(high / n / 2.0) };
    let step = step.min(high / n);
    (0..n as i32).map(move |i| top + first + step * i as f32)
}
/// How the made-up lines lie: on those that go on beside the cover, and then as the ones above and below go on.
fn layout(s: &Around, r: Area, k: f32, seed: i32) -> Vec<Row> {
    let (left, right, top, bottom) = (r.x as f32, r.right() as f32, r.y as f32, r.bottom() as f32);
    let (wide, high) = (r.w as f32, r.h as f32);
    let mut out: Vec<Plan> = vec![];
    for (l, n) in s.left.iter().map(|l| (l, 0)).chain(s.right.iter().map(|l| (l, 1))) {
        let (first, last) = (l.spans[0].0, l.spans[l.spans.len() - 1].1);
        let gap = if n == 1 { first - s.sides.1 as f32 } else { s.sides.0 as f32 - last } / l.body();
        // Where a letter goes, the word went on.
        let cut = if n == 1 { s.sides.1 > r.right() } else { s.sides.0 < r.x };
        let touch = (gap < 0.9).then_some(gap > 0.12 && !cut);
        match out.iter_mut().find(|o| (o.base - l.base).abs() < 0.55 * (o.base - o.x) + 2.0 * k) {
            Some(o) => {
                if o.cut && !l.cut {
                    (o.x, o.base, o.ink, o.dense, o.cut) = (l.x, l.base, l.ink, l.dense, false);
                }
                o.ends[n] = o.ends[n].or(touch);
            }
            None => {
                let mut ends = [None; 2];
                ends[n] = touch;
                out.push(Plan { x: l.x, base: l.base, ink: l.ink, dense: l.dense, ground: Some(l.ground), cut: l.cut, ends, alone: false, made: false });
            }
        }
    }
    let near: Vec<&Line> = s.up.iter().rev().collect();
    let next: Vec<&Line> = s.down.iter().collect();
    let same = |l: &[&Line]| l.len() > 1 && l[0].like(l[1], k);
    let above = || match (near.first(), next.first()) {
        (Some(a), Some(b)) => top - a.base <= b.a as f32 - bottom,
        (a, _) => a.is_some(),
    };
    // The kind of text it is: (x, base, ink, dense, ground) of a line like those.
    let of = |l: &&Line| (l.x, l.base, l.ink, l.dense, Some(l.ground));
    // A few letters beside the cover say less about how tall they are than a whole line above or below.
    for o in &mut out {
        let h = o.base - o.x;
        if let Some(l) = [near.first(), next.first()].into_iter().flatten().find(|l| (l.body() - h).abs() < 0.22 * l.body()) {
            o.x = o.base - l.body();
            if far(l.ink, o.ink) < 60.0 {
                (o.ink, o.dense) = (l.ink, l.dense);
            }
        }
    }
    let own = out.iter().find(|o| !o.cut).map(|o| (o.x, o.base, o.ink, o.dense, o.ground));
    let kind = own.or_else(|| {
        let up = match (same(&near), same(&next)) {
            (true, false) => true,
            (false, true) => false,
            _ => match (near.first(), next.first()) {
                // Under a heading comes text, and not another heading.
                (Some(a), Some(b)) if a.body().max(b.body()) > 1.3 * a.body().min(b.body()) => a.body() < b.body(),
                _ => above(),
            },
        };
        if up {
            near.first().map(of)
        } else {
            next.first().map(of)
        }
    });
    let kind = kind.or_else(|| out.first().map(|o| (o.x, o.base, o.ink, o.dense, o.ground)));
    let mut free = false;
    let mut step = 0.0;
    if let Some((x, base, ink, dense, ground)) = kind {
        let h = base - x;
        let alike = |b: f32| (b - h).abs() <= (1.5 * k).max(0.2 * b);
        let mut d: Vec<f32> = vec![];
        for l in [&near, &next] {
            d.extend(l.windows(2).take(3).filter(|w| w[1].like(w[0], k) && alike(w[1].body())).map(|w| (w[1].base - w[0].base).abs()));
        }
        let mut mine: Vec<f32> = out.iter().filter(|o| alike(o.base - o.x)).map(|o| o.base).collect();
        mine.sort_by(f32::total_cmp);
        d.extend(mine.windows(2).map(|w| w[1] - w[0]));
        d.sort_by(f32::total_cmp);
        step = if d.is_empty() { h * 3.1 } else { d[d.len() / 2] };
        if step > h * 7.0 {
            step = h * 3.1;
        }
        let mut known: Vec<f32> = [near.first(), next.first()].into_iter().flatten().filter(|l| alike(l.body())).map(|l| l.base).chain(out.iter().map(|o| o.base)).collect();
        known.sort_by(f32::total_cmp);
        let fits = if known.len() == 2 && out.is_empty() { ((known[1] - known[0]) / step).fract() - 0.5 } else { 1.0 };
        let mut more = vec![];
        if known.is_empty() || fits.abs() <= 0.4 {
            free = true;
            more.extend(spread(top, high, step).map(|y| y + h * 0.45));
        } else {
            for w in known.windows(2) {
                let n = ((w[1] - w[0]) / step).round() as i32;
                more.extend((1..n).map(|j| mix(w[0], w[1], j as f32 / n as f32)));
            }
            let (mut y, end) = (known[0] - step, known[known.len() - 1]);
            while y > top {
                more.push(y);
                y -= step;
            }
            y = end + step;
            while y < bottom + step {
                more.push(y);
                y += step;
            }
        }
        // One that would stick out above or below would be seen there, and nothing is.
        for y in more {
            if y - h >= top - 0.12 * h && y <= bottom + 0.12 * h && !out.iter().any(|o| (o.base - y).abs() < step * 0.6) {
                out.push(Plan { x: y - h, base: y, ink, dense, ground, cut: false, ends: [None; 2], alone: false, made: true });
            }
        }
    }
    if out.is_empty() {
        // Where nobody has written anything there is nothing to make up.
        let Some(tall) = s.written else { return vec![] };
        let g = s.page.unwrap_or([128.0; 3]);
        let tall = tall.clamp(4.0 * k, 9.0 * k).min((high * 0.6).max(4.0 * k));
        let light = g[2] * 0.3 + g[1] * 0.59 + g[0] * 0.11;
        let grey = g.iter().copied().fold(0.0, f32::max) - g.iter().copied().fold(255.0, f32::min) < 40.0;
        let ink = match kind {
            Some(q) => q.2,
            None if light > 150.0 => g.map(|v| v * 0.22),
            None if light < 70.0 && grey => g.map(|v| mix(v, 240.0, 0.9)),
            None => [255.0; 3],
        };
        for y in spread(top, high, if step > 0.0 { step } else { tall * 3.1 }) {
            let base = y + tall * 0.5;
            out.push(Plan { x: base - tall, base, ink, dense: 0.42, ground: s.page, cut: false, ends: [None; 2], alone: true, made: false });
        }
    }
    // Where on each line something is written: where it is above and below, there and at the same places.
    out.sort_by(|a, b| a.base.total_cmp(&b.base));
    let first = out[0].base - out[0].x;
    let about = |l: &&&Line| l.body() > first * 0.6 && l.body() < first * 1.6;
    let model: Vec<&Line> = [near.iter().find(about), next.iter().find(about)].into_iter().flatten().copied().collect();
    let count = out.len();
    out.into_iter()
        .enumerate()
        .map(|(i, l)| {
            let h = l.base - l.x;
            let key = if l.alone || l.made && free { 1000 + i as i32 } else { (l.base / (9.0 * k)).round() as i32 };
            let as_there = model.iter().find(|m| m.spans.iter().any(|v| v.1 > left && v.0 < right)).filter(|_| l.ends == [None; 2] && !l.alone);
            let (ink, dense) = as_there.map_or((l.ink, l.dense), |m| (m.ink, m.dense));
            let some = |q: i32| chance([seed, key, q]);
            let beyond = 9.0 * h;
            let from = if l.ends[0] == Some(true) { left + h * 0.2 } else { left - beyond };
            let to = if l.ends[1] == Some(true) { right - h * 0.2 } else { right + beyond };
            let mut spans: Vec<(f32, f32)> = vec![];
            if l.ends[0].is_some() && l.ends[1].is_some() {
                spans.push((from, to));
            } else {
                for (n, m) in model.iter().enumerate() {
                    for v in &m.spans {
                        let other = model.get(1 - n);
                        let near = |f: &dyn Fn(&(f32, f32)) -> f32| other.is_some_and(|o| o.spans.iter().any(|w| f(w).abs() < h * 0.5));
                        let (both, begin) = (near(&|w| w.1 - v.1), near(&|w| w.0 - v.0));
                        // Two that end at the same place do so because of an edge; where only they begin alike, the ends differ.
                        let from = if both && !begin { v.0 - (some(3) * 2.0 - 1.0) * 1.2 * h } else { v.0 };
                        spans.push((from, if both { v.1 } else { v.1 - ((some(4) * 2.0 - 1.0) * 3.0 * h).abs() }));
                    }
                }
                let long = |q: i32| (h * mix(3.0, 8.0, some(q))).max(wide * mix(0.6, 0.9, some(q)));
                if l.ends[0].is_some() {
                    spans.push((from, left + long(5)));
                }
                if l.ends[1].is_some() {
                    spans.push((right - long(6), to));
                }
                spans.retain(|v| v.1 > left + h * 0.4 && v.0 < right - h * 0.4);
                if spans.is_empty() {
                    let one = l.alone && count == 1;
                    let pad = if one { (h * 0.7).max(wide * mix(0.05, 0.17, chance([seed, 9]))) } else { h * 0.7 };
                    let less = if one {
                        0.0
                    } else if i == count - 1 && count > 1 {
                        mix(0.25, 0.5, chance([seed, 8]))
                    } else {
                        mix(0.0, 0.12, some(7))
                    };
                    spans.push((if l.ends[0].is_some() { left - beyond } else { left + pad }, if l.ends[1].is_some() { right + beyond } else { right - pad - less * wide }));
                }
            }
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut all: Vec<(f32, f32)> = vec![];
            for v in spans {
                match all.last_mut() {
                    Some(p) if v.0 < p.1 + h * 0.9 => p.1 = p.1.max(v.1),
                    _ => all.push(v),
                }
            }
            Row { x: l.x, base: l.base, ink, dense, ground: l.ground, spans: all, key }
        })
        .collect()
}

/// Letters that never were a word: two rows above, five of the small letters, two below. The last seven are figures.
const GLYPHS: [&str; 26] = [
    ".....|.....|.###.|....#|.####|#...#|.####|.....|.....",
    ".....|.....|.###.|#...#|#####|#....|.###.|.....|.....",
    ".....|.....|.####|#....|.###.|....#|####.|.....|.....",
    "..#|...|.##|..#|..#|..#|..#|...|...",
    ".....|.....|####.|#...#|#...#|#...#|#...#|.....|.....",
    ".#..|.#..|####|.#..|.#..|.#..|..##|....|....",
    "....|....|#.##|##..|#...|#...|#...|....|....",
    ".....|.....|#...#|#...#|#...#|#...#|.####|.....|.....",
    ".#|.#|.#|.#|.#|.#|.#|..|..",
    ".....|.....|.###.|#...#|#...#|#...#|.###.|.....|.....",
    "....#|....#|.####|#...#|#...#|#...#|.####|.....|.....",
    "....|....|.###|#...|#...|#...|.###|....|....",
    ".....|.....|####.|#...#|#...#|#...#|####.|#....|#....",
    ".......|.......|######.|#..#..#|#..#..#|#..#..#|#..#..#|.......|.......",
    "...#.|..#..|.###.|#...#|#####|#....|.###.|.....|.....",
    ".....|.....|.####|#...#|#...#|#...#|.####|....#|.###.",
    ".....|.....|#...#|#...#|.#.#.|.#.#.|..#..|.....|.....",
    "#....|#....|####.|#...#|#...#|#...#|#...#|.....|.....",
    "....|....|.##.|#..#|#..#|#..#|.##.|....|....",
    "....|....|..#.|.##.|..#.|..#.|..#.|....|....",
    "....|....|###.|...#|.##.|#...|####|....|....",
    "....|....|####|..#.|.##.|...#|###.|....|....",
    "....|....|..#.|.##.|#.#.|####|..#.|....|....",
    "....|....|####|#...|###.|...#|###.|....|....",
    "....|....|.##.|#...|###.|#..#|.##.|....|....",
    "....|....|.##.|#..#|.###|...#|.##.|....|....",
];
/// How many of them are letters.
const LETTERS: usize = 18;
/// Which of the letters there is how often.
const OFTEN: &[u8] = b"1110003333344445566777788889999aabbccddeee0fg1h";
struct Glyph {
    wide: usize,
    /// One bit for each column, from the left.
    rows: [u8; 9],
}
/// The letters, and how much of a line of them is ink.
fn letters() -> &'static (Vec<Glyph>, f32) {
    static ALL: OnceLock<(Vec<Glyph>, f32)> = OnceLock::new();
    ALL.get_or_init(|| {
        let one = |g: &&str| {
            let mut rows = [0; 9];
            for (r, line) in rows.iter_mut().zip(g.split('|')) {
                *r = line.bytes().enumerate().filter(|b| b.1 == b'#').fold(0, |a, b| a | 1 << b.0);
            }
            Glyph { wide: g.find('|').unwrap(), rows }
        };
        let all: Vec<Glyph> = GLYPHS.iter().map(one).collect();
        const LONG: f32 = 20_000.0;
        let mut ink = 0;
        write(&all, 1, 1, 1.0, LONG, |g, _| ink += g.rows[2..7].iter().map(|r| r.count_ones()).sum::<u32>());
        (all, ink as f32 / (LONG * 5.0))
    })
}
/// Letter after letter from the left edge of the picture to `end`, `u` for each column of them.
fn write<'a>(all: &'a [Glyph], seed: i32, key: i32, u: f32, end: f32, mut put: impl FnMut(&'a Glyph, f32)) {
    let mut x = -chance([seed, key]) * 45.0 * u;
    let mut n = 0;
    while x < end {
        let some = |q: i32| chance([seed, key, n, q]);
        let (w, figures) = (some(1), some(2) < 0.12);
        let long = if figures { 2 + (w * 4.0) as i32 } else { 1 + (w * w * 6.0 + some(3) * 4.5) as i32 };
        for q in 0..long {
            let p = some(10 + q);
            let g = if figures {
                LETTERS + (p * (all.len() - LETTERS) as f32) as usize
            } else {
                let c = OFTEN[(p * OFTEN.len() as f32) as usize];
                (if c < b'a' { c - b'0' } else { c - b'a' + 10 }) as usize
            };
            put(&all[g], x);
            x += (all[g].wide as f32 + 0.95) * u;
        }
        x += 1.95 * u;
        n += 1;
    }
}

/// Waves about as long as `s`, for one row of squares after the other. They lie still on the picture while that length changes: longer ones
/// only come and shorter ones go.
struct Waves {
    /// Two lengths one after the other, and how much there is of the second.
    two: [Wave; 2],
    much: f32,
}
struct Wave {
    s: f32,
    of: [i32; 2],
    /// For each column the knot before it, and how far it is from there.
    at: Vec<(usize, f32)>,
    first: i32,
    knots: usize,
    /// The knots of these two rows.
    rows: (i32, [Vec<f32>; 2]),
}
fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}
impl Waves {
    fn new(g: &Tile, s: f32, k: f32, seed: i32, n: i32) -> Waves {
        let l = (s / k).log2();
        let one = |l: f32| {
            let s = l.exp2() * k;
            let x = |i: usize| (g.middle(i, 0).0) / s;
            let first = x(0).floor() as i32;
            let at: Vec<_> = (0..g.nx).map(x).map(|x| ((x.floor() as i32 - first) as usize, ease(x - x.floor()))).collect();
            Wave { s, of: [seed, n + 100 * l as i32], first, knots: at.last().map_or(0, |a| a.0) + 2, at, rows: (i32::MIN, [vec![], vec![]]) }
        };
        Waves { two: [one(l.floor()), one(l.floor() + 1.0)], much: l.fract() }
    }
    /// How high they are in the middle of each square of this row, from -1 to 1.
    fn row(&mut self, y: f32, out: &mut Vec<f32>) {
        out.clear();
        for (w, much) in self.two.iter_mut().zip([1.0 - self.much, self.much]) {
            let j = (y / w.s).floor();
            let v = ease(y / w.s - j);
            if w.rows.0 != j as i32 {
                let (of, first) = (w.of, w.first);
                let knots = |j: i32| (0..w.knots as i32).map(|i| chance([of[0], of[1], first + i, j]) * 2.0 - 1.0).collect();
                w.rows = (j as i32, [knots(j as i32), knots(j as i32 + 1)]);
            }
            out.resize(w.at.len(), 0.0);
            let [a, b] = &w.rows.1;
            for (o, (i, u)) in out.iter_mut().zip(&w.at) {
                *o += mix(mix(a[*i], a[i + 1], *u), mix(b[*i], b[i + 1], *u), v) * much;
            }
        }
    }
}

/// The ground under the cover, carried on from its edges. What is the same on two sides facing each other goes straight through.
struct Ground<'a> {
    s: &'a Around,
    r: Area,
    k: f32,
    seed: i32,
    /// One side does not change from its top to its bottom.
    steady: bool,
    /// Something plain lies on something plain, and each side is of one of them from end to end. `None`: there is more to it.
    even: Option<[bool; 4]>,
    soft: [Vec<Option<Patch>>; 4],
    calm: Tone,
}
fn between(l: &[Option<Patch>], u: f32, runs: bool) -> Option<Patch> {
    let f = u.clamp(0.0, 1.0) * (l.len() - 1) as f32;
    let i = (f as usize).min(l.len() - 2);
    match (l[i], l[i + 1]) {
        (Some(a), Some(b)) => {
            let t = f - i as f32;
            let t = if !runs && far(a.c, b.c) > 40.0 { (t > 0.5) as u32 as f32 } else { t };
            Some(Patch { c: blend(a.c, b.c, t), plain: a.plain.min(b.plain) })
        }
        (a, b) => a.or(b),
    }
}
fn two(edge: &[Vec<Option<Patch>>; 4]) -> Option<[bool; 4]> {
    let all: Vec<Tone> = edge.iter().flatten().flatten().filter(|p| p.plain > 0.5).map(|p| p.c).collect();
    let one = *all.first()?;
    let other = *all.iter().find(|c| far(**c, one) >= 12.0)?;
    let of = |c: Tone| [one, other].iter().position(|o| far(*o, c) < 12.0);
    if all.iter().filter(|c| of(**c).is_none()).count() * 8 > all.len() {
        return None;
    }
    Some(std::array::from_fn(|i| {
        let mut l = edge[i].iter().flatten().filter_map(|p| of(p.c));
        let first = l.next();
        l.all(|n| Some(n) == first)
    }))
}
impl<'a> Ground<'a> {
    fn new(s: &'a Around, r: Area, k: f32, seed: i32) -> Ground<'a> {
        let steady = |l: &[Option<Patch>]| {
            let p: Vec<Patch> = l.iter().flatten().copied().collect();
            !p.is_empty() && p.iter().filter(|q| q.plain > 0.6 && far(q.c, p[p.len() / 2].c) < 12.0).count() as f32 > 0.6 * p.len() as f32
        };
        let soft = |l: &Vec<Option<Patch>>| -> Vec<Option<Patch>> {
            let m = ((l.len() as f32 * 0.16) as i32).max(2);
            let one = |i: i32| {
                let (mut c, mut n) = ([0.0; 3], 0.0);
                for j in i - m..=i + m {
                    if let Some(p) = l[j.clamp(0, l.len() as i32 - 1) as usize] {
                        let w = 1.0 - (j - i).abs() as f32 / (m + 1) as f32;
                        n += w;
                        (0..3).for_each(|q| c[q] += p.c[q] * w);
                    }
                }
                (n > 0.0).then(|| Patch { c: c.map(|v| v / n), plain: 0.0 })
            };
            (0..l.len() as i32).map(one).collect()
        };
        let all: Vec<Tone> = s.edge.iter().flatten().flatten().map(|p| p.c).collect();
        let calm = std::array::from_fn(|i| all.iter().map(|c| c[i]).sum::<f32>() / all.len().max(1) as f32);
        Ground { s, r, k, seed, steady: steady(&s.edge[2]) || steady(&s.edge[3]), even: two(&s.edge), soft: std::array::from_fn(|i| soft(&s.edge[i])), calm }
    }
    /// The colours in the middle of each square, and whether something can be written there.
    fn all(&self, g: &Tile) -> Vec<(Tone, bool)> {
        let (w, h) = (self.r.w as f32, self.r.h as f32);
        let us: Vec<f32> = (0..g.nx).map(|i| (g.middle(i, 0).0 - self.r.x as f32) / w).collect();
        let e = &self.s.edge;
        let tops: Vec<_> = us.iter().map(|u| (between(&e[0], *u, false), between(&e[1], *u, false))).collect();
        let pair = |a: Option<Patch>, b: Option<Patch>, t: f32| match (a, b) {
            (Some(a), Some(b)) => Some((blend(a.c, b.c, t.clamp(0.0, 1.0)), far(a.c, b.c), a.plain.min(b.plain))),
            (a, b) => a.or(b).map(|p| (p.c, 26.0, p.plain)),
        };
        let long = w.max(h);
        // What bends the edges of a scene, and its grain. Only made where there is one.
        let s = (20.0 * self.k).max(w.min(h) * 0.42);
        let mut waves: Vec<Waves> = vec![];
        let mut high: [Vec<f32>; 6] = Default::default();
        let mut out = Vec::with_capacity(g.nx * g.ny);
        for j in 0..g.ny {
            let y = g.middle(0, j).1;
            let v = (y - self.r.y as f32) / h;
            let (l, r) = (between(&e[2], v, false), between(&e[3], v, false));
            let mut made = false;
            for (i, (u, (t, b))) in us.iter().zip(&tops).enumerate() {
                // The corner of something lies under it, and so two sides that meet there have the same ground.
                let corner = self.even.and_then(|even| {
                    let plain = |p: &Option<Patch>, q: &Option<Patch>| p.zip(*q).filter(|(p, q)| p.plain > 0.5 && q.plain > 0.5 && far(p.c, q.c) < 12.0).map(|(p, _)| p.c);
                    let corners = [(plain(t, &l), 0, 2), (plain(t, &r), 0, 3), (plain(b, &l), 1, 2), (plain(b, &r), 1, 3)];
                    // That it ends is seen on both of them. What goes on all along is around it.
                    corners.into_iter().filter(|c| !even[c.1] && !even[c.2]).find_map(|c| c.0)
                });
                out.push(match (pair(*t, *b, v), pair(l, r, *u)) {
                    // Nothing around it can be seen: a grey that says so.
                    (None, None) => ([128.0; 3], true),
                    (Some(q), None) | (None, Some(q)) if q.2 > 0.5 && q.1 < 30.0 => (q.0, true),
                    (Some(p), Some(q)) if p.1 < 12.0 && p.2 > 0.5 || q.1 < 12.0 && q.2 > 0.5 && self.steady => {
                        let (du, dv) = ((u.min(1.0 - u) * w / long).max(0.04), (v.min(1.0 - v) * h / long).max(0.04));
                        let (a, b) = (1.0 / ((p.1 + 3.0).powi(2) * dv), 1.0 / ((q.1 + 3.0).powi(2) * du));
                        (blend(p.0, q.0, b / (a + b)), true)
                    }
                    _ if corner.is_some() => (corner.unwrap(), true),
                    _ => {
                        if waves.is_empty() {
                            waves.extend([(1.0, 40), (0.45, 41), (1.0, 44), (0.45, 45), (0.35, 42), (0.12, 46)].map(|(m, n)| Waves::new(g, s * m, self.k, self.seed, n)));
                        }
                        if !std::mem::replace(&mut made, true) {
                            waves.iter_mut().zip(&mut high).for_each(|(w, h)| w.row(y, h));
                        }
                        (self.scene(*u, v, std::array::from_fn(|n| high[n][i])), false)
                    }
                });
            }
        }
        out
    }
    /// The four edges, each the stronger the nearer it is, and bent, so that their colours run into each other as things on a photo do.
    fn scene(&self, u: f32, v: f32, waves: [f32; 6]) -> Tone {
        let (w, h) = (self.r.w as f32, self.r.h as f32);
        let e = u.min(1.0 - u).min(v).min(1.0 - v);
        let deep = (e * 3.2).clamp(0.0, 1.0);
        let bend = |at: f32, a: f32, b: f32| (at + (a + 0.45 * b) * 0.34 * deep).clamp(0.01, 0.99);
        let (u, v) = (bend(u, waves[0], waves[1]), bend(v, waves[2], waves[3]));
        let near = |i: usize, t: f32| {
            let b = between(&self.soft[i], t, true);
            // Only at the edge itself the edge can be seen as it is.
            let a = if b.is_none() || e * 7.0 < 1.0 { between(&self.s.edge[i], t, true) } else { None };
            match (a, b) {
                (Some(a), Some(b)) => Some(blend(a.c, b.c, e * 7.0)),
                (a, b) => a.or(b).map(|p| p.c),
            }
        };
        let (mut c, mut n) = ([0.0; 3], 0.0);
        for (p, d) in [(near(0, u), v * h), (near(1, u), (1.0 - v) * h), (near(2, v), u * w), (near(3, v), (1.0 - u) * w)] {
            if let Some(p) = p {
                let far = d / w.min(h) + 0.03;
                let much = 1.0 / (far * far.sqrt().sqrt());
                n += much;
                (0..3).for_each(|i| c[i] += p[i] * much);
            }
        }
        let grain = (waves[4] * 11.0 + waves[5] * 7.0) * deep;
        blend(c.map(|v| v / n), self.calm, 0.6 * (e * 2.6).clamp(0.0, 1.0)).map(|v| v + grain)
    }
}

/// So many squares, each of one colour. They lie on a grid that belongs to the picture, whatever is covered of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    pub x0: i32,
    pub y0: i32,
    /// How large a square is, in pixels.
    pub cell: i32,
    pub nx: usize,
    pub ny: usize,
    /// Row by row, and nothing of it is see-through.
    pub bgra: Vec<[u8; 4]>,
}
impl Tile {
    fn over(a: Area, cell: i32) -> Tile {
        let (x0, y0) = (a.x.div_euclid(cell) * cell, a.y.div_euclid(cell) * cell);
        Tile { x0, y0, cell, nx: round_up(a.right() - x0, cell), ny: round_up(a.bottom() - y0, cell), bgra: vec![] }
    }
    /// The middle of one of them.
    fn middle(&self, i: usize, j: usize) -> (f32, f32) {
        let at = |zero: i32, n: usize| (zero + n as i32 * self.cell) as f32 + self.cell as f32 * 0.5;
        (at(self.x0, i), at(self.y0, j))
    }
    /// The square that lies there, if there is one.
    pub fn at(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let (i, j) = ((x - self.x0).div_euclid(self.cell), (y - self.y0).div_euclid(self.cell));
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny).then(|| self.bgra[j as usize * self.nx + i as usize])
    }
    /// Less than half a square at an edge belongs to the one beside it.
    fn whole(&mut self, a: Area) {
        let ends = |from: i32, to: i32, z: i32, n: usize| {
            let (mut i, mut j) = (0, n - 1);
            if i < j && 2 * (z + self.cell - from) < self.cell {
                i += 1;
            }
            if i < j && 2 * (to - z - j as i32 * self.cell) < self.cell {
                j -= 1;
            }
            (i, j)
        };
        let ((l, r), (t, b)) = (ends(a.x, a.right(), self.x0, self.nx), ends(a.y, a.bottom(), self.y0, self.ny));
        let (nx, ny) = (self.nx, self.ny);
        for row in self.bgra.chunks_mut(nx) {
            (row[0], row[nx - 1]) = (row[l], row[r]);
        }
        if t > 0 {
            self.bgra.copy_within(t * nx..(t + 1) * nx, 0);
        }
        if b < ny - 1 {
            self.bgra.copy_within(b * nx..(b + 1) * nx, (ny - 1) * nx);
        }
    }
    /// Paint those that lie in this part, all of which it has.
    pub fn lay(&self, out: &mut [u8], w: i32, part: Area) {
        let mut y = part.y;
        while y < part.bottom() {
            let j = (y - self.y0) / self.cell;
            let end = (self.y0 + (j + 1) * self.cell).min(part.bottom());
            let row = &self.bgra[j as usize * self.nx..][..self.nx];
            let at = |y: i32| ((y * w + part.x) as usize * 4)..((y * w + part.right()) as usize * 4);
            let first = at(y);
            let mut left = out[first.clone()].as_chunks_mut::<4>().0;
            let mut i = (part.x - self.x0) / self.cell;
            let mut long = (self.x0 + (i + 1) * self.cell - part.x) as usize;
            while !left.is_empty() {
                let (now, rest) = left.split_at_mut(long.min(left.len()));
                now.fill(row[i as usize]);
                (left, i, long) = (rest, i + 1, self.cell as usize);
            }
            for y in y + 1..end {
                out.copy_within(first.clone(), at(y).start);
            }
            y = end;
        }
    }
}

/// One cover, ready to be painted: where it lies, which is a little more than was asked for if it cuts through letters, and its squares.
#[derive(Clone, Debug, PartialEq)]
pub struct Squares {
    pub parts: Vec<Area>,
    pub tile: Tile,
}
/// So large is a square, in units of the interface, and so tall are the small letters it is still for. All the text one usually reads has
/// the first of them: how tall it is can only be guessed where a few letters are left beside the cover, and that must not change them.
const CELLS: [(f32, f32); 4] = [(5.5, 10.6), (7.5, 14.5), (10.0, 20.0), (13.0, f32::MAX)];

/// The squares for one cover. `hidden` are all covers, this one too, and `keep` is what is left of the picture later.
/// `rests`: those of this one, which are hidden too.
pub fn squares(picture: &[u8], size: (i32, i32), (a, rests): (Area, &[Area]), hidden: &[Area], keep: Area, k: f32, seed: i32) -> Squares {
    let eye = Eye::new(picture, size, reach(a, k).meet(keep), hidden.iter().copied().chain([a]));
    let s = look(&eye, a, rests, k);
    let ground = Ground::new(&s, a, k, seed);
    let rows = layout(&s, a, k, seed);
    let parts = [&[a], rests].concat();
    let all = parts.iter().copied().reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Area::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    });
    let all = all.unwrap();
    // Letters only count where there are some to be seen.
    let probe = ground.all(&Tile::over(a, a.w.max(a.h) / 6 + 1));
    let paper = probe.iter().filter(|q| q.1).count() * 4 >= probe.len();
    let mut tall: Vec<f32> = rows.iter().filter(|_| paper).map(|l| (l.base - l.x) / k).collect();
    tall.sort_by(f32::total_cmp);
    let cell = match tall.get(tall.len() / 2) {
        Some(h) => CELLS.iter().find(|c| *h < c.1).unwrap_or(&CELLS[3]).0,
        None => CELLS[0].0,
    };
    let mut tile = Tile::over(all, ((cell * k).round() as i32).max(3));
    let (nx, ny, c) = (tile.nx, tile.ny, tile.cell as f32);
    let under = ground.all(&tile);
    let opaque = |c: Tone| {
        let [b, g, r] = bytes(c);
        [b, g, r, 255]
    };
    let mut tones: Vec<Tone> = under.iter().map(|q| q.0).collect();
    for (down, from, to, ink) in &s.rules {
        let (n, zero) = if *down { (nx, tile.x0 - a.x) } else { (ny, tile.y0 - a.y) };
        for i in 0..n {
            let at = zero + i as i32 * tile.cell;
            let much = (at + tile.cell).min(*to) - at.max(*from);
            if much > 0 {
                let much = much as f32 / c;
                let mut on = |p: usize| tones[p] = blend(tones[p], *ink, much);
                if *down {
                    (0..ny).for_each(|j| on(j * nx + i))
                } else {
                    (0..nx).for_each(|q| on(i * nx + q))
                }
            }
        }
    }
    let (glyphs, usual) = letters();
    let (x0, y0, end) = (tile.x0 as f32, tile.y0 as f32, (tile.x0 + nx as i32 * tile.cell) as f32);
    let mut ink: Vec<f32> = vec![];
    for l in &rows {
        let h = l.base - l.x;
        let (u, v) = (h / 5.0 * 0.93, h / 5.0);
        // Only the rows of squares this line reaches.
        let (first, last) = ((((l.x - 2.5 * v - y0) / c).floor().max(0.0) as usize).min(ny), (((l.base + 2.5 * v - y0) / c).ceil().max(0.0) as usize).min(ny));
        if first >= last {
            continue;
        }
        ink.clear();
        ink.resize((last - first) * nx, 0.0);
        let mut put = |ax: f32, ay: f32, bx: f32, by: f32| {
            let to = |v: f32, zero: f32| ((v - zero) / c).floor() as i32;
            for j in to(ay, y0).max(first as i32)..=to(by, y0).min(last as i32 - 1) {
                let oy = by.min(y0 + (j + 1) as f32 * c) - ay.max(y0 + j as f32 * c);
                for i in to(ax, x0).max(0)..=to(bx, x0).min(nx as i32 - 1) {
                    let ox = bx.min(x0 + (i + 1) as f32 * c) - ax.max(x0 + i as f32 * c);
                    if ox > 0.0 && oy > 0.0 {
                        ink[(j as usize - first) * nx + i as usize] += ox * oy / (c * c);
                    }
                }
            }
        };
        write(glyphs, seed, l.key, u, end + h, |g, x| {
            let (long, mid) = (g.wide as f32 * u, x + g.wide as f32 * u / 2.0);
            if x + long <= x0 - h || !l.spans.iter().any(|s| mid > s.0 && mid < s.1) {
                return;
            }
            for (b, bits) in g.rows.iter().enumerate().filter(|r| *r.1 != 0) {
                // What is above the small letters is a little longer than what is below them.
                let tall = if b < 2 { v * 1.25 } else { v };
                let y = l.x + (b as f32 - 2.0) * tall;
                // Neighbours are one piece.
                let mut from = 0;
                while from < g.wide {
                    let to = (from..g.wide).find(|n| bits >> n & 1 == 0).unwrap_or(g.wide);
                    if to > from {
                        put(x + from as f32 * u, y, x + to as f32 * u, y + tall);
                    }
                    from = to + 1;
                }
            }
        });
        let deep = (l.dense / usual).clamp(0.6, 1.6);
        for (n, much) in ink.iter().enumerate().filter(|m| *m.1 > 0.0) {
            let p = first * nx + n;
            if under[p].1 && l.ground.is_none_or(|g| far(g, under[p].0) <= 24.0) {
                tones[p] = blend(tones[p], l.ink, (much * deep).min(1.0));
            }
        }
    }
    tile.bgra = tones.into_iter().map(opaque).collect();
    tile.whole(all);
    Squares { parts, tile }
}
