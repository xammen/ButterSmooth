// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The few seconds of music at the very first opening. All of it is worked out here: a few sines struck softly, a bed of detuned
//! triangles, some air, and a room made of noise. No recording, nothing of anybody else.
//!
//! Its peaks are at a tenth of full scale, and nothing ever gets over a fifth, whatever is laid over whatever.
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const RATE: usize = 48_000;
/// Where its peaks are, and the wall nothing gets over.
pub const PEAK: f32 = 0.1;
pub const WALL: f32 = 0.198;
/// How long it is, in seconds.
pub const LONG: f32 = 9.6;
const ALL: usize = (LONG * RATE as f32) as usize;

/// When, which key (69 is 440 Hz), how strong, and where from: -1 is left.
type Hit = (f32, f32, f32, f32);
/// It lands.
const DROP: f32 = 0.62;
const HITS: [Hit; 14] = [
    // It melts.
    (1.35, 74.0, 0.32, -0.10),
    (1.72, 78.0, 0.28, 0.12),
    (2.12, 81.0, 0.26, -0.15),
    (2.60, 85.0, 0.20, 0.15),
    // The four parts of the bar.
    (PARTS[0], 62.0, 0.62, -0.34),
    (PARTS[1], 66.0, 0.60, -0.12),
    (PARTS[2], 69.0, 0.60, 0.10),
    (PARTS[3], 73.0, 0.58, 0.30),
    // Start, and that is it.
    (START, 50.0, 0.70, 0.0),
    (START, 62.0, 0.50, -0.10),
    (START + 0.02, 69.0, 0.46, 0.10),
    (START + 0.06, 78.0, 0.50, 0.0),
    (6.02, 81.0, 0.20, 0.20),
    (6.34, 85.0, 0.15, -0.20),
];
/// When the parts of the bar are there, and when Start comes: the picture goes by the same times.
pub const PARTS: [f32; 4] = [4.05, 4.32, 4.59, 4.86];
pub const START: f32 = 5.6;
/// When, how long, how strong, and the keys.
const PADS: [(f32, f32, f32, &[f32]); 3] = [(0.95, 3.4, 0.5, &[50.0, 57.0, 62.0, 66.0]), (3.7, 2.4, 0.5, &[43.0, 55.0, 59.0, 66.0]), (5.55, 3.6, 0.62, &[50.0, 57.0, 61.0, 66.0, 69.0])];

fn hz(key: f32) -> f32 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}
/// From one to the other as sounds die away.
fn fall(a: f32, b: f32, t: f32) -> f32 {
    a * (b / a).powf(t.clamp(0.0, 1.0))
}
/// Up to `v` within `up`, and from there down to nothing at `end`.
fn strike(t: f32, v: f32, up: f32, end: f32) -> f32 {
    const NOTHING: f32 = 0.0001;
    if t < up {
        fall(NOTHING, v, t / up)
    } else {
        fall(v, NOTHING, (t - up) / (end - up))
    }
}
/// Noise that is the same every time.
struct Noise(u64);
impl Iterator for Noise {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.0 = self.0 * 16807 % 2_147_483_647;
        Some((self.0 as f64 / 1_073_741_823.5 - 1.0) as f32)
    }
}

