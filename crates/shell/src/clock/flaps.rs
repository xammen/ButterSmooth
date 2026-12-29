// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Les volets: a board as in an old station. Every number is a card in two halves. The upper one of what was falls over, dark as
//! it turns away, and the lower one of what is now lands on the other side, once with a small bounce.
use super::{heading, Kit, Look, Says};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Matrix4x4, Vector2, Vector3};

/// How long a flap takes from one side to the other, in seconds, and which part of that it falls until it stands on its edge.
const TURN: f32 = 0.6;
const FALLS: f32 = 0.32;
/// How far it springs back from the stop, first and then once more, in degrees.
const BOUNCE: [f32; 2] = [9.0, 2.0];
/// How far whoever looks at it is away.
const EYE: f32 = 620.0;
const EDGE: f32 = 23.0;
const BETWEEN: f32 = 17.0;
const TOP: f32 = 54.0;
/// The name under a card.
const NAME: f32 = 42.0;
const ROUND: f32 = 14.0;
/// The slot a card lies in is so much larger.
const SLOT: f32 = 5.0;
const WEIGHT: u16 = 650;

/// The flaps run to the time, the seconds the longest way.
pub fn behind(_: &Says, _: Moment) -> [f32; 3] {
    [12.0, 9.0 * 60.0, 6.0 * 3600.0]
}

