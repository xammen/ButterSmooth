// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Words next to a picture nobody has chosen for them: the wallpaper over Start, and the cover of a song. How much of it
//! may show, and in which colours the words stand on it, is worked out here, so that they can always be read.
use crate::color::{ink_on, Color};
use crate::theme::over;

/// The least contrast of what is read first, and of what stands beside it.
pub const READ: f32 = 7.0;
pub const BESIDE: f32 = 4.5;
/// The parts of a picture that are looked at one by one: a letter is seen against what is around it, not against one pixel.
const ACROSS: usize = 40;

/// The parts of a picture that decide what can be read on it: the darkest and the lightest, as they are and as they are
/// mixed. Those are not always the same ones: a mixture is made of the numbers of a colour, and not of its light.
pub type Ends = [Color; 4];
fn extremes(parts: impl Iterator<Item = Color>) -> Option<Ends> {
    let mut ends: Option<[(f32, Color); 4]> = None;
    for c in parts {
        let (light, mixed) = (c.luminance(), 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b);
        let e = ends.get_or_insert([(light, c), (light, c), (mixed, c), (mixed, c)]);
        for (i, v) in [light, light, mixed, mixed].into_iter().enumerate() {
            if if i % 2 == 0 { v < e[i].0 } else { v > e[i].0 } {
                e[i] = (v, c);
            }
        }
    }
    ends.map(|e| e.map(|x| x.1))
}
/// What the parts between those are allowed to cost: colours of one light still mix a little differently.
const SPARE: f32 = 0.3;
/// Those of a picture in BGRA, or nothing if it is all one colour.
pub fn ends(bgra: &[u8], w: usize, h: usize) -> Option<Ends> {
    let side = (w / ACROSS).max(1);
    let part = |x: usize, y: usize| {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for row in y..(y + side).min(h) {
            for p in bgra[(row * w + x) * 4..(row * w + (x + side).min(w)) * 4].as_chunks::<4>().0 {
                (0..3).for_each(|i| sum[i] += p[i] as u32);
                n += 1;
            }
        }
        let c = sum.map(|s| s as f32 / n as f32 / 255.0);
        Color { r: c[2], g: c[1], b: c[0], a: 1.0 }
    };
    extremes((0..h).step_by(side).flat_map(|y| (0..w).step_by(side).map(move |x| (x, y))).map(|(x, y)| part(x, y))).filter(|e| e[1].luminance() - e[0].luminance() > 0.004)
}

/// How much of a picture with these parts may show through on `ground`, `most` at most, if words in these colours lie on it.
pub fn share(parts: &[Color], ground: Color, words: &[(Color, f32)], most: f32) -> f32 {
    let mut a = most;
    let reads = |a: f32| {
        parts.iter().all(|e| {
            let seen = ground.alpha(1.0).mix(*e, a);
            words.iter().all(|(c, least)| over(*c, seen).contrast(seen) >= *least + SPARE)
        })
    };
    while a > 0.0 && !reads(a) {
        a -= 0.02;
    }
    a.max(0.0)
}

/// A page in the colour of a cover, and what stands on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub ground: Color,
    pub ink: Color,
    /// The artist, the times and the signs that are off.
    pub quiet: Color,
    /// The part of the timeline that is still to come.
    pub track: Color,
}
/// `c`: the colour of the cover. It gives way until the words can be read, and keeps its hue.
pub fn sheet(c: Color) -> Sheet {
    let ink = ink_on(c);
    let away = if ink.luminance() > 0.5 { Color::BLACK } else { Color::WHITE };
    let mut ground = c.alpha(1.0);
    while ink.contrast(ground) < READ {
        ground = ground.mix(away, 0.04);
    }
    let mut t = 0.5;
    while ink.mix(ground, t).contrast(ground) < BESIDE + 0.1 {
        t -= 0.02;
    }
    Sheet { ground, ink, quiet: ink.mix(ground, t), track: ink.alpha(0.2) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{rgb, vivid};
    use crate::theme;

    fn colours() -> impl Iterator<Item = Color> {
        let all = (0..360).step_by(10).flat_map(|h| [(0.95, 0.5), (0.6, 0.3), (0.5, 0.75)].map(|(s, l)| Color::from_hsl(h as f32, s, l)));
        all.chain([rgb(0), rgb(0xffffff), rgb(0x808080), rgb(0xffff00), rgb(0x0000ff)])
    }
    #[test]
    fn words_can_be_read_in_the_colour_of_any_cover() {
        for c in colours().flat_map(|c| [c, vivid(c)]) {
            let s = sheet(c);
            assert!(s.ink.contrast(s.ground) >= READ, "{}: {}", c.hex(), s.ink.contrast(s.ground));
            assert!(s.quiet.contrast(s.ground) >= BESIDE, "{}: {}", c.hex(), s.quiet.contrast(s.ground));
            assert!(s.ink != s.quiet);
        }
        // It is still the colour of the cover.
        for h in (0..360).step_by(15) {
            let c = vivid(Color::from_hsl(h as f32, 0.8, 0.5));
            let (was, now) = (c.hsl(), sheet(c).ground.hsl());
            let apart = (was.0 - now.0).abs();
            assert!(apart.min(360.0 - apart) < 12.0 && now.1 > 0.3, "{h}: {was:?} {now:?}");
        }
    }
    #[test]
    fn and_on_any_wallpaper_in_every_theme() {
        // Pictures of seven colours, each time others.
        let walls: Vec<Color> = colours().collect();
        let pictures: Vec<Vec<Color>> = (0..400).map(|n| (0..7).map(|k| walls[(n * 31 + k * (n % 17 + 5)) % walls.len()]).collect()).collect();
        for t in theme::ALL {
            for dark in [true, false] {
                let p = t.palette(dark, rgb(0x5b8def), None, t.tint);
                for picture in &pictures {
                    let much = share(&extremes(picture.iter().copied()).unwrap(), p.solid, &[(p.text, READ), (p.dim, BESIDE)], 0.9);
                    for c in picture {
                        let seen = p.solid.mix(*c, much);
                        let k = over(p.dim, seen).contrast(seen);
                        assert!(k >= BESIDE - 0.1 || much == 0.0, "{} dark {dark}: {} {k}", t.id, c.hex());
                    }
                }
            }
        }
        // A dark picture on a dark theme shows nearly all it has.
        let p = theme::find("graphite").palette(true, rgb(0x5b8def), None, 0.9);
        assert!(share(&[rgb(0x05060a), rgb(0x20242c)], p.solid, &[(p.text, READ)], 0.9) > 0.8);
    }
    #[test]
    fn a_plain_ground_is_no_picture() {
        assert_eq!(ends(&[30, 20, 10, 255].repeat(80 * 20), 80, 20), None);
        let mut half = [0, 0, 0, 255].repeat(80 * 10);
        half.extend([255, 255, 255, 255].repeat(80 * 10));
        let [a, b, ..] = ends(&half, 80, 20).unwrap();
        assert_eq!((a.hex().as_str(), b.hex().as_str()), ("#000000", "#ffffff"));
    }
}