/// A filter of the second order (after the well-known formulas of Robert Bristow-Johnson).
#[derive(Default)]
struct Filter {
    c: [f32; 5],
    x: [f32; 2],
    y: [f32; 2],
}
impl Filter {
    fn low(&mut self, f: f32, q: f32) {
        let w = TAU * f / RATE as f32;
        let (s, c) = w.sin_cos();
        let a = s / (2.0 * q);
        let n = 1.0 + a;
        self.c = [(1.0 - c) / 2.0 / n, (1.0 - c) / n, (1.0 - c) / 2.0 / n, -2.0 * c / n, (1.0 - a) / n];
    }
    fn band(&mut self, f: f32, q: f32) {
        let w = TAU * f / RATE as f32;
        let (s, c) = w.sin_cos();
        let a = s / (2.0 * q);
        let n = 1.0 + a;
        self.c = [a / n, 0.0, -a / n, -2.0 * c / n, (1.0 - a) / n];
    }
    fn run(&mut self, x: f32) -> f32 {
        let c = &self.c;
        let y = c[0] * x + c[1] * self.x[0] + c[2] * self.x[1] - c[3] * self.y[0] - c[4] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

type Both = [Vec<f32>; 2];
/// Adds `f(seconds since the beginning of it)` from `at` on, as loud on either side as `pan` says.
fn add(to: &mut Both, at: f32, long: f32, pan: Option<f32>, mut f: impl FnMut(f32) -> f32) {
    // Without a place it is as loud on both sides as it is.
    let (l, r) = pan.map_or((1.0, 1.0), |p| {
        let (r, l) = ((p + 1.0) / 2.0 * FRAC_PI_2).sin_cos();
        (l, r)
    });
    let from = (at * RATE as f32) as usize;
    for i in 0..(long * RATE as f32) as usize {
        let v = f(i as f32 / RATE as f32);
        let Some(a) = to[0].get_mut(from + i) else { return };
        *a += v * l;
        to[1][from + i] += v * r;
    }
}
/// A tone that begins at nothing.
fn tone(f: f32) -> impl FnMut() -> f32 {
    let (mut p, by) = (0.0f32, f / RATE as f32);
    move || {
        let v = (p * TAU).sin();
        p = (p + by).fract();
        v
    }
}

/// All of it, left and right, at `RATE`. It takes a moment, so it belongs on a thread of its own.
pub fn play() -> Both {
    // What goes straight out and into the room, and what only goes out.
    let (mut main, mut air) = ([vec![0.0; ALL], vec![0.0; ALL]], [vec![0.0; ALL], vec![0.0; ALL]]);
    let hiss: Vec<f32> = Noise(77).take(RATE * 4).collect();
    // The block on the taskbar: a low tone that falls, and something dull.
    let (mut p, mut l) = (0.0f32, Filter::default());
    l.low(520.0, 1.122);
    add(&mut main, DROP, 0.6, Some(0.0), |t| {
        p = (p + fall(190.0, 58.0, t / 0.16) / RATE as f32).fract();
        let thud = if t < 0.2 { l.run(hiss[(t * RATE as f32) as usize]) * fall(0.16, 0.0001, t / 0.12) } else { 0.0 };
        (p * TAU).sin() * strike(t, 0.5, 0.012, 0.5) + thud
    });
    // A struck bar: the tone, its octave, a third partial that is gone at once, and the felt of the hammer.
    for (at, key, v, pan) in HITS {
        let (f, ring) = (hz(key), 0.55 + 1.5 * (-(key - 50.0) / 22.0).exp());
        for (k, a, d) in [(1.0, 0.24, ring), (2.003, 0.06, ring * 0.55), (3.98, 0.035, 0.16), (1.004, 0.08, ring * 0.9)] {
            let mut o = tone(f * k);
            add(&mut main, at, d * 2.7, Some(pan), |t| o() * strike(t, a * v, 0.007, d * 2.6));
        }
        let (mut b, from) = (Filter::default(), (at % 2.0 * RATE as f32) as usize);
        b.band(900.0 + f, 0.8);
        add(&mut main, at, 0.05, Some(pan), |t| b.run(hiss[from + (t * RATE as f32) as usize]) * fall(0.045 * v, 0.0001, t / 0.03));
    }
    for (at, long, v, keys) in PADS {
        let mut all: Vec<_> = keys.iter().flat_map(|k| [-6.0, 5.0].map(|by: f32| (hz(k + by / 100.0) / RATE as f32, 0.0f32))).collect();
        let (mut l, mut n) = (Filter::default(), 0);
        let (up, till) = ((long * 0.35f32).min(1.1), long * 0.62);
        add(&mut main, at, long + 1.4, None, |t| {
            if n % 32 == 0 {
                let mid = long * 0.45;
                l.low(if t < mid { 260.0 + 890.0 * t / mid } else { (1150.0 - 850.0 * (t - mid) / (long - mid)).max(300.0) }, 1.035);
            }
            n += 1;
            let mut x = 0.0;
            for (by, p) in &mut all {
                *p = (*p + *by).fract();
                // A triangle that begins at nothing, as the sine does.
                x += 1.0 - 4.0 * ((*p + 0.75).fract() - 0.5).abs();
            }
            l.run(x) * 0.05 * v * (t / up).min(1.0) * if t > till { (-(t - till) / (long * 0.2)).exp() } else { 1.0 }
        });
    }
    // The butter as it runs.
    let (mut b, mut n) = (Filter::default(), 0);
    let (long, v) = (2.6, 0.5);
    add(&mut air, 1.0, long, Some(0.0), |t| {
        if n % 32 == 0 {
            let mid = long * 0.4;
            b.band(if t < mid { 420.0 + 480.0 * t / mid } else { 900.0 - 570.0 * (t - mid) / (long - mid) }, 0.9);
        }
        n += 1;
        let mid = long * 0.35;
        b.run(hiss[n - 1]) * 0.03 * v * if t < mid { t / mid } else { 1.0 - (t - mid) / (long - mid) }
    });
    for (i, (side, air)) in main.iter_mut().zip(air).enumerate() {
        let room = room(i, side);
        for ((x, r), a) in side.iter_mut().zip(room).zip(air) {
            *x = *x * 0.8 + r * 0.34 + a;
        }
    }
    finish(&mut main);
    main
}
/// What the room gives back of it: noise that dies away and loses its brightness.
fn room(side: usize, x: &[f32]) -> Vec<f32> {
    let (long, mut dull) = (RATE * 23 / 10, 0.0);
    let mut walls: Vec<f32> = Noise(9 + side as u64 * 31)
        .take(long)
        .enumerate()
        .map(|(i, n)| {
            let t = i as f32 / RATE as f32;
            dull += (0.5 * (-t * 2.0).exp() + 0.05) * (n * (-t * 2.9).exp() * (t / 0.012).min(1.0) - dull);
            dull
        })
        .collect();
    // As strong as this in all, whatever the noise was like.
    let power = (walls.iter().map(|v| v * v).sum::<f32>() / long as f32).sqrt();
    walls.iter_mut().for_each(|v| *v *= 0.00115 / power);
    folded(x, &walls)
}
/// Every sample of one with every sample of the other, by way of their spectra.
fn folded(a: &[f32], b: &[f32]) -> Vec<f32> {
    let n = (a.len() + b.len()).next_power_of_two();
    // Both are real, so one goes through as the real part and the other as the imaginary one.
    let mut z: Vec<(f32, f32)> = (0..n).map(|i| (a.get(i).copied().unwrap_or(0.0), b.get(i).copied().unwrap_or(0.0))).collect();
    spectrum(&mut z);
    let mut out = vec![(0.0, 0.0); n];
    for (i, o) in out.iter_mut().enumerate() {
        let ((ar, ai), (br, bi)) = (z[i], z[(n - i) % n]);
        // (z(k)² - conj(z(-k))²) / 4i, and turned around, so that the same way through leads back.
        let (r, m) = ((ar * ar - ai * ai) - (br * br - bi * bi), 2.0 * ar * ai + 2.0 * br * bi);
        *o = (m / 4.0, r / 4.0);
    }
    spectrum(&mut out);
    out[..a.len()].iter().map(|v| v.0 / n as f32).collect()
}
fn spectrum(z: &mut [(f32, f32)]) {
    let n = z.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            z.swap(i, j);
        }
    }
    let turn: Vec<(f32, f32)> = (0..n / 2).map(|i| (-(i as f64) * std::f64::consts::TAU / n as f64).sin_cos()).map(|(s, c)| (c as f32, s as f32)).collect();
    let mut half = 1;
    while half < n {
        let step = n / 2 / half;
        for part in z.chunks_exact_mut(half * 2) {
            let (a, b) = part.split_at_mut(half);
            for (i, (a, b)) in a.iter_mut().zip(b).enumerate() {
                let w = turn[i * step];
                let t = (b.0 * w.0 - b.1 * w.1, b.0 * w.1 + b.1 * w.0);
                (*a, *b) = ((a.0 + t.0, a.1 + t.1), (a.0 - t.0, a.1 - t.1));
            }
        }
        half *= 2;
    }
}
/// Comes and goes softly, evens out what is loud and what is quiet, and ends up at the level it is meant to have.
fn finish(x: &mut Both) {
    let mut gain = 1.0f32;
    let (fast, slow) = (1.0 - (-1.0 / (0.004 * RATE as f32)).exp(), 1.0 - (-1.0 / (0.22 * RATE as f32)).exp());
    for i in 0..ALL {
        let t = i as f32 / RATE as f32;
        let k = 0.62 * (t / 0.03).min(1.0) * ((LONG - t) / 0.9).clamp(0.0, 1.0);
        let loud = (x[0][i].abs().max(x[1][i].abs()) * k).max(1e-6);
        // Above this, twice as loud comes out as less than that.
        let want = if loud > 0.2 { (loud / 0.2).powf(-0.45) } else { 1.0 };
        gain += (want - gain) * if want < gain { fast } else { slow };
        x.iter_mut().for_each(|s| s[i] *= k * gain);
    }
    let peak = x.iter().flatten().fold(0.0f32, |a, v| a.max(v.abs()));
    x.iter_mut().flatten().for_each(|v| *v = wall(*v * PEAK / peak));
}
/// The last thing before the loudspeaker.
pub fn wall(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-WALL, WALL)
    } else {
        0.0
    }
}
/// How loud it still is `t` of the way through being cut short.
pub fn fading(t: f32) -> f32 {
    0.5 + 0.5 * (t.clamp(0.0, 1.0) * PI).cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn power(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }
    #[test]
    fn quiet_even_and_over_in_time() {
        let x = play();
        assert_eq!((x[0].len(), x[1].len()), (ALL, ALL));
        let peak = x.iter().flatten().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!((peak - PEAK).abs() < 0.001, "{peak}");
        let (l, r) = (power(&x[0]), power(&x[1]));
        assert!((20.0 * (l / r).log10()).abs() < 0.5, "it leans to one side: {l} {r}");
        // Nothing jumps at the beginning or at the end, and it stays around the middle.
        for s in &x {
            assert!(s[0].abs() < 1e-4 && s[ALL - 1].abs() < 1e-4);
            assert!((s.iter().sum::<f32>() / ALL as f32).abs() < 1e-4);
        }
        // The same every time.
        assert!(play() == x);
    }
    /// It is heard when it is seen: something begins at each of the times the picture goes by.
    #[test]
    fn in_step_with_the_picture() {
        let x = play();
        let rise = |t: f32| {
            let at = (t * RATE as f32) as usize;
            let n = RATE / 40;
            power(&x[0][at + n / 4..at + n + n / 4]) / power(&x[0][at - n..at])
        };
        for t in [DROP, PARTS[0], PARTS[1], PARTS[2], PARTS[3], START] {
            assert!(rise(t) > 1.15, "nothing begins at {t}: {}", rise(t));
        }
    }
    #[test]
    fn nothing_gets_over_the_wall() {
        for v in [0.3, -7.0, f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            assert!(wall(v).abs() <= WALL && WALL < 0.2);
        }
        assert!(fading(0.0) == 1.0 && fading(1.0) < 1e-6 && fading(9.0) < 1e-6);
    }
    #[test]
    fn folding_is_what_it_says() {
        let (a, b) = ([1.0, 2.0, 0.0, -1.0, 0.5], [0.5, 0.0, 0.25]);
        let plain: Vec<f32> = (0..a.len()).map(|i| (0..=i).filter_map(|j| Some(a[i - j] * b.get(j)?)).sum()).collect();
        for (x, y) in folded(&a, &b).iter().zip(plain) {
            assert!((x - y).abs() < 1e-5, "{x} {y}");
        }
    }
    /// `SMOOTH_SCORE=file.wav`: to listen to, and to measure.
    #[test]
    #[ignore = "writes a file"]
    fn to_a_file() {
        let Some(to) = std::env::var_os("SMOOTH_SCORE") else { return };
        let since = std::time::Instant::now();
        let x = play();
        println!("{:?}", since.elapsed());
        let mut f = b"RIFF".to_vec();
        let n = (ALL * 4) as u32;
        f.extend((36 + n).to_le_bytes());
        f.extend(b"WAVEfmt ");
        f.extend(16u32.to_le_bytes());
        f.extend([1, 0, 2, 0]);
        f.extend((RATE as u32).to_le_bytes());
        f.extend((RATE as u32 * 4).to_le_bytes());
        f.extend([4, 0, 16, 0]);
        f.extend(b"data");
        f.extend(n.to_le_bytes());
        for i in 0..ALL {
            x.iter().for_each(|s| f.extend(((s[i] * 32767.0).round() as i16).to_le_bytes()));
        }
        std::fs::write(to, f).unwrap();
    }
}
