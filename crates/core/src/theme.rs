// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The themes: each a set of colours for dark and one for light, and what goes with it.
//!
//! One of them is not written down here: butter, the look the program has always had, still comes from `Palette::new`.
use crate::color::{against, ink_on, rgb, sober, Color, Palette, Veil, BUTTER};
use crate::config::{self, Controls, Glass, Look, Player, Start, Wear};

/// A ground and what is read on it.
#[derive(Clone, Copy, Debug)]
pub enum Fill {
    /// In the accent, whichever it is.
    Accent,
    /// The accent laid thinly over the panel, and the usual words.
    Veil(f32),
    Own(Color, Color),
}

/// All colours of a theme on one side, dark or light.
#[derive(Clone, Copy, Debug)]
pub struct Coat {
    /// Of panels, top and bottom.
    pub ground: (Color, Color),
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    /// These lie over the ground and let it through, so they fit solid panels as well as glass.
    pub card: Color,
    pub track: Color,
    pub well: Color,
    pub raised: Color,
    pub glow: Color,
    pub line: Color,
    pub rim: Color,
    pub accent: Color,
    pub primary: Fill,
    pub chosen: Fill,
    pub level: Fill,
    pub lit: Fill,
    pub badge: Fill,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub shade: f32,
}

#[derive(Debug)]
pub struct Theme {
    pub id: &'static str,
    /// In English, for `tr`.
    pub name: &'static str,
    /// The side it is made for, or both.
    pub side: config::Theme,
    pub glass: Glass,
    pub tint: f32,
    /// The layout of the control centre that goes with it.
    pub controls: Controls,
    /// The Start and the face of the player that go with it.
    pub start: Start,
    pub player: Player,
    /// How much rounder panels are than usual.
    pub bend: f32,
    /// Ground and accent take their hue from the wallpaper.
    pub echo: bool,
    /// Dark and light. None: butter.
    pub coats: Option<(Coat, Coat)>,
}

const W: Color = Color::WHITE;
const K: Color = Color::BLACK;

/// What the dark ones have in common.
const NIGHT: Coat = Coat {
    ground: (rgb(0x0b0b0c), rgb(0x0b0b0c)),
    text: rgb(0xf5f5f7),
    dim: W.alpha(0.62),
    faint: W.alpha(0.42),
    card: W.alpha(0.07),
    track: W.alpha(0.115),
    well: W.alpha(0.06),
    raised: W.alpha(0.18),
    glow: W.alpha(0.055),
    line: W.alpha(0.07),
    rim: W.alpha(0.06),
    accent: rgb(0x4cb4f0),
    primary: Fill::Accent,
    chosen: Fill::Accent,
    level: Fill::Accent,
    lit: Fill::Veil(0.24),
    badge: Fill::Accent,
    good: rgb(0x30d158),
    warn: rgb(0xff9f0a),
    bad: rgb(0xff6058),
    shade: 1.0,
};
/// And the light ones.
const DAY: Coat = Coat {
    ground: (rgb(0xf2f2f4), rgb(0xededf0)),
    text: rgb(0x1c1c1e),
    dim: K.alpha(0.64),
    faint: K.alpha(0.46),
    card: W.alpha(0.78),
    track: K.alpha(0.08),
    well: K.alpha(0.055),
    raised: W.alpha(0.95),
    glow: K.alpha(0.045),
    line: K.alpha(0.075),
    rim: W.alpha(0.6),
    accent: rgb(0x0a66b8),
    primary: Fill::Accent,
    chosen: Fill::Accent,
    level: Fill::Accent,
    lit: Fill::Veil(0.18),
    badge: Fill::Accent,
    good: rgb(0x127538),
    warn: rgb(0xa84b00),
    bad: rgb(0xc4262e),
    shade: 0.55,
};
const fn both(c: Color, ink: Color) -> Fill {
    Fill::Own(c, ink)
}
const SNOW: Color = rgb(0xf5f5f7);
const COAL: Color = rgb(0x1c1c1e);
/// Under a sign on a tile that is itself in a full colour.
const SHADOWED: Fill = Fill::Own(K.alpha(0.12), rgb(0x101014));

