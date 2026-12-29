// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Les trois rouleaux: hours, minutes and seconds on three drums that turn on by one number at a time. What has just been and
//! what comes next can be seen above and below, further around the drum.
use super::{heading, Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How far one number is from the next around the drum, in degrees, and how many of them are seen on each side.
const APART: f32 = 31.0;
const BESIDE: i32 = 2;
/// How long a drum takes to turn on, in seconds.
const TURN: f32 = 0.6;
const EDGE: f32 = 14.0;
const BETWEEN: f32 = 6.0;
const TOP: f32 = 42.0;
const ROUND: f32 = 18.0;
const WEIGHT: u16 = 600;

/// The drums spin into the time, the seconds the longest way.
pub fn behind(_: &Says, _: Moment) -> [f32; 3] {
    [13.0, 9.0 * 60.0, 5.0 * 3600.0]
}

struct Drums {
    at: [Rect; 3],
    /// How large its radius is, and the numbers on it.
    radius: f32,
    size: f32,
}
fn drums(p: impl Fn(&str, f32) -> f32, all: Rect) -> Drums {
    let a = rect(all.x + EDGE, all.y + TOP, all.w - EDGE * 2.0, all.h - TOP - EDGE);
    let at: [Rect; 3] = a.columns(3, BETWEEN).try_into().unwrap_or_default();
    let wide = at[0].w - 14.0;
    // As large as two digits fit on it, and as three of them fit above each other.
    let size = (100.0 * wide / p("00", 100.0)).min(a.h * 0.38);
    Drums { at, radius: a.h * 0.53, size }
}
/// A drum lies in shade above and below, and the light falls on what is in front.
fn body(p: &Painter, r: Rect, l: &Look, round: f32) {
    let lit = |a: f32| l.c.text.alpha(a);
    p.fill_gradient(r, round, &[(0.0, lit(0.0)), (0.2, lit(0.022)), (0.5, lit(0.075)), (0.8, lit(0.022)), (1.0, lit(0.0))], false);
}
/// Two lines a breath apart from the number that counts.
fn window(p: &Painter, r: Rect, size: f32, l: &Look) {
    for y in [r.cy() - size * 0.52, r.cy() + size * 0.52] {
        let q = rect(r.x + 12.0, y.round(), r.w - 24.0, 1.0);
        let c = l.c.text;
        p.fill_gradient(q, 0.0, &[(0.0, c.alpha(0.0)), (0.5, c.alpha(0.14)), (1.0, c.alpha(0.0))], true);
    }
}
/// How bright a number is so far from the front.
fn light(d: f32) -> f32 {
    let d = d.abs();
    (1.0 - 0.72 * d.min(1.0)) * ((BESIDE as f32 + 0.45 - d) / 1.1).clamp(0.0, 1.0)
}
fn number(n: i32, col: usize, h24: bool) -> String {
    match col {
        0 if !h24 => ((n + 11).rem_euclid(12) + 1).to_string(),
        _ => format!("{n:02}"),
    }
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let [s, m, h] = t.rounds();
    if l.small {
        // Three drums, and only what is in front on them.
        for (i, (r, n)) in all.columns(3, 2.0).into_iter().zip([h / 3600.0, m / 60.0, s]).enumerate() {
            p.fill_gradient(r, 4.0, &[(0.0, l.c.text.alpha(0.0)), (0.5, l.c.text.alpha(0.24)), (1.0, l.c.text.alpha(0.0))], false);
            let color = if i == 2 { l.hand } else { l.c.text };
            p.text(&format!("{:02}", n as i32), r.inset(-20.0, 0.0), TextStyle { size: r.w * 0.8, weight: WEIGHT, align: Align::Center, color, wrap: false });
        }
        return;
    }
    heading(p, all, l);
    let d = drums(|s, size| p.measure(s, size, WEIGHT), all);
    for (i, (r, (n, round))) in d.at.iter().zip([(h / 3600.0, 24), (m / 60.0, 60), (s, 60)]).enumerate() {
        body(p, *r, l, ROUND);
        window(p, *r, d.size, l);
        p.clip(*r);
        let color = if i == 2 { l.hand } else { l.c.text };
        for off in -BESIDE..=BESIDE {
            let (sin, cos) = (off as f32 * APART).to_radians().sin_cos();
            // In a picture they are smaller where on the drum they lean away.
            let size = d.size * (0.35 + 0.65 * cos);
            let q = rect(r.x - 20.0, r.cy() + sin * d.radius - size, r.w + 40.0, size * 2.0);
            let text = number((n as i32 + off).rem_euclid(round), i, l.h24);
            p.text(&text, q, TextStyle { size, weight: WEIGHT, align: Align::Center, color: color.alpha(color.a * light(off as f32)), wrap: false });
        }
        p.unclip();
    }
}

/// So many numbers side by side on their picture.
const ROW: i32 = 10;
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let shared = kit.cx.gfx.shared.clone();
    let d = drums(|s, size| shared.measure(s, size, WEIGHT, None).0, all);
    kit.layer(all, |p| {
        heading(p, all, l);
        for r in d.at {
            body(p, r, l, ROUND);
            window(p, r, d.size, l);
        }
    })?;
    let c = kit.c().clone();
    let (w, h) = ((d.at[0].w * k).round(), (d.size * 1.12 * k).round());
    // From the number before to the one that is there now, quickly and then ever slower.
    let turn = |since: &str| format!("(1 - Pow(1 - Clamp({since} / {TURN} + [still], 0, 1), 4))");
    let places = [(format!("([H] - 1 + {} + [ho] / 3600)", turn("[m]")), 24), (format!("([M] - 1 + {} + [mo] / 60)", turn("[s]")), 60), (format!("([S] - 1 + {} + [so])", turn("([s] - [S])")), 60)];
    for (i, (r, (pos, round))) in d.at.into_iter().zip(places).enumerate() {
        let color: Color = if i == 2 { l.hand } else { l.c.text };
        let rows = round / ROW + (round % ROW > 0) as i32;
        // The minutes and the hours could share theirs, but hours up to twelve have another one.
        let sheet = kit.sheet(w * ROW as f32 / k, h * rows as f32 / k, |p| {
            for n in 0..round {
                let q = rect((n % ROW) as f32 * w / k, (n / ROW) as f32 * h / k, w / k, h / k);
                p.text_lit(&number(n, i, l.h24), q.inset(-4.0, -d.size * 0.2), TextStyle { size: d.size, weight: WEIGHT, align: Align::Center, color, wrap: false }, color.mix(l.c.solid, 0.14));
            }
        })?;
        let drum = c.CreateContainerVisual()?;
        let (x, y) = ((r.x * k).round(), (r.y * k).round());
        drum.SetSize(Vector2 { X: (r.w * k).round(), Y: (r.h * k).round() })?;
        drum.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        drum.SetClip(&c.CreateInsetClip()?)?;
        let middle = ((r.h * k).round() / 2.0).round();
        for off in -BESIDE..=BESIDE {
            let face = c.CreateSurfaceBrushWithSurface(&sheet)?;
            face.SetStretch(CompositionStretch::None)?;
            face.SetHorizontalAlignmentRatio(0.0)?;
            face.SetVerticalAlignmentRatio(0.0)?;
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
            v.SetBrush(&face)?;
            // Which number it shows, and how far that is from the front, in numbers.
            let n = format!("Mod(Round({pos}) + {}, {round})", off + round);
            let far = format!("(Round({pos}) + {off} - {pos})");
            kit.follow(&face, h!("Offset"), &format!("Vector2(-Mod({n}, {ROW}) * {w}, -Floor({n} / {ROW} + 0.001) * {h})"))?;
            let angle = format!("(ToRadians({APART}) * {far})");
            kit.follow(&v, h!("Offset"), &format!("Vector3(0, {} + Sin({angle}) * {}, 0)", middle - (h / 2.0).round(), d.radius * k))?;
            // Lying on the drum it is lower the further round it is, and a little narrower as it is further away.
            kit.follow(&v, h!("Scale"), &format!("Vector3(0.7 + 0.3 * Cos({angle}), Cos({angle}), 1)"))?;
            let light = format!("(1 - 0.72 * Min(Abs({far}), 1)) * Clamp(({BESIDE}.45 - Abs({far})) / 1.1, 0, 1)");
            kit.follow(&v, h!("Opacity"), &light)?;
            drum.Children()?.InsertAtTop(&v)?;
        }
        kit.show(&drum)?;
    }
    Ok(())
}