fn cards(all: Rect) -> [Rect; 3] {
    let a = rect(all.x + EDGE, all.y + TOP, all.w - EDGE * 2.0, all.h - TOP - NAME);
    a.columns(3, BETWEEN).try_into().unwrap_or_default()
}
/// As large as two digits fit on a card.
fn fits(measure: impl Fn(&str, f32) -> f32, r: Rect) -> f32 {
    ((r.w - 12.0) * 100.0 / measure("00", 100.0)).min(r.h * 0.62)
}
fn halves(r: Rect, gap: f32) -> [Rect; 2] {
    let h = (r.h - gap) / 2.0;
    [rect(r.x, r.y, r.w, h), rect(r.x, r.bottom() - h, r.w, h)]
}
/// Steel, in every theme.
fn steel(light: f32) -> Color {
    Color::BLACK.mix(Color::WHITE, light)
}
/// What the cards are made of. The light comes from above, so the upper half shines and the lower one is in the shade of it.
fn body(p: &mut Painter, r: Rect, l: &Look, round: f32, gap: f32) {
    let of = |a: f32| l.c.solid.mix(l.c.text, a);
    let stops = if l.c.dark {
        [(0.0, of(0.175)), (0.35, of(0.12)), (0.5, of(0.09)), (0.501, of(0.065)), (0.8, of(0.1)), (1.0, of(0.125))]
    } else {
        [(0.0, of(0.0)), (0.35, of(0.025)), (0.5, of(0.06)), (0.501, of(0.09)), (0.8, of(0.05)), (1.0, of(0.03))]
    };
    for (i, h) in halves(r, gap).into_iter().enumerate() {
        p.clip(h);
        p.fill_gradient(r, round, &stops, false);
        for n in 0..(r.w / 3.0) as i32 {
            p.fill(rect(r.x + n as f32 * 3.0, h.y, 1.0, h.h), 0.0, l.c.text.alpha(0.02));
        }
        // Where the light catches an edge.
        let shine = if l.c.dark { [0.17, 0.08][i] } else { [0.9, 0.5][i] };
        p.fill_gradient(
            rect(r.x + round * 0.7, h.y, r.w - round * 1.4, 1.0),
            0.0,
            &[(0.0, Color::WHITE.alpha(0.0)), (0.2, Color::WHITE.alpha(shine)), (0.8, Color::WHITE.alpha(shine)), (1.0, Color::WHITE.alpha(0.0))],
            true,
        );
        p.fill(rect(r.x, h.bottom() - 1.0, r.w, 1.0), 0.0, Color::BLACK.alpha([0.4, 0.0][i]));
        p.unclip();
    }
}
/// The slot, and the edges of the cards that wait under the one on top.
fn slot(p: &Painter, r: Rect, l: &Look) {
    let (dark, s) = (l.c.dark, r.inset(-SLOT, -SLOT));
    let hole = if dark { l.c.solid.mix(Color::BLACK, 0.6) } else { l.c.solid.mix(l.c.text, 0.13) };
    p.fill(s.offset(0.0, 1.0), ROUND + SLOT, Color::WHITE.alpha(if dark { 0.07 } else { 0.7 }));
    p.fill(s, ROUND + SLOT, hole);
    p.fill_gradient(rect(s.x, s.y, s.w, 26.0), ROUND + SLOT, &[(0.0, Color::BLACK.alpha(if dark { 0.35 } else { 0.1 })), (1.0, Color::BLACK.alpha(0.0))], false);
    for (down, a) in [(3.6, 0.045), (1.8, 0.075)] {
        let a = if dark { a } else { 0.14 - a };
        p.fill(rect(r.x + down * 1.4, r.y + r.h * 0.5, r.w - down * 2.8, r.h * 0.5 + down), ROUND, l.c.solid.mix(l.c.text, a));
    }
}
/// What the flaps hang on.
fn pins(p: &Painter, r: Rect) {
    for x in [r.x - 3.5, r.right() - 3.5] {
        let q = rect(x, r.cy() - 10.0, 7.0, 20.0);
        p.fill(q.inset(-1.0, -1.0), 3.5, Color::BLACK.alpha(0.85));
        p.fill_gradient(q, 2.5, &[(0.0, steel(0.04)), (0.3, steel(0.47)), (0.44, steel(0.73)), (0.62, steel(0.3)), (1.0, steel(0.05))], false);
    }
}
fn number(n: i32, h24: bool) -> String {
    if h24 {
        format!("{n:02}")
    } else {
        ((n + 11).rem_euclid(12) + 1).to_string()
    }
}
fn names(p: &Painter, r: [Rect; 3], l: &Look) {
    for (r, s) in r.into_iter().zip([tr("hours"), tr("minutes"), tr("seconds")]) {
        let q = rect(r.x - 10.0, r.bottom() + SLOT + 6.0, r.w + 20.0, 20.0);
        p.text(s, q, TextStyle { size: 12.5, weight: 500, align: Align::Center, color: l.c.dim, wrap: false });
    }
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    if l.small {
        // Two of them, and what is on them.
        let digits = [t.hour(l.h24), t.rounds()[1] as u32 / 60];
        for (r, n) in all.center(all.w, all.h.min(all.w * 0.72)).columns(2, 2.0).into_iter().zip(digits) {
            for (h, light) in halves(r, 1.0).into_iter().zip([0.2, 0.12]) {
                p.clip(h);
                p.fill(r, 4.0, l.c.text.alpha(light));
                p.unclip();
            }
            p.text(&format!("{n:02}"), r.inset(-20.0, 0.0), TextStyle { size: r.w * 0.78, weight: WEIGHT, align: Align::Center, color: l.c.text, wrap: false });
        }
        return;
    }
    let r = cards(all);
    heading(p, all, l);
    names(p, r, l);
    let size = fits(|s, size| p.measure(s, size, WEIGHT), r[0]);
    let gap = 2.0;
    for (r, (n, h24)) in r.into_iter().zip([(t.hour(true) as i32, l.h24), (t.rounds()[1] as i32 / 60, true), (t.second() as i32, true)]) {
        slot(p, r, l);
        body(p, r, l, ROUND, gap);
        for h in halves(r, gap) {
            p.clip(h);
            p.text_lit(&number(n, h24), r.inset(-20.0, 0.0), TextStyle { size, weight: WEIGHT, align: Align::Center, color: l.c.text, wrap: false }, l.c.text.mix(l.c.solid, 0.07));
            p.unclip();
        }
        pins(p, r);
    }
}