pub static ALL: &[Theme] = &[
    Theme {
        id: config::BUTTER,
        name: "Butter",
        side: config::Theme::Auto,
        glass: Glass::Live,
        tint: 0.62,
        controls: Controls::Tiles,
        start: Start::Plain,
        player: Player::Plain,
        bend: 0.0,
        echo: false,
        coats: None,
    },
    // Nearly black and without a colour, except for the few things that are active.
    Theme {
        id: "graphite",
        name: "Graphite",
        side: config::Theme::Dark,
        glass: Glass::Solid,
        tint: 0.9,
        controls: Controls::Gauges,
        start: Start::Band,
        player: Player::Cover,
        bend: 0.0,
        echo: false,
        coats: Some((
            Coat { primary: both(SNOW, COAL), chosen: both(SNOW, COAL), level: both(SNOW, COAL), lit: Fill::Own(W.alpha(0.12), SNOW), ..NIGHT },
            Coat { primary: both(COAL, W), chosen: both(COAL, W), level: both(COAL, W), lit: Fill::Own(W.alpha(0.95), COAL), ..DAY },
        )),
    },
    // For screens on which black is off: no colour at all, thin lines instead of grounds.
    Theme {
        id: "onyx",
        name: "Onyx",
        side: config::Theme::Dark,
        glass: Glass::Solid,
        tint: 0.95,
        controls: Controls::Ruler,
        start: Start::Band,
        player: Player::Wave,
        bend: -4.0,
        echo: false,
        coats: Some((
            Coat {
                ground: (K, K),
                text: W,
                dim: W.alpha(0.66),
                card: W.alpha(0.055),
                track: W.alpha(0.13),
                well: W.alpha(0.05),
                raised: W.alpha(0.2),
                line: W.alpha(0.14),
                rim: W.alpha(0.17),
                accent: W,
                lit: Fill::Own(W.alpha(0.16), W),
                badge: both(W, K),
                ..NIGHT
            },
            Coat { ground: (W, W), text: K, card: K.alpha(0.04), line: K.alpha(0.13), rim: K.alpha(0.16), accent: K, lit: Fill::Own(K.alpha(0.12), K), badge: both(K, W), ..DAY },
        )),
    },
    // One loud colour in large pieces, everything else out of its way.
    Theme {
        id: "lime",
        name: "Lime",
        side: config::Theme::Dark,
        glass: Glass::Solid,
        tint: 0.9,
        controls: Controls::Meters,
        start: Start::Band,
        player: Player::Colour,
        bend: 0.0,
        echo: false,
        coats: Some((
            Coat { ground: (rgb(0x0a0b08), rgb(0x0a0b08)), text: rgb(0xf6f8ef), accent: rgb(0xc6f135), lit: Fill::Accent, badge: SHADOWED, good: rgb(0x34d8a0), ..NIGHT },
            Coat {
                ground: (rgb(0xf3f5ea), rgb(0xecefdf)),
                text: rgb(0x191c10),
                accent: rgb(0x4d6b00),
                primary: both(rgb(0xc6f135), rgb(0x191c10)),
                chosen: both(rgb(0x23280f), rgb(0xd3f75a)),
                level: both(rgb(0x23280f), rgb(0xd3f75a)),
                lit: both(rgb(0xcdf348), rgb(0x191c10)),
                badge: both(rgb(0x23280f), rgb(0xd3f75a)),
                good: rgb(0x0b7a55),
                ..DAY
            },
        )),
    },
    // Soft: violet down to the shadows, and rounder.
    Theme {
        id: "iris",
        name: "Iris",
        side: config::Theme::Dark,
        glass: Glass::Live,
        tint: 0.86,
        controls: Controls::Gauges,
        start: Start::Band,
        player: Player::Cover,
        bend: 4.0,
        echo: false,
        coats: Some((
            Coat {
                ground: (rgb(0x15111f), rgb(0x0e0b16)),
                text: rgb(0xf4f1fb),
                dim: rgb(0xe3dcfa).alpha(0.66),
                faint: rgb(0xe3dcfa).alpha(0.45),
                card: rgb(0xc9bdff).alpha(0.08),
                track: rgb(0xc9bdff).alpha(0.14),
                well: rgb(0xc9bdff).alpha(0.07),
                raised: rgb(0xc9bdff).alpha(0.22),
                glow: rgb(0xc9bdff).alpha(0.06),
                line: rgb(0xc9bdff).alpha(0.09),
                rim: rgb(0xc9bdff).alpha(0.14),
                accent: rgb(0xa78bfa),
                lit: both(rgb(0x5b46b8), W),
                badge: Fill::Own(W.alpha(0.2), W),
                bad: rgb(0xff6b7d),
                ..NIGHT
            },
            Coat { ground: (rgb(0xf6f3fd), rgb(0xece6fa)), text: rgb(0x1d1730), accent: rgb(0x6545d0), lit: both(rgb(0x6545d0), W), badge: Fill::Own(W.alpha(0.2), W), ..DAY },
        )),
    },
    // The end of a fire: brown black, peach and cream.
    Theme {
        id: "ember",
        name: "Ember",
        side: config::Theme::Dark,
        glass: Glass::Solid,
        tint: 0.88,
        controls: Controls::Big,
        start: Start::Band,
        player: Player::Colour,
        bend: 0.0,
        echo: false,
        coats: Some((
            Coat {
                ground: (rgb(0x1a110c), rgb(0x130c08)),
                text: rgb(0xfbf0e8),
                dim: rgb(0xffe6d6).alpha(0.66),
                faint: rgb(0xffe6d6).alpha(0.45),
                card: rgb(0xffcdb0).alpha(0.075),
                track: rgb(0xffcdb0).alpha(0.13),
                well: rgb(0xffcdb0).alpha(0.06),
                raised: rgb(0xffcdb0).alpha(0.2),
                glow: rgb(0xffcdb0).alpha(0.055),
                line: rgb(0xffcdb0).alpha(0.085),
                rim: rgb(0xffcdb0).alpha(0.09),
                accent: rgb(0xff9d6c),
                chosen: both(rgb(0xfde8d8), rgb(0x2a170d)),
                lit: Fill::Accent,
                badge: SHADOWED,
                good: rgb(0x8fd16a),
                warn: rgb(0xffd23f),
                bad: rgb(0xff5d6c),
                ..NIGHT
            },
            Coat {
                ground: (rgb(0xfdf3ec), rgb(0xf8e8dc)),
                text: rgb(0x2a170d),
                accent: rgb(0xb0461a),
                primary: both(rgb(0xffa679), rgb(0x2a170d)),
                chosen: both(rgb(0x3a2113), rgb(0xffe3d1)),
                lit: both(rgb(0xffa679), rgb(0x2a170d)),
                badge: both(rgb(0x3a2113), rgb(0xffe3d1)),
                warn: rgb(0x7f5a00),
                bad: rgb(0xbb1f3a),
                ..DAY
            },
        )),
    },
    // Ink on a sheet: warm and light, hardly round, nothing that shines.
    Theme {
        id: "paper",
        name: "Paper",
        side: config::Theme::Light,
        glass: Glass::Solid,
        tint: 0.95,
        controls: Controls::Ruler,
        start: Start::Band,
        player: Player::Wave,
        bend: -8.0,
        echo: false,
        coats: Some((
            Coat {
                ground: (rgb(0x1e1c18), rgb(0x1e1c18)),
                text: rgb(0xefe8d9),
                dim: rgb(0xefe8d9).alpha(0.68),
                faint: rgb(0xefe8d9).alpha(0.46),
                card: rgb(0xefe8d9).alpha(0.055),
                track: rgb(0xefe8d9).alpha(0.12),
                line: rgb(0xefe8d9).alpha(0.12),
                rim: rgb(0xefe8d9).alpha(0.08),
                accent: rgb(0x9db8f5),
                chosen: both(rgb(0xefe8d9), rgb(0x1e1c18)),
                level: both(rgb(0xefe8d9), rgb(0x1e1c18)),
                primary: both(rgb(0xefe8d9), rgb(0x1e1c18)),
                lit: Fill::Own(rgb(0xefe8d9).alpha(0.13), rgb(0xefe8d9)),
                ..NIGHT
            },
            Coat {
                ground: (rgb(0xf4efe4), rgb(0xf4efe4)),
                text: rgb(0x211e1a),
                dim: rgb(0x211e1a).alpha(0.72),
                faint: rgb(0x211e1a).alpha(0.54),
                card: rgb(0xfffdf7).alpha(0.75),
                track: rgb(0x3a2f1c).alpha(0.1),
                well: rgb(0x3a2f1c).alpha(0.07),
                raised: rgb(0xfffdf7),
                line: rgb(0x3a2f1c).alpha(0.14),
                rim: rgb(0x3a2f1c).alpha(0.14),
                accent: rgb(0x2b4fae),
                primary: both(rgb(0x211e1a), rgb(0xf7f2e8)),
                chosen: both(rgb(0x211e1a), rgb(0xf7f2e8)),
                level: both(rgb(0x211e1a), rgb(0xf7f2e8)),
                lit: Fill::Own(rgb(0x3a2f1c).alpha(0.13), rgb(0x211e1a)),
                shade: 0.4,
                ..DAY
            },
        )),
    },
    // As much glass as can still be read through.
    Theme {
        id: "frost",
        name: "Frost",
        side: config::Theme::Auto,
        glass: Glass::Live,
        tint: 0.42,
        controls: Controls::Tiles,
        start: Start::Band,
        player: Player::Cover,
        bend: 2.0,
        echo: false,
        coats: Some((
            Coat {
                ground: (rgb(0x141b22), rgb(0x0d1319)),
                text: rgb(0xf1f7fb),
                dim: rgb(0xe6f2fb).alpha(0.72),
                faint: rgb(0xe6f2fb).alpha(0.5),
                card: W.alpha(0.1),
                track: W.alpha(0.17),
                well: W.alpha(0.09),
                raised: W.alpha(0.26),
                glow: W.alpha(0.08),
                line: W.alpha(0.12),
                rim: W.alpha(0.3),
                accent: rgb(0x9adcf5),
                chosen: both(rgb(0xf1f7fb), rgb(0x14212b)),
                level: both(rgb(0xf1f7fb), rgb(0x14212b)),
                lit: both(rgb(0xe4f2fa), rgb(0x14212b)),
                badge: both(rgb(0x14212b), rgb(0xe4f2fa)),
                ..NIGHT
            },
            Coat {
                ground: (rgb(0xf3f8fb), rgb(0xe4eef4)),
                text: rgb(0x14212b),
                card: W.alpha(0.55),
                rim: W.alpha(0.85),
                accent: rgb(0x0b6186),
                chosen: both(rgb(0x1c3a4c), rgb(0xeaf6fd)),
                level: both(rgb(0x1c3a4c), rgb(0xeaf6fd)),
                lit: both(rgb(0x1c3a4c), rgb(0xeaf6fd)),
                badge: Fill::Own(W.alpha(0.18), rgb(0xeaf6fd)),
                ..DAY
            },
        )),
    },
    // What hangs behind it, as a colour. The hues here only say how strong they are.
    Theme {
        id: "echo",
        name: "Echo",
        side: config::Theme::Auto,
        glass: Glass::Wallpaper,
        tint: 0.72,
        controls: Controls::Meters,
        start: Start::Band,
        player: Player::Cover,
        bend: 0.0,
        echo: true,
        coats: Some((
            Coat { ground: (rgb(0x151b26), rgb(0x0e131c)), card: W.alpha(0.08), track: W.alpha(0.13), rim: W.alpha(0.13), accent: rgb(0x8fb4f5), lit: Fill::Veil(0.3), ..NIGHT },
            Coat { ground: (rgb(0xe9f0fb), rgb(0xdbe6f8)), card: W.alpha(0.6), accent: rgb(0x2458ad), lit: Fill::Veil(0.24), ..DAY },
        )),
    },
];

