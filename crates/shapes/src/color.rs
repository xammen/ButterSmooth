//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

/// The colour of the program itself.
pub const BUTTER: Color = rgb(0xffd97a);

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// How different two colours look, light and hue together (OKLab): 0 the same, 1 black and white. Below 0.1 a shape in one of them gets
    /// lost on the other.
    pub fn apart(self, o: Color) -> f32 {
        let of = |c: Color| {
            let [r, g, b] = [c.r, c.g, c.b].map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            let l = (0.41222147 * r + 0.53633254 * g + 0.05144599 * b).cbrt();
            let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
            let s = (0.08830246 * r + 0.28171884 * g + 0.6299787 * b).cbrt();
            [0.21045426 * l + 0.7936178 * m - 0.00407205 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.02590404 * l + 0.78277177 * m - 0.80867577 * s]
        };
        let (a, b) = (of(self), of(o));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..16 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

/// Same hue, but darker or lighter until it stands out from `ground` by `least`.
pub fn against(c: Color, ground: Color, least: f32) -> Color {
    let to = if ground.luminance() > 0.35 { Color::BLACK } else { Color::WHITE };
    let mut out = c;
    for _ in 0..16 {
        if out.contrast(ground) >= least {
            break;
        }
        out = out.mix(to, 0.08);
    }
    out
}

/// The accent for light surfaces, where words are written in it and white words stand on it. Mixed with black a yellow
/// turns to olive, so it goes down as ochre does: darker, a little redder, and as strong as before.
fn dark_enough(c: Color) -> Color {
    sober(c, Color::WHITE, 4.5)
}
/// The same for another light ground.
pub fn sober(mut c: Color, ground: Color, least: f32) -> Color {
    let (h, s, mut l) = c.hsl();
    let yellow = (36.0..70.0).contains(&h) && s > 0.4;
    while c.contrast(ground) < if yellow { least + 0.8 } else { least } && c.luminance() > 0.0005 {
        c = if yellow {
            l -= 0.01;
            Color::from_hsl(h - 4.0, s.min(0.92), l)
        } else {
            c.mix(Color::BLACK, 0.06)
        };
    }
    c
}

/// Which of black and white can be read on `c`.
pub fn ink_on(c: Color) -> Color {
    if c.contrast(rgb(0x101014)) >= c.contrast(Color::WHITE) {
        rgb(0x101014)
    } else {
        Color::WHITE
    }
}
/// The corners of something of this size in panels that are `bend` rounder than usual. What has a gap to the edge of
/// its panel still has it all around, for both radii get the same more. A capsule stays one, and what is hardly round
/// (covers, thin lines) stays as it is.
pub fn bent(radius: f32, bend: f32, w: f32, h: f32) -> f32 {
    const LEAST: f32 = 4.0;
    if bend == 0.0 || radius <= LEAST || radius * 2.0 >= w.min(h) - 0.02 {
        return radius;
    }
    // Something small does not turn into a disc because the panel around it is rounder.
    let most = (w.min(h) * 0.4).max(radius);
    (radius + bend).clamp(LEAST, most)
}

/// Behind clear glass may be a white window or a black one. This is a curve for every channel of it, `low + reach × v ^ bend`: what is far
/// from the colour of the words stays as it is, what is near to it comes only so near.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Veil {
    pub reach: f32,
    pub bend: f32,
    pub low: f32,
}
impl Veil {
    /// Everything as it is.
    pub const NONE: Veil = Veil { reach: 1.0, bend: 1.0, low: 0.0 };
    /// Behind dark glass nothing is brighter than `reach`, behind light glass nothing darker than what that leaves of white. The middle gives way less
    /// than the end, or a clear pane would only be a dim one.
    pub fn new(dark: bool, reach: f32) -> Veil {
        let bend = 0.45 + 0.55 * reach;
        if dark {
            Veil { reach, bend, low: 0.0 }
        } else {
            Veil { reach, bend: 1.0 / bend, low: 1.0 - reach }
        }
    }
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
    pub fn at(&self, v: f32) -> f32 {
        (self.low + self.reach * v.clamp(0.0, 1.0).powf(self.bend)).clamp(0.0, 1.0)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// What becomes of what shines through the glass, so that words on it can be read.
    pub veil: Veil,
    pub text: Color,
    /// A sign on something in the colour of the words, like the button that plays.
    pub on_text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// The button that goes on, and the words on it. On light glass butter may be as bright as it is there, because
    /// the words say what it is; a switch has only its colour for that, and takes the dark accent.
    pub primary: Color,
    pub on_primary: Color,
    /// What is chosen, and what is on: the day of today, a switch, a shelf. In many themes it is the accent.
    pub chosen: Color,
    pub on_chosen: Color,
    /// How much there is of something: volume, brightness, how busy a part is. And the sign that lies on it.
    pub level: Color,
    pub on_level: Color,
    /// The ground of a large tile that is on, and its words.
    pub lit: Color,
    pub on_lit: Color,
    /// The disc under the sign of such a tile.
    pub badge: Color,
    pub on_badge: Color,
    /// How much rounder panels are than usual, in units of the interface. What lies in them follows, see `bent`.
    pub bend: f32,
    /// How dark the shadow is, 1 at most.
    pub shade: f32,
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    /// Less important words on a large tile that is on.
    pub fn quiet_on_lit(&self) -> Color {
        if self.lit.a < 1.0 {
            self.dim
        } else {
            self.on_lit.alpha(0.76)
        }
    }
    /// What stands out on a card, such as a day that was picked. On a light card nothing lighter would be seen.
    pub fn picked(&self) -> Color {
        if self.dark {
            self.raised
        } else {
            self.track
        }
    }
    /// The colours that tell things of one kind apart, such as the calendars. The first is the accent, and the others lie as far
    /// from it and from each other as hues can, all of them as strong as each other.
    pub fn tag(&self, n: u8) -> Color {
        const TURNS: [f32; 5] = [180.0, 300.0, 120.0, 240.0, 60.0];
        let Some(turn) = (n as usize).checked_sub(1).and_then(|n| TURNS.get(n)) else { return self.accent };
        let h = self.accent.hsl().0 + turn;
        if self.dark {
            readable(Color::from_hsl(h, 0.72, 0.68))
        } else {
            against(Color::from_hsl(h, 0.62, 0.44), Color::WHITE, 4.0)
        }
    }
    pub fn new(dark: bool, accent: Color, strength: f32) -> Self {
        let (h, _, _) = accent.hsl();
        let strength = strength.clamp(0.3, 0.95);
        let on_accent = ink_on(accent);
        if dark {
            // Butter lies on a warm black. Any other accent colours the glass itself, as before.
            let warm = accent == BUTTER;
            let base = if warm { rgb(0x151310) } else { Color::from_hsl(h, 0.16, 0.075) };
            let deep = if warm { rgb(0x100e0b) } else { Color::from_hsl(h, 0.20, 0.055) };
            Self {
                dark,
                veil: Veil::NONE,
                text: if warm { rgb(0xf7f2e6) } else { rgb(0xf6f6f8) },
                on_text: rgb(0x111114),
                dim: Color::WHITE.alpha(0.66),
                faint: Color::WHITE.alpha(0.42),
                card: Color::WHITE.alpha(0.065),
                track: Color::WHITE.alpha(0.12),
                well: Color::WHITE.alpha(0.065),
                raised: Color::WHITE.alpha(0.17),
                glow: Color::WHITE.alpha(0.065),
                line: Color::WHITE.alpha(0.09),
                accent,
                on_accent,
                primary: accent,
                on_primary: on_accent,
                chosen: accent,
                on_chosen: on_accent,
                level: accent,
                on_level: on_accent,
                lit: accent.alpha(0.24),
                on_lit: if warm { rgb(0xf7f2e6) } else { rgb(0xf6f6f8) },
                badge: accent,
                on_badge: on_accent,
                bend: 0.0,
                shade: 1.0,
                tint: (base.alpha(strength), deep.alpha((strength + 0.08).min(0.97))),
                solid: if warm { rgb(0x1a1713) } else { Color::from_hsl(h, 0.10, 0.09) },
                rim: Color::WHITE.alpha(0.16),
                good: rgb(0x4ade80),
                // Orange, far enough from butter and from the red after it.
                warn: rgb(0xff8f3d),
                bad: rgb(0xf87171),
            }
        } else {
            // White glass needs more body than black, or a dark wallpaper makes it look dirty.
            let strength = 1.0 - (1.0 - strength) * 0.62;
            let warm = accent == BUTTER;
            let (base, low) = if warm { (rgb(0xfffdf8), rgb(0xf4f0e6)) } else { (Color::from_hsl(h, 0.30, 0.97), Color::from_hsl(h, 0.30, 0.97).mix(Color::from_hsl(h, 0.35, 0.9), 0.6)) };
            let accent = dark_enough(accent);
            Self {
                dark,
                veil: Veil::NONE,
                text: if warm { rgb(0x1b1815) } else { rgb(0x16161a) },
                on_text: Color::WHITE,
                dim: Color::BLACK.alpha(0.62),
                faint: Color::BLACK.alpha(0.44),
                card: Color::WHITE.alpha(0.46),
                track: Color::BLACK.alpha(0.08),
                well: Color::BLACK.alpha(0.055),
                raised: Color::WHITE.alpha(0.88),
                glow: Color::BLACK.alpha(0.045),
                line: Color::BLACK.alpha(0.08),
                accent,
                on_accent: Color::WHITE,
                primary: if warm { rgb(0xfbcf63) } else { accent },
                on_primary: if warm { rgb(0x1b1815) } else { Color::WHITE },
                chosen: accent,
                on_chosen: Color::WHITE,
                level: accent,
                on_level: Color::WHITE,
                lit: accent.alpha(0.24),
                on_lit: if warm { rgb(0x1b1815) } else { rgb(0x16161a) },
                badge: accent,
                on_badge: Color::WHITE,
                bend: 0.0,
                shade: 0.55,
                tint: (base.alpha(strength), low.alpha((strength + 0.06).min(0.97))),
                solid: if warm { rgb(0xf6f3ec) } else { Color::from_hsl(h, 0.16, 0.95) },
                rim: Color::WHITE.alpha(0.7),
                good: rgb(0x16a34a),
                warn: rgb(0xc2410c),
                bad: rgb(0xdc2626),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_line_in_the_colour_of_a_cover_can_always_be_seen() {
        for ground in [0x131318, 0xf0f2f4] {
            for c in [0x000000, 0xffffff, 0x7f7f7f, 0x101060, 0xffff20, 0xcf9a55] {
                assert!(against(rgb(c), rgb(ground), 3.0).contrast(rgb(ground)) >= 3.0, "{c:06x} on {ground:06x}");
            }
        }
        assert_eq!(against(rgb(0xffff20), rgb(0x131318), 3.0), rgb(0xffff20), "what is clear stays as it is");
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert!(readable(Color::BLACK).contrast(rgb(0x131318)) >= 5.0);
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                assert!(p.text.contrast(p.solid) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
    #[test]
    fn corners_bend_together_and_capsules_stay_capsules() {
        assert_eq!(bent(14.0, 0.0, 100.0, 60.0), 14.0);
        assert_eq!((bent(32.0, -6.0, 400.0, 300.0), bent(14.0, -6.0, 100.0, 60.0)), (26.0, 8.0), "the gap between the two is what it was");
        assert_eq!((bent(12.0, -6.0, 42.0, 24.0), bent(4.0, 4.0, 40.0, 40.0), bent(9.0, -8.0, 90.0, 30.0)), (12.0, 4.0, 4.0));
        assert_eq!((bent(5.0, 4.0, 16.0, 16.0), bent(14.0, 4.0, 180.0, 60.0)), (6.4, 18.0), "a box to tick stays one");
    }
    #[test]
    fn butter_reads_on_every_surface() {
        for dark in [true, false] {
            let p = Palette::new(dark, BUTTER, 0.62);
            // On the glass at its thinnest there may be anything behind, so the opaque grounds are what counts.
            for ground in [p.solid, p.tint.0.alpha(1.0), p.tint.1.alpha(1.0)] {
                assert!(p.text.contrast(ground) > 12.0, "words, dark {dark}");
                assert!(p.accent.contrast(ground) >= 4.5, "accent, dark {dark}: {}", p.accent.contrast(ground));
                assert!(p.warn.contrast(ground) >= 4.5 && p.bad.contrast(ground) >= 4.0, "warnings, dark {dark}: {} {}", p.warn.contrast(ground), p.bad.contrast(ground));
                let dim = Color { a: 1.0, ..ground.mix(p.dim.alpha(1.0), p.dim.a) };
                assert!(dim.contrast(ground) >= 4.5, "quiet words, dark {dark}: {}", dim.contrast(ground));
            }
            assert!(p.on_accent.contrast(p.accent) >= 4.5 && p.on_primary.contrast(p.primary) >= 7.0);
            let (r, g, b) = (p.solid.r, p.solid.g, p.solid.b);
            assert!(r >= g && g > b, "warm, dark {dark}");
        }
        assert_eq!(Palette::new(true, BUTTER, 0.62).accent, BUTTER);
    }
    #[test]
    fn a_warning_is_never_mistaken_for_butter() {
        for dark in [true, false] {
            let p = Palette::new(dark, BUTTER, 0.62);
            let hue = |c: Color| c.hsl().0;
            assert!((hue(p.accent) - hue(p.warn)).abs() >= 15.0, "dark {dark}: {} {}", hue(p.accent), hue(p.warn));
            assert!((hue(p.warn) - hue(p.bad)).abs() >= 15.0, "dark {dark}: {} {}", hue(p.warn), hue(p.bad));
        }
    }
}
