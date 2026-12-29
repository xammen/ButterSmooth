// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Les points: the time on a board of small lamps, and under it sixty more that come on one by one. Each second goes out from its
//! lamp as a wave over all the others.
use super::strip::{Place, HOURS, HOURS_12, MINUTES};
use super::{heading, Kit, Look, Says};
use smooth_compose::Painter;
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const COLS: usize = 25;
const ROWS: usize = 17;
const EDGE: f32 = 22.0;
const TOP: f32 = 42.0;
/// How large a lamp is, in parts of the room it has: off, on, and as a wave goes over it.
const OFF: f32 = 0.17;
const ON: f32 = 0.41;
const HIT: f32 = 0.25;
const FAINT: f32 = 0.17;
/// Where the digits begin, and the seconds: twenty to a row, with a gap after ten.
const PLACES: [usize; 4] = [0, 6, 14, 20];
const HIGH: usize = 1;
const LOW: usize = 13;
const LEFT: usize = 2;
/// How long a lamp takes to come on, digits to change, and all sixty to go out, in seconds.
const COMES: f32 = 0.4;
const TURNS: f32 = 0.5;
const GOES: f32 = 0.9;
/// How far a wave goes in its second, in lamps, and how strong it is as it sets out.
const FAR: f32 = 24.0;
const WAVE: f32 = 0.42;

const FONT: [[&str; 9]; 10] = [
    [" ### ", "#   #", "#   #", "#   #", "#   #", "#   #", "#   #", "#   #", " ### "],
    ["  #  ", " ##  ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", "  #  ", " ### "],
    [" ### ", "#   #", "    #", "    #", "   # ", "  #  ", " #   ", "#    ", "#####"],
    [" ### ", "#   #", "    #", "    #", "  ## ", "    #", "    #", "#   #", " ### "],
    ["   # ", "  ## ", "  ## ", " # # ", " # # ", "#  # ", "#####", "   # ", "   # "],
    ["#####", "#    ", "#    ", "#### ", "    #", "    #", "    #", "#   #", " ### "],
    ["  ## ", " #   ", "#    ", "#    ", "#### ", "#   #", "#   #", "#   #", " ### "],
    ["#####", "    #", "    #", "   # ", "   # ", "  #  ", "  #  ", " #   ", " #   "],
    [" ### ", "#   #", "#   #", "#   #", " ### ", "#   #", "#   #", "#   #", " ### "],
    [" ### ", "#   #", "#   #", "#   #", " ####", "    #", "    #", "   # ", " ##  "],
];

/// The seconds run to where they belong.
pub fn behind(_: &Says, t: Moment) -> [f32; 3] {
    [t.rounds()[0], 0.0, 0.0]
}

#[derive(Clone, Copy)]
struct Board {
    x: f32,
    y: f32,
    /// The room one lamp has.
    w: f32,
    h: f32,
}
impl Board {
    fn new(all: Rect, small: bool) -> Board {
        let (edge, top) = if small { (0.0, 0.0) } else { (EDGE, TOP) };
        let (w, h) = ((all.w - edge * 2.0) / COLS as f32, (all.h - top - edge * 0.6) / ROWS as f32);
        Board { x: all.x + edge, y: all.y + top, w, h }
    }
    fn lamp(&self, p: &Painter, col: usize, row: usize, size: f32, color: Color) {
        p.circle(self.x + (col as f32 + 0.5) * self.w, self.y + (row as f32 + 0.5) * self.h, self.w * size, color);
    }
    fn digit(&self, p: &Painter, d: usize, col: usize, row: usize, color: Color) {
        for (y, line) in FONT[d].iter().enumerate() {
            for (x, _) in line.bytes().enumerate().filter(|c| c.1 == b'#') {
                self.lamp(p, col + x, row + y, ON, color);
            }
        }
    }
    /// The lamp of a second.
    fn second(&self, p: &Painter, s: usize, color: Color) {
        self.lamp(p, LEFT + s % 20 + (s % 20 >= 10) as usize, LOW + s / 20, ON, color);
    }
}