/// The theme of this name; butter for one that is not known.
pub fn find(id: &str) -> &'static Theme {
    ALL.iter().find(|t| t.id == id).unwrap_or(&ALL[0])
}

impl Theme {
    /// What it brings with it when it is chosen.
    pub fn wear(&self) -> Wear {
        let accent = if self.coats.is_none() { config::BUTTER } else { config::THEME };
        Wear { theme: self.side, glass: self.glass, tint: self.tint, bar_clear: false, accent: accent.into(), controls: self.controls, start: self.start, player: self.player }
    }
    /// Its colours on one side. `wall`: the accent of the wallpaper. `other`: one that was chosen in place of its own.
    pub fn palette(&self, dark: bool, wall: Color, other: Option<Color>, strength: f32) -> Palette {
        let Some((night, day)) = &self.coats else { return Palette::new(dark, other.unwrap_or(BUTTER), strength) };
        let mut c = if dark { *night } else { *day };
        if self.echo {
            let (hue, full, _) = wall.hsl();
            let like = |c: Color| {
                let (_, s, l) = c.hsl();
                let mut out = Color::from_hsl(hue, s * (full / 0.5).min(1.0), l);
                // Yellow is far brighter than the blue these were chosen in.
                while dark && out.luminance() > c.luminance() * 1.05 {
                    out = out.mix(K, 0.03);
                }
                out
            };
            c.ground = (like(c.ground.0), like(c.ground.1));
            c.accent = like(c.accent);
        }
        let ground = if dark { c.ground.0 } else { c.ground.1 };
        let card = over(c.card, ground);
        let worst = if (card.luminance() > ground.luminance()) == dark { card } else { ground };
        let readable = |a: Color| if dark { against(a, worst, 4.5) } else { sober(a, worst, 4.5) };
        // Hues differ in how bright they are, so the ones of the wallpaper are checked like those chosen by hand.
        let accent = match other {
            Some(o) => readable(o),
            None if self.echo => readable(c.accent),
            None => c.accent,
        };
        let fill = |f: Fill| match f {
            Fill::Accent => (accent, ink_on(accent)),
            Fill::Veil(a) => (accent.alpha(a), c.text),
            Fill::Own(g, ink) => (g, ink),
        };
        let strength = strength.clamp(0.3, 0.95);
        // White glass needs more body than black, see `Palette::new`.
        let body = if dark { strength } else { 1.0 - (1.0 - strength) * 0.62 };
        let ((primary, on_primary), (chosen, on_chosen), (level, on_level)) = (fill(c.primary), fill(c.chosen), fill(c.level));
        let ((lit, on_lit), (badge, on_badge)) = (fill(c.lit), fill(c.badge));
        Palette {
            dark,
            veil: Veil::NONE,
            text: c.text,
            on_text: ink_on(c.text),
            dim: c.dim,
            faint: c.faint,
            card: c.card,
            track: c.track,
            well: c.well,
            raised: c.raised,
            glow: c.glow,
            line: c.line,
            accent,
            on_accent: ink_on(accent),
            primary,
            on_primary,
            chosen,
            on_chosen,
            level,
            on_level,
            lit,
            on_lit,
            badge,
            on_badge,
            bend: self.bend,
            shade: c.shade,
            tint: (c.ground.0.alpha(body), c.ground.1.alpha((body + 0.06).min(0.97))),
            solid: c.ground.0,
            rim: c.rim,
            good: c.good,
            warn: c.warn,
            bad: c.bad,
        }
    }
}

