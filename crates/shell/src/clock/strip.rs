// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Digits that roll. All ten lie on one picture, and each place shows two of them: the one that is there now, and the one
//! that goes when it turns over. Which these are and how far they are follows the time, so nobody has to turn them.
use super::{Kit, Look};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::moment::Moment;
use smooth_core::{rect, Rect};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How long a digit takes to turn over, in seconds, and how far it comes, in heights of itself.
const TURN: f32 = 0.52;
const FAR: f32 = 0.85;

/// Makes the light a digit is cut out of. It gets the number that says which digit it is.
type Light<'a> = &'a dyn Fn(&str) -> Result<CompositionBrush>;

pub struct Digits {
    pub sheet: CompositionDrawingSurface,
    /// In pixels.
    pub wide: f32,
    pub high: f32,
    /// How bright they are, as a number for the compositor. Each picture has that for itself: a group that is dimmed as a whole
    /// has to be drawn apart first, for every frame, and that costs more than all the rest of a face.
    pub much: String,
}
#[derive(Clone, Copy)]
pub struct Place {
    /// What it shows, from 0 to 9, and what it showed before that.
    pub now: &'static str,
    pub before: &'static str,
    /// How many seconds ago it could last have changed.
    pub since: &'static str,
}
const fn place(now: &'static str, before: &'static str, since: &'static str) -> Place {
    Place { now, before, since }
}
pub const HOURS: [Place; 2] = [place("Floor([H] / 10)", "Floor(Mod([H] + 23, 24) / 10)", "[m]"), place("Mod([H], 10)", "Mod(Mod([H] + 23, 24), 10)", "[m]")];
/// Counted to twelve, twice a day.
pub const HOURS_12: [Place; 2] =
    [place("Floor((Mod([H] + 11, 12) + 1) / 10)", "Floor((Mod([H] + 10, 12) + 1) / 10)", "[m]"), place("Mod(Mod([H] + 11, 12) + 1, 10)", "Mod(Mod([H] + 10, 12) + 1, 10)", "[m]")];
pub const MINUTES: [Place; 2] = [place("Floor([M] / 10)", "Floor(Mod([M] + 59, 60) / 10)", "[s]"), place("Mod([M], 10)", "Mod([M] + 9, 10)", "[s]")];

pub const SECONDS: [Place; 2] = [place("Floor([S] / 10)", "Floor(Mod([S] + 59, 60) / 10)", "([s] - [S])"), place("Mod([S], 10)", "Mod([S] + 9, 10)", "([s] - [S])")];

/// How far a digit has come: 0 as it sets out, 1 once it is there. One that is the same as before stays where it is.
fn come(p: Place) -> String {
    format!("(({}) == ({}) ? 1 : 1 - Pow(1 - Clamp({} / {TURN} + [still], 0, 1), 4))", p.now, p.before, p.since)
}

impl Digits {
    pub fn new(kit: &mut Kit, size: f32, weight: u16, (color, foot): (Color, Color), tight: f32) -> Result<Digits> {
        Self::taller(kit, size, weight, (color, foot), tight, 1.0)
    }
    /// Drawn out in height by `tall`.
    pub fn taller(kit: &mut Kit, size: f32, weight: u16, (color, foot): (Color, Color), tight: f32, tall: f32) -> Result<Digits> {
        let k = kit.k();
        let wide = ((kit.cx.gfx.shared.measure("0", size, weight, None).0 - tight) * k).round();
        let high = (size * 1.1 * tall * k).round();
        let sheet = kit.sheet(wide / k, high * 10.0 / k, |p| {
            for i in 0..10 {
                let r = rect(0.0, i as f32 * high / k, wide / k, high / k);
                let r = r.inset(-size * 0.2, -size * 0.2);
                p.taller(r, tall, |p| p.text_lit(&i.to_string(), p.area(), TextStyle { size, weight, align: Align::Center, color, wrap: false }, foot));
            }
        })?;
        Ok(Digits { sheet, wide, high, much: "1".into() })
    }
    /// The same ones, as bright as `much` says.
    pub fn dimmed(&self, much: impl Into<String>) -> Digits {
        Digits { sheet: self.sheet.clone(), much: much.into(), ..*self }
    }
    /// One place, its corner at `x`, `y` in pixels. `lone`: a nought there is not written.
    pub fn place(&self, kit: &Kit, x: f32, y: f32, p: Place, lone: bool) -> Result<ContainerVisual> {
        self.seen(kit, x, y, p, lone, None)
    }
    /// The same digit cut out of `light`, a brush for each of the two there are at a time.
    pub fn seen(&self, kit: &Kit, x: f32, y: f32, p: Place, lone: bool, through: Option<Light>) -> Result<ContainerVisual> {
        let c = kit.c().clone();
        let cell = c.CreateContainerVisual()?;
        cell.SetSize(Vector2 { X: self.wide, Y: self.high })?;
        cell.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
        cell.SetClip(&c.CreateInsetClip()?)?;
        let (come, far) = (come(p), self.high * FAR);
        for (digit, y, light) in [(p.before, format!("-{far} * {come}"), format!("1 - {come}")), (p.now, format!("{far} * (1 - {come})"), come.clone())] {
            let face = c.CreateSurfaceBrushWithSurface(&self.sheet)?;
            face.SetStretch(CompositionStretch::None)?;
            face.SetHorizontalAlignmentRatio(0.0)?;
            face.SetVerticalAlignmentRatio(0.0)?;
            kit.follow(&face, h!("Offset.Y"), &format!("-{} * ({digit})", self.high))?;
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: self.wide, Y: self.high })?;
            match through {
                Some(light) => {
                    let both = c.CreateMaskBrush()?;
                    both.SetMask(&face)?;
                    both.SetSource(&light(&y)?)?;
                    v.SetBrush(&both)?;
                }
                None => v.SetBrush(&face)?,
            }
            kit.follow(&v, h!("Offset.Y"), &y)?;
            // Without a size it costs nothing. The compositor would go on cutting it out, seen or not.
            if through.is_some() {
                kit.follow(&v, h!("Size.X"), &format!("({light}) > 0 ? {} : 0", self.wide))?;
            }
            let light = format!("({light}) * ({})", self.much);
            kit.follow(&v, h!("Opacity"), &if lone { format!("({digit}) == 0 ? 0 : {light}") } else { light })?;
            cell.Children()?.InsertAtTop(&v)?;
        }
        Ok(cell)
    }
}