pub fn draw(p: &mut Painter, all: Rect, l: &Look, t: Moment) {
    let b = Board::new(all, l.small);
    if !l.small {
        heading(p, all, l);
    }
    (0..COLS * ROWS).for_each(|i| b.lamp(p, i % COLS, i / COLS, OFF, l.c.text.alpha(FAINT)));
    for (i, (d, col)) in t.digits(l.h24).into_iter().zip(PLACES).enumerate() {
        if i > 0 || d > 0 || l.h24 {
            b.digit(p, d as usize, col, HIGH, l.c.text);
        }
    }
    (0..=t.second() as usize).for_each(|s| b.second(p, s, l.hand));
}

pub fn build(kit: &mut Kit) -> Result<()> {
    let (l, k, all) = (kit.look, kit.k(), rect(0.0, 0.0, kit.w, kit.h));
    let b = Board::new(all, false);
    let c = kit.c().clone();
    kit.layer(all, |p| {
        heading(p, all, l);
        (0..COLS * ROWS).for_each(|i| b.lamp(p, i % COLS, i / COLS, OFF, l.c.text.alpha(FAINT)));
    })?;
    let plain = |s: &CompositionDrawingSurface| -> Result<CompositionSurfaceBrush> {
        let b = c.CreateSurfaceBrushWithSurface(s)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetHorizontalAlignmentRatio(0.0)?;
        b.SetVerticalAlignmentRatio(0.0)?;
        Ok(b)
    };
    // Which second it is, or on the way there seems to be, and where its lamp is: the column and the row.
    let now = format!("Floor([s] + Min([so], 0) + {})", 0.0001);
    let into = format!("Mod({now}, 20)");
    let col = format!("({LEFT} + {into} + ({into} > 9.5 ? 1 : 0))");
    let row = format!("({LOW} + Floor(({now} + 0.001) / 20))");

    // The wave is a ring of light behind all lamps, that begins at the one that has just come on and grows.
    const RING: f32 = 120.0;
    let ring = kit.sheet(RING, RING, |p| {
        let lit = |a: f32| l.c.text.alpha(a);
        p.glow(RING / 2.0, RING / 2.0, RING / 2.0, &[(0.0, lit(0.0)), (0.72, lit(0.0)), (0.88, lit(1.0)), (1.0, lit(0.0))]);
    })?;
    let lamps = kit.sheet(kit.w, kit.h, |p| (0..COLS * ROWS).for_each(|i| b.lamp(p, i % COLS, i / COLS, HIT, l.c.text.alpha(1.0))))?;
    let (light, both) = (plain(&ring)?, c.CreateMaskBrush()?);
    light.SetCenterPoint(Vector2 { X: RING * k / 2.0, Y: RING * k / 2.0 })?;
    let gone = "([s] - [S])";
    let grown = format!("Max({gone} * {}, 0.01)", FAR * b.w / (RING / 2.0 * 0.88));
    kit.follow(&light, h!("Scale"), &format!("Vector2({grown}, {grown})"))?;
    let at = |cell: &str, from: f32, room: f32| format!("({} + ({cell} + 0.5) * {})", (from - RING / 2.0) * k, room * k);
    kit.follow(&light, h!("Offset"), &format!("Vector2({}, {})", at(&col, b.x, b.w), at(&row, b.y, b.h)))?;
    both.SetMask(&plain(&lamps)?)?;
    both.SetSource(&light)?;
    let wave = c.CreateSpriteVisual()?;
    wave.SetSize(Vector2 { X: kit.w * k, Y: kit.h * k })?;
    wave.SetBrush(&both)?;
    kit.follow(&wave, h!("Opacity"), &format!("[still] > 0.5 ? 0 : (1 - {gone}) * Min({gone} * 8, 1) * {WAVE}"))?;
    kit.show(&wave)?;

    // Digits lie on one picture above each other.
    let (w, h) = ((5.0 * b.w * k).ceil() + 2.0, (9.0 * b.h * k).ceil() + 2.0);
    let sheet = kit.sheet(w / k, h * 10.0 / k, |p| (0..10).for_each(|d| Board { x: 0.0, y: d as f32 * h / k, ..b }.digit(p, d, 0, 0, l.c.text)))?;
    let hours = if l.h24 { HOURS } else { HOURS_12 };
    for (i, (Place { now, before, since }, col)) in hours.into_iter().chain(MINUTES).zip(PLACES).enumerate() {
        // The new ones are on before the old ones go out, so a lamp that is in both never flickers.
        let t = format!("Clamp({since} / {TURNS} + [still], 0, 1)");
        let same = format!("({now}) == ({before})");
        for (digit, light) in [(before, format!("({same} ? 0 : 1 - Clamp({t} * 2 - 1, 0, 1))")), (now, format!("({same} ? 1 : Clamp({t} * 2, 0, 1))"))] {
            let (v, face) = (c.CreateSpriteVisual()?, plain(&sheet)?);
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: (b.x + col as f32 * b.w) * k, Y: (b.y + HIGH as f32 * b.h) * k, Z: 0.0 })?;
            v.SetBrush(&face)?;
            kit.follow(&face, h!("Offset.Y"), &format!("-{h} * ({digit})"))?;
            kit.follow(&v, h!("Opacity"), &if i == 0 && !l.h24 { format!("({digit}) == 0 ? 0 : {light}") } else { light })?;
            kit.show(&v)?;
        }
    }

    // The seconds that are over, a row at a time.
    for r in 0..3 {
        let line = rect(b.x, b.y + (LOW + r) as f32 * b.h, COLS as f32 * b.w, b.h);
        let v = kit.layer(line, |p| (r * 20..r * 20 + 20).for_each(|s| b.second(p, s, l.hand)))?;
        let clip = c.CreateInsetClip()?;
        let n = format!("Clamp({now} - {}, 0, 20)", r * 20);
        kit.follow(&clip, h!("RightInset"), &format!("{} - ({LEFT} + {n} + ({n} > 10.5 ? 1 : 0)) * {}", line.w * k, b.w * k))?;
        v.SetClip(&clip)?;
    }
    // The one that has just begun.
    let one = rect(b.x, b.y, b.w, b.h);
    let new = kit.layer(one, |p| b.lamp(p, 0, 0, ON, l.hand))?;
    let place = |cell: &str, from: f32, room: f32| format!("{} + {cell} * {}", (from * k).round(), room * k);
    kit.follow(&new, h!("Offset"), &format!("Vector3({}, {}, 0)", place(&col, b.x, b.w), place(&row, b.y, b.h)))?;
    kit.follow(&new, h!("Opacity"), &format!("[still] > 0.5 || [so] < -0.5 ? 1 : 1 - Pow(1 - Clamp({gone} / {COMES}, 0, 1), 3)"))?;
    // Those of the minute before go out together, unless it is only just filling.
    let low = rect(b.x, b.y + LOW as f32 * b.h, COLS as f32 * b.w, 3.0 * b.h);
    let old = kit.layer(low, |p| (0..60).for_each(|s| b.second(p, s, l.hand)))?;
    kit.follow(&old, h!("Opacity"), &format!("Abs([so]) < 0.01 && [still] < 0.5 ? Pow(Clamp(1 - [s] / {GOES}, 0, 1), 2) : 0"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_digit_fits_its_place_and_is_none_of_the_others() {
        for (d, lines) in FONT.iter().enumerate() {
            assert!(lines.iter().all(|l| l.len() == 5), "{d}");
            assert_eq!(FONT.iter().filter(|o| *o == lines).count(), 1, "{d}");
        }
        assert_eq!(PLACES[3] + 5, COLS);
        const { assert!(LEFT + 21 <= COLS && LOW + 3 < ROWS && HIGH + 9 < LOW) };
    }
}