/// The palette for these settings. `wall` and `windows`: the accents found there.
pub fn palette(look: &Look, dark: bool, wall: Color, windows: Option<Color>) -> Palette {
    let theme = find(&look.scheme);
    let other = match look.accent.as_str() {
        config::THEME => None,
        config::BUTTER => Some(BUTTER),
        config::WINDOWS => Some(windows.unwrap_or(wall)),
        c => Some(Color::parse(c).unwrap_or(wall)),
    };
    let mut p = theme.palette(dark, wall, other, look.tint);
    p.veil = veil(&p);
    if look.shadow == config::Shadow::None && !dark {
        // A white rim on a white window is no edge at all, and nothing else says any more where the glass ends.
        p.rim = K.alpha(0.13);
    }
    p
}
/// Whether everything on glass of these colours can be read over `behind`: as well as in butter as it comes, over a white window.
fn reads(p: &Palette, behind: Color) -> bool {
    [p.tint.0, p.tint.1].into_iter().all(|t| {
        let ground = over(t, behind);
        let on = |c: Color, g: Color, least: f32| over(c, g).contrast(g) >= least;
        let card = over(p.card, ground);
        on(p.text, ground, 4.5) && on(p.dim, ground, 3.0) && on(p.accent, ground, 2.4) && on(p.text, card, 4.0) && on(p.dim, card, 2.8)
    })
}
/// How much of what is behind the glass has to give way. Nothing at all if the glass is dense enough by itself.
fn veil(p: &Palette) -> Veil {
    // The end that is nearest to the words.
    let end = |reach: f32| if p.dark { reach } else { 1.0 - reach };
    let fine = |reach: f32| reads(p, K.mix(W, end(reach)));
    if fine(1.0) {
        return Veil::NONE;
    }
    let (mut a, mut b) = (0.0, 1.0);
    for _ in 0..12 {
        let m = (a + b) / 2.0;
        *(if fine(m) { &mut a } else { &mut b }) = m;
    }
    Veil::new(p.dark, a)
}
/// Whether these settings are dark, where `windows` says what Windows is.
pub fn dark(look: &Look, windows: bool) -> bool {
    match look.theme {
        config::Theme::Dark => true,
        config::Theme::Light => false,
        config::Theme::Auto => windows,
    }
}