/// The hours and the minutes beside each other in the middle, lit from above. `y` is how far below the middle of the box.
pub struct Line {
    pub y: f32,
    pub size: f32,
    pub tight: f32,
    pub apart: f32,
}
impl Line {
    fn colors(l: &Look) -> (Color, Color) {
        (l.c.text, l.c.text.mix(l.c.solid, 0.18))
    }
    pub fn draw(&self, p: &Painter, all: Rect, l: &Look, t: Moment) {
        self.draw_in(p, all, Self::colors(l), l, t)
    }
    pub fn draw_in(&self, p: &Painter, all: Rect, (color, foot): (Color, Color), l: &Look, t: Moment) {
        let digits = t.digits(l.h24);
        let lone = digits[0] == 0 && !l.h24;
        let style = TextStyle { size: self.size, weight: 650, align: Align::Center, color, wrap: false };
        let wide = p.measure("0", self.size, 650) - self.tight;
        for (i, d) in digits.into_iter().enumerate().skip(lone as usize) {
            let x = all.cx() + (i as f32 - if lone { 2.5 } else { 2.0 }) * wide + if i > 1 { self.apart / 2.0 } else { -self.apart / 2.0 };
            p.text_lit(&d.to_string(), rect(x - 20.0, all.cy() + self.y - self.size, wide + 40.0, self.size * 2.0), style, foot);
        }
    }
    pub fn build(&self, kit: &mut Kit) -> Result<()> {
        let digits = self.digits(kit, Self::colors(kit.look))?;
        let hours = if kit.look.h24 { HOURS } else { HOURS_12 };
        self.lay(kit, &digits, [hours[0], hours[1], MINUTES[0], MINUTES[1]])
    }
    pub fn digits(&self, kit: &mut Kit, colors: (Color, Color)) -> Result<Digits> {
        Digits::new(kit, self.size, 650, colors, self.tight)
    }
    /// Four places beside each other.
    pub fn lay(&self, kit: &Kit, digits: &Digits, places: [Place; 4]) -> Result<()> {
        let (k, h24) = (kit.k(), kit.look.h24);
        let time = kit.c().CreateContainerVisual()?;
        time.SetSize(Vector2 { X: kit.w * k, Y: kit.h * k })?;
        let apart = (self.apart * k).round();
        let left = (kit.w / 2.0 * k - apart / 2.0 - 2.0 * digits.wide).round();
        let top = ((kit.h / 2.0 + self.y) * k - digits.high / 2.0).round();
        for (i, p) in places.into_iter().enumerate() {
            let x = left + i as f32 * digits.wide + if i > 1 { apart } else { 0.0 };
            time.Children()?.InsertAtTop(&digits.place(kit, x, top, p, i == 0 && !h24)?)?;
        }
        if !h24 {
            // One digit less stands in the middle too.
            kit.follow(&time, h!("Offset.X"), &format!("(({}) == 0 ? -{} : 0)", places[0].now, (digits.wide / 2.0).round()))?;
        }
        kit.show(&time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same sums, by hand: every place of every minute of a day, and what was there a minute before.
    #[test]
    fn places_know_what_was_there_before() {
        let two = |n: i32| [n / 10, n % 10];
        for h in 0..24 {
            let was = (h + 23) % 24;
            let twelve = |h: i32| (h + 11) % 12 + 1;
            assert_eq!(twelve(was), (h + 10) % 12 + 1, "at {h}");
            assert_eq!(two(twelve(h)), two(if h % 12 == 0 { 12 } else { h % 12 }));
        }
        for m in 0..60 {
            assert_eq!((m + 59) % 60 % 10, (m + 9) % 10);
        }
        assert!(come(MINUTES[1]).contains("[s] / 0.52"));
    }
}