/// So many numbers side by side on their picture.
const ROW: i32 = 10;
/// The pictures all halves are made of, in pixels.
struct Make {
    c: Compositor,
    /// The card, and under it the same in black and in white.
    body: CompositionDrawingSurface,
    /// A card, half of it, and how high a number is.
    w: f32,
    h: f32,
    half: f32,
    digits: f32,
}
/// A half of a card with what lies on it.
struct Half {
    v: ContainerVisual,
    digits: CompositionSurfaceBrush,
}
impl Make {
    fn brush(&self, s: &CompositionDrawingSurface) -> Result<CompositionSurfaceBrush> {
        let b = self.c.CreateSurfaceBrushWithSurface(s)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        Ok(b)
    }
    /// The card itself is 0, its shape in black 1, in white 2.
    fn sheet(&self, which: i32, low: bool) -> Result<SpriteVisual> {
        let (v, b) = (self.c.CreateSpriteVisual()?, self.brush(&self.body)?);
        v.SetSize(Vector2 { X: self.w, Y: self.half })?;
        b.SetOffset(Vector2 { X: 0.0, Y: -(which as f32 * self.h + if low { self.h - self.half } else { 0.0 }) })?;
        v.SetBrush(&b)?;
        Ok(v)
    }
    fn half(&self, numbers: &CompositionDrawingSurface, low: bool) -> Result<Half> {
        let v = self.c.CreateContainerVisual()?;
        v.SetSize(Vector2 { X: self.w, Y: self.half })?;
        v.SetOffset(Vector3 { X: 0.0, Y: if low { self.h - self.half } else { 0.0 }, Z: 0.0 })?;
        // It turns around the middle of the card.
        v.SetCenterPoint(Vector3 { X: self.w / 2.0, Y: if low { self.half - self.h / 2.0 } else { self.h / 2.0 }, Z: 0.0 })?;
        v.SetRotationAxis(Vector3 { X: 1.0, Y: 0.0, Z: 0.0 })?;
        let (d, digits) = (self.c.CreateSpriteVisual()?, self.brush(numbers)?);
        let seen = (self.digits - (self.h - 2.0 * self.half)) / 2.0;
        d.SetSize(Vector2 { X: self.w, Y: seen })?;
        d.SetOffset(Vector3 { X: 0.0, Y: if low { 0.0 } else { self.half - seen }, Z: 0.0 })?;
        d.SetBrush(&digits)?;
        v.Children()?.InsertAtTop(&self.sheet(0, low)?)?;
        v.Children()?.InsertAtTop(&d)?;
        Ok(Half { v, digits })
    }
}
pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let r = cards(all);
    let shared = kit.cx.gfx.shared.clone();
    let size = fits(|s, size| shared.measure(s, size, WEIGHT, None).0, r[0]);
    kit.layer(all, |p| {
        heading(p, all, l);
        names(p, r, l);
        r.iter().for_each(|r| slot(p, *r, l));
    })?;
    let w = (r[0].w * k).round();
    let gap = (2.0 * k).round();
    // Both halves are as high, whatever the scale.
    let half = ((r[0].h * k - gap) / 2.0).floor();
    let (h, high) = (half * 2.0 + gap, ((size * 1.0 * k) / 2.0).round() * 2.0 + gap);
    let card = rect(0.0, 0.0, w / k, h / k);
    let body = kit.sheet(w / k, 3.0 * h / k, |p| {
        self::body(p, card, l, ROUND, gap / k);
        p.fill(card.offset(0.0, card.h), ROUND, Color::BLACK);
        p.fill(card.offset(0.0, card.h * 2.0), ROUND, Color::WHITE);
    })?;
    let numbers = |kit: &mut Kit, round: i32, h24: bool| {
        kit.sheet(w * ROW as f32 / k, high * (round / ROW + (round % ROW > 0) as i32) as f32 / k, |p| {
            for n in 0..round {
                let q = rect((n % ROW) as f32 * w / k, (n / ROW) as f32 * high / k, w / k, high / k);
                p.text_lit(&number(n, h24), q.inset(-10.0, -size * 0.2), TextStyle { size, weight: WEIGHT, align: Align::Center, color: l.c.text, wrap: false }, l.c.text.mix(l.c.solid, 0.07));
            }
        })
    };
    let sixty = numbers(kit, 60, true)?;
    let hours = if l.h24 { sixty.clone() } else { numbers(kit, 24, false)? };
    let c = kit.c().clone();
    let m = Make { c: c.clone(), body, w, h, half, digits: high };
    let turn = |since: &str| format!("Clamp({since} / {TURN} + [still], 0, 1)");
    let runs = [("[H]", "[m]", "[ho] / 3600", 24, &hours), ("[M]", "[s]", "[mo] / 60", 60, &sixty), ("[S]", "([s] - [S])", "[so]", 60, &sixty)];
    for (i, (r, (value, since, off, round, sheet))) in r.into_iter().zip(runs).enumerate() {
        // Where the flaps are, counted in numbers. Between two of them one is on its way: which it leaves and how far it is.
        kit.number(&format!("p{i}"), &format!("{value} - 1 + {} + {off}", turn(since)))?;
        kit.number(&format!("o{i}"), &format!("Ceil({{p{i}}} - 0.0005) - 1"))?;
        kit.number(&format!("f{i}"), &format!("{{p{i}}} - {{o{i}}}"))?;
        // From its edge it falls to the stop and springs back twice. While many follow each other there is no time for that.
        kit.number(&format!("u{i}"), &format!("Clamp(({{f{i}}} - {FALLS}) / {}, 0, 1)", 1.0 - FALLS))?;
        let (f, u) = (format!("{{f{i}}}"), format!("{{u{i}}}"));
        let back = |far: f32, from: f32, to: f32| format!("{far} * Sin(3.14159 * Clamp(({u} - {from}) / {}, 0, 1))", to - from);
        let bounce = format!("(Abs({off}) < 0.02 ? {} + {} : 0)", back(BOUNCE[0], 0.5, 0.84), back(BOUNCE[1], 0.84, 1.0));
        let lands = format!("90 * (1 - Pow(Clamp({u} * 2, 0, 1), 2)) + {bounce}");

        let place = c.CreateContainerVisual()?;
        let (x, y) = ((r.x * k).round(), (r.y * k).round());
        place.SetSize(Vector2 { X: w, Y: h })?;
        place.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        // What is nearer is larger, seen from in front of the middle of the card.
        let (cx, cy, eye) = (w / 2.0, h / 2.0, EYE * k);
        place.SetTransformMatrix(Matrix4x4 { M11: 1.0, M22: 1.0, M33: 1.0, M44: 1.0, M31: -cx / eye, M32: -cy / eye, M34: -1.0 / eye, ..Default::default() })?;
        let (was, now) = (format!("Mod({{o{i}}} + {}, {round})", round * 2), format!("Mod({{o{i}}} + {}, {round})", round * 2 + 1));
        let shows = |b: &Half, n: &str, low: bool| {
            let down = if low { high - (high - gap) / 2.0 } else { 0.0 };
            kit.follow(&b.digits, h!("Offset"), &format!("Vector2(-Mod({n}, {ROW}) * {w}, -Floor({n} / {ROW} + 0.001) * {high} - {down})"))
        };
        let put = |v: &ContainerVisual| place.Children()?.InsertAtTop(v);
        // Under the flap lie the upper half of what comes and the lower one of what was.
        let (above, below) = (m.half(sheet, false)?, m.half(sheet, true)?);
        shows(&above, &now, false)?;
        shows(&below, &was, true)?;
        put(&above.v)?;
        put(&below.v)?;
        // The shadow of the flap, deepest as it stands out.
        let shade = m.sheet(1, true)?;
        kit.follow(&shade, h!("Opacity"), &format!("0.62 * Clamp({f} / {FALLS}, 0, 1) * Clamp((1 - {u} * 2), 0, 1)"))?;
        below.v.Children()?.InsertAtTop(&shade)?;
        // The one that falls, and the one that lands.
        let (falls, comes) = (m.half(sheet, false)?, m.half(sheet, true)?);
        shows(&falls, &was, false)?;
        shows(&comes, &now, true)?;
        let dark = m.sheet(1, false)?;
        kit.follow(&dark, h!("Opacity"), &format!("0.65 * Clamp({f} / {FALLS}, 0, 1)"))?;
        falls.v.Children()?.InsertAtTop(&dark)?;
        let bright = m.sheet(2, true)?;
        kit.follow(&bright, h!("Opacity"), &format!("0.16 * Clamp(1 - {u} * 2, 0, 1)"))?;
        comes.v.Children()?.InsertAtTop(&bright)?;
        kit.follow(&falls.v, h!("RotationAngleInDegrees"), &format!("-90 * Pow(Clamp({f} / {FALLS}, 0, 1), 1.9)"))?;
        kit.follow(&comes.v, h!("RotationAngleInDegrees"), &lands)?;
        kit.follow(&falls.v, h!("Opacity"), &format!("{f} < {FALLS} ? 1 : 0"))?;
        kit.follow(&comes.v, h!("Opacity"), &format!("{f} < {FALLS} ? 0 : 1"))?;
        put(&falls.v)?;
        put(&comes.v)?;
        kit.show(&place)?;
        kit.layer(rect(r.x - 6.0, r.cy() - 14.0, r.w + 12.0, 28.0), |p| pins(p, r))?;
    }
    Ok(())
}