/// What is seen where `c` lies on `ground`.
pub fn over(c: Color, ground: Color) -> Color {
    ground.mix(c.alpha(1.0), c.a).alpha(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEA: Color = rgb(0x5b8def);

    fn walls() -> impl Iterator<Item = Color> {
        (0..360).step_by(30).map(|h| crate::color::vivid(Color::from_hsl(h as f32, 0.8, 0.5))).chain([rgb(0x9a9a9e), BUTTER])
    }
    fn hue_apart(a: Color, b: Color) -> f32 {
        let d = (a.hsl().0 - b.hsl().0).abs();
        d.min(360.0 - d)
    }
    fn check(p: &Palette, what: &str) {
        let mut wrong = vec![];
        let mut least = |name: &str, c: Color, ground: Color, k: f32| {
            let seen = over(c, ground).contrast(ground);
            if seen < k {
                wrong.push(format!("{name} {seen:.2} < {k}"));
            }
        };
        for (at, ground) in [("ground", p.solid), ("low", p.tint.1.alpha(1.0)), ("card", over(p.card, p.solid)), ("card low", over(p.card, p.tint.1.alpha(1.0)))] {
            least(&format!("text on {at}"), p.text, ground, 10.0);
            least(&format!("dim on {at}"), p.dim, ground, 4.5);
            least(&format!("faint on {at}"), p.faint, ground, 2.8);
            least(&format!("accent on {at}"), p.accent, ground, 4.2);
            least(&format!("level on {at}"), p.level, ground, 3.0);
            least(&format!("chosen on {at}"), p.chosen, ground, 3.0);
            for (n, c) in [("good", p.good), ("warn", p.warn), ("bad", p.bad)] {
                least(&format!("{n} on {at}"), c, ground, 4.2);
            }
            let lit = over(p.lit, ground);
            least(&format!("ink on lit on {at}"), p.on_lit, lit, 4.5);
            least(&format!("quiet on lit on {at}"), p.quiet_on_lit(), lit, 3.9);
            least(&format!("sign on badge on {at}"), p.on_badge, over(p.badge, lit), 4.0);
        }
        least("ink on accent", p.on_accent, p.accent, 4.5);
        least("ink on primary", p.on_primary, p.primary, 4.5);
        least("ink on chosen", p.on_chosen, p.chosen, 4.5);
        least("ink on level", p.on_level, p.level, 4.5);
        assert!(wrong.is_empty(), "{what}: {wrong:#?}");
    }

    #[test]
    fn every_theme_can_be_read() {
        for t in ALL.iter().filter(|t| t.coats.is_some()) {
            for dark in [true, false] {
                let walls: Vec<_> = if t.echo { walls().collect() } else { vec![SEA] };
                for wall in walls {
                    check(&t.palette(dark, wall, None, t.tint), &format!("{} dark {dark} wall {}", t.id, wall.hex()));
                }
            }
        }
    }
    /// What the compositor makes of it on the way to the glass: the curve, and then more colour than there is.
    fn shines(p: &Palette, c: Color) -> Color {
        let v = [c.r, c.g, c.b].map(|v| p.veil.at(v));
        let grey = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
        let k = if p.dark { 1.55 } else { 1.35 };
        let [r, g, b] = v.map(|v| (grey + (v - grey) * k).clamp(0.0, 1.0));
        Color { r, g, b, a: 1.0 }
    }
    #[test]
    fn clear_glass_can_be_read_over_anything() {
        const STEPS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
        let all: Vec<Color> = STEPS.iter().flat_map(|r| STEPS.iter().flat_map(move |g| STEPS.iter().map(move |b| Color { r: *r, g: *g, b: *b, a: 1.0 }))).collect();
        for (t, dark, tint) in ALL.iter().flat_map(|t| [true, false].into_iter().flat_map(move |d| (0..=13).map(move |i| (t, d, 0.3 + 0.05 * i as f32)))) {
            for accent in [config::THEME, config::BUTTER, "#2060ff", "#a0203c", "#1f7a4a"] {
                let look = Look { scheme: t.id.into(), tint, accent: accent.into(), ..Look::default() };
                let p = palette(&look, dark, SEA, None);
                for behind in all.iter().map(|c| shines(&p, *c)) {
                    for ground in [over(p.tint.0, behind), over(p.tint.1, behind)] {
                        let card = over(p.card, ground);
                        let seen = |c: Color, g: Color| over(c, g).contrast(g);
                        let (a, b, c, d) = (seen(p.text, ground), seen(p.dim, ground), seen(p.text, card), seen(p.dim, card));
                        assert!(a >= 4.3 && b >= 2.9 && c >= 3.8 && d >= 2.7, "{} dark {dark} {tint:.2} {accent} over {}: {a:.2} {b:.2} {c:.2} {d:.2}", t.id, behind.hex());
                    }
                }
            }
        }
    }
    #[test]
    fn as_they_come_nearly_all_need_no_help() {
        let helped = |dark: bool| -> Vec<&str> {
            let worn = |t: &Theme| palette(&Look { scheme: t.id.into(), tint: t.tint, accent: t.wear().accent, ..Look::default() }, dark, SEA, None);
            ALL.iter().filter(|t| !worn(t).veil.is_none()).map(|t| t.id).collect()
        };
        assert_eq!((helped(true), helped(false)), (vec!["frost"], vec![]));
    }
    /// The slider goes one way: the clearer the glass, the more of a usual wallpaper is seen.
    #[test]
    fn clearer_is_clearer() {
        for (t, dark) in ALL.iter().flat_map(|t| [(t, true), (t, false)]) {
            let through = |tint: f32| {
                let p = palette(&Look { scheme: t.id.into(), tint, accent: t.wear().accent, ..Look::default() }, dark, SEA, None);
                let at = |v: f32| over(p.tint.0, K.mix(W, p.veil.at(v))).luminance().sqrt();
                (at(if dark { 0.35 } else { 0.65 }) - at(if dark { 0.05 } else { 0.95 })).abs()
            };
            let all: Vec<f32> = (0..=13).map(|i| through(0.95 - 0.05 * i as f32)).collect();
            assert!(all.windows(2).all(|w| w[1] >= w[0] - 0.002) && all[13] > all[7] * 1.1, "{} dark {dark}: {all:.3?}", t.id);
        }
    }
    #[test]
    fn what_a_colour_tells_apart_can_be_seen() {
        for t in ALL.iter().filter(|t| t.coats.is_some()) {
            for (dark, a) in [true, false].into_iter().flat_map(|d| walls().map(Some).chain([None]).map(move |w| (d, w))) {
                let p = t.palette(dark, SEA, a, t.tint);
                for (n, ground) in (0..6).flat_map(|n| [p.solid, over(p.card, p.solid)].map(|g| (n, g))) {
                    assert!(p.tag(n).contrast(ground) >= 3.0, "{} dark {dark} {n}: {}", t.id, p.tag(n).contrast(ground));
                }
            }
        }
    }
    #[test]
    fn and_with_any_accent_on_top() {
        for t in ALL.iter().filter(|t| t.coats.is_some()) {
            for (dark, a) in [true, false].into_iter().flat_map(|d| walls().map(move |w| (d, w))) {
                let p = t.palette(dark, SEA, Some(a), t.tint);
                for ground in [p.solid, over(p.card, p.solid)] {
                    assert!(p.accent.contrast(ground) >= 4.2, "{} dark {dark} {}: {}", t.id, a.hex(), p.accent.contrast(ground));
                }
                assert!(p.on_accent.contrast(p.accent) >= 4.5);
            }
        }
    }
    #[test]
    fn a_warning_is_not_mistaken_for_the_accent() {
        for t in ALL.iter().filter(|t| t.coats.is_some() && !t.echo) {
            for dark in [true, false] {
                let p = t.palette(dark, SEA, None, t.tint);
                assert!(hue_apart(p.warn, p.bad) >= 15.0, "{} dark {dark}: {}", t.id, hue_apart(p.warn, p.bad));
                for (n, c) in [("good", p.good), ("warn", p.warn), ("bad", p.bad)] {
                    assert!(p.accent.hsl().1 < 0.15 || hue_apart(c, p.accent) >= 15.0, "{} dark {dark} {n}: {}", t.id, hue_apart(c, p.accent));
                }
            }
        }
    }
    #[test]
    fn butter_is_what_it_always_was() {
        for (dark, a) in [true, false].into_iter().flat_map(|d| walls().map(move |w| (d, w))) {
            for tint in [0.3, 0.62, 0.95] {
                // How much shines through very clear glass is another matter.
                let bare = |l: &Look, dark, wall, windows| Palette { veil: Veil::NONE, ..palette(l, dark, wall, windows) };
                let look = |accent: &str| Look { tint, accent: accent.into(), ..Look::default() };
                assert_eq!(bare(&look("butter"), dark, a, Some(SEA)), Palette::new(dark, BUTTER, tint));
                assert_eq!(bare(&look("wallpaper"), dark, a, Some(SEA)), Palette::new(dark, a, tint));
                assert_eq!(bare(&look("windows"), dark, a, Some(SEA)), Palette::new(dark, SEA, tint));
                assert_eq!(bare(&look("windows"), dark, a, None), Palette::new(dark, a, tint));
                assert_eq!(bare(&look(&a.hex()), dark, SEA, None), Palette::new(dark, Color::parse(&a.hex()).unwrap(), tint));
            }
        }
        assert_eq!(find("nothing").id, config::BUTTER);
    }
    /// No theme is another one with a different accent.
    #[test]
    fn each_has_a_character_of_its_own() {
        for (i, a) in ALL.iter().enumerate() {
            for b in &ALL[i + 1..] {
                assert!(a.id != b.id && a.name != b.name);
                let seen = |t: &Theme| {
                    let p = t.palette(t.side != config::Theme::Light, SEA, None, t.tint);
                    (p.solid.hex(), p.card.hex(), p.lit.hex(), t.bend as i32, t.glass as u8)
                };
                let (x, y) = (seen(a), seen(b));
                let differs = [x.0 != y.0, x.1 != y.1, x.2 != y.2, x.3 != y.3, x.4 != y.4].iter().filter(|d| **d).count();
                assert!(differs >= 2, "{} and {}: {x:?} {y:?}", a.id, b.id);
            }
        }
    }
}
