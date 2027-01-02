// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the bar shows while it is something else, and the tools below a picture. A row of buttons, lines and colours is all that most tools need; one that wants
//! more brings a size and a picture of its own.
use super::bar::{lit_round, tile, EDGE};
use super::signs::Sign;
use crate::guise::Guise;
use crate::shoot::{Shooting, INKS};
use crate::state::*;
use crate::ui::{Ctx, Role, Ui};
use smooth_compose::painter::Shared;
use smooth_core::{rect, Rect};

pub const BUTTON: f32 = 34.0;
const GAP: f32 = 2.0;
pub const SIGN: f32 = 17.0;
/// A line between two groups, with the air around it.
const LINE: f32 = 13.0;
const INK: f32 = 24.0;
/// From the end of the row to the end of the bar.
const END: f32 = EDGE + 3.0;
/// Between the bar and each side of the screen.
const FREE: f32 = 12.0;
/// How narrow the row can become where a screen has no room for all of it: buttons and colours move closer together, and only then.
const LEAST: f32 = 0.68;
/// On the plate below a picture there is room for a second line, so there they stay easy to hit: what is narrower than that is broken.
const CLOSE: f32 = 0.88;
/// That plate: how round it is, how round what is lit on it, and how much higher than that each line.
pub const PLATE: f32 = 14.0;
const AROUND: f32 = 4.0;
/// How high what is lit in a line is, as in the bar.
const LIT: f32 = 34.0;

/// What can stand in the row.
pub enum Item {
    /// `on`: one of several, and whether it is the one.
    Sign {
        sign: &'static Sign,
        name: String,
        on: Option<bool>,
        off: bool,
        act: Act,
    },
    Line,
    Ink {
        n: usize,
        name: String,
        on: bool,
        off: bool,
    },
    /// How thick what is drawn is, as a dot of that size.
    Size {
        n: usize,
        name: String,
        on: bool,
        off: bool,
    },
    /// The one that ends it.
    Go {
        name: String,
        act: Act,
    },
}

fn row(st: &State, g: Guise) -> Vec<Item> {
    match g {
        Guise::Pick => super::shoot::pick(st),
        Guise::Edit => super::shoot::edit(st),
        Guise::Say | Guise::Dictate(_) => vec![],
    }
}
/// `snug`: 1 where there is room for all of it, and less where there is not.
fn wide(sh: &Shared, i: &Item, snug: f32) -> f32 {
    match i {
        Item::Sign { .. } => BUTTON * snug,
        Item::Line => LINE * snug,
        Item::Ink { .. } | Item::Size { .. } => INK * snug,
        Item::Go { name, .. } => 5.0 + go(sh, name),
    }
}
fn long(sh: &Shared, all: &[Item], snug: f32) -> f32 {
    all.iter().map(|i| wide(sh, i, snug) + GAP * snug).sum::<f32>() - GAP * snug + 2.0 * END
}
/// How close together all of it has to be on a screen of that width.
fn snug(sh: &Shared, all: &[Item], screen: f32) -> f32 {
    let (full, none) = (long(sh, all, 1.0), long(sh, all, 0.0));
    ((screen - 2.0 * FREE - none) / (full - none).max(1.0)).clamp(LEAST, 1.0)
}
/// Where each line of it ends, and how close together they are. In two lines it is broken where one group ends, so that both are about
/// as long.
fn lines(sh: &Shared, all: &[Item], screen: f32, g: Guise) -> (Vec<usize>, f32) {
    let k = snug(sh, all, screen);
    if !g.is_below() || k >= CLOSE {
        return (vec![all.len()], k);
    }
    let longer = |n: usize| long(sh, &all[..n], 1.0).max(long(sh, &all[n + 1..], 1.0));
    let ends = (1..all.len() - 1).filter(|n| matches!(all[*n], Item::Line));
    let Some(at) = ends.min_by(|a, b| longer(*a).total_cmp(&longer(*b))) else { return (vec![all.len()], k) };
    (vec![at, all.len()], snug(sh, &all[..at], screen).min(snug(sh, &all[at + 1..], screen)))
}
pub fn go(sh: &Shared, name: &str) -> f32 {
    sh.measure(name, 13.0, 600, None).0.ceil() + 30.0
}

/// How wide it is; the bar says how tall, but for what lies below a picture.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, g: Guise) -> (f32, f32) {
    let w = match g {
        Guise::Say => super::shoot::said_wide(st, sh),
        Guise::Dictate(f) => super::dictation::wide(st, sh, f),
        g => {
            let all = row(st, g);
            let (ends, k) = lines(sh, &all, ctx.w, g);
            let w = parts(&all, &ends).map(|l| long(sh, l, k)).fold(0.0, f32::max);
            if g.is_below() {
                return (w.ceil(), ends.len() as f32 * (LIT + AROUND) + AROUND);
            }
            w
        }
    };
    (w, super::bar::island_h(st))
}

/// The lines. What would stand between two of them is left out.
fn parts<'a>(all: &'a [Item], ends: &'a [usize]) -> impl Iterator<Item = &'a [Item]> {
    ends.iter().enumerate().map(|(n, end)| &all[if n == 0 { 0 } else { ends[n - 1] + 1 }..*end])
}

pub fn draw(ui: &mut Ui, g: Guise) {
    match g {
        Guise::Say => return super::shoot::said(ui),
        Guise::Dictate(f) => return super::dictation::draw(ui, f),
        _ => {}
    }
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let all = row(st, g);
    let (ends, k) = lines(ui.p.shared(), &all, ui.ctx.w, g);
    // Each line is in the middle. What is beside its buttons belongs to them, all the way to the edge and to the next line.
    let begins = |l: &[Item]| END + (a.w - long(ui.p.shared(), l, k)) / 2.0;
    let starts: Vec<f32> = parts(&all, &ends).map(begins).collect();
    let round = if g.is_below() { PLATE - AROUND } else { lit_round(st) };
    let h = a.h / ends.len() as f32;
    let (mut x, mut line) = (starts[0], 0);
    for (n, i) in all.into_iter().enumerate() {
        if n == ends[line] {
            line += 1;
            x = starts[line];
            continue;
        }
        let top = h * line as f32;
        let w = wide(ui.p.shared(), &i, k);
        let r: Rect = tile(x, w, h).offset(0.0, top + if line == 0 { AROUND / 4.0 } else { -AROUND / 4.0 } * (ends.len() - 1) as f32);
        x += w + GAP * k;
        match i {
            Item::Sign { sign, name, on, off, act } => {
                let lit = on == Some(true);
                ui.plate(("on", n), r, round, if lit { c.track } else { c.track.alpha(0.0) });
                let col = if off {
                    c.faint
                } else if lit {
                    c.text
                } else {
                    c.dim
                };
                ui.part(("sign", n), r, |ui| sign.draw(ui.p, r, SIGN, col));
                let s = ui.spot(rect(r.x, top, w, h), &name, round, act);
                (s.ground, s.off, s.tip) = (Some(r), off, Some(name));
                if let Some(on) = on {
                    s.role = Role::Radio(on);
                }
            }
            Item::Line => ui.part(("line", n), r, |ui| ui.p.fill(r.center(1.0, 18.0), 0.0, c.line)),
            Item::Ink { n, name, on, off } => {
                let ink = if off { INKS[n].alpha(0.3) } else { INKS[n] };
                let on = on && !off;
                let dot = r.center(12.0, 12.0);
                ui.plate(("around", n), r.center(19.0, 19.0), 9.5, if on { c.text } else { c.text.alpha(0.0) });
                ui.plate(("between", n), r.center(16.0, 16.0), 8.0, if on { c.solid } else { c.solid.alpha(0.0) });
                ui.part(("ink", n), r, |ui| {
                    // On a light bar white needs a rim.
                    ui.p.fill(dot, 6.0, ink);
                    ui.p.stroke(dot, 6.0, 1.0, c.line);
                });
                let s = ui.spot(rect(r.x, top, w, h), &name, round, Act::Shoot(Shooting::Ink(n)));
                (s.glow, s.role, s.off, s.tip) = (None, Role::Radio(on), off, Some(name));
            }
            Item::Size { n, name, on, off } => {
                let side = [4.5, 7.0, 10.5][n.min(2)];
                let on = on && !off;
                let col = if off {
                    c.faint
                } else if on {
                    c.text
                } else {
                    c.dim
                };
                ui.plate(("on", n), r.center(r.w.min(INK), INK), round.min(8.0), if on { c.track } else { c.track.alpha(0.0) });
                ui.part(("size", n), r, |ui| ui.p.fill(r.center(side, side), side / 2.0, col));
                let s = ui.spot(rect(r.x, top, w, h), &name, round, Act::Shoot(Shooting::Size(n)));
                (s.glow, s.role, s.off, s.tip) = (None, Role::Radio(on), off, Some(name));
            }
            Item::Go { name, act } => {
                let r = Rect { x: r.x + 5.0, w: r.w - 5.0, ..r };
                ui.part(("go", n), r, |ui| {
                    ui.p.fill(r, round, c.primary);
                    ui.center(&name, r, 13.0, 600, c.on_primary);
                });
                let s = ui.spot(rect(r.x, top, r.w, h), &name, round, act);
                s.ground = Some(r);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Everything has its place on a small screen as well, and nothing is moved together where there is room.
    #[test]
    #[ignore = "changes the language of all of this program"]
    fn all_of_it_is_there_on_a_small_screen() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let st = crate::render::demo(true, None, None);
        for l in smooth_core::i18n::offered() {
            smooth_core::i18n::set_language(l.code);
            for g in [Guise::Pick, Guise::Edit] {
                let all = row(&st, g);
                if g.is_below() {
                    for screen in [480.0, 540.0, 617.0, 720.0, 960.0, 1280.0, 2048.0] {
                        let (ends, k) = lines(&sh, &all, screen, g);
                        let longest = parts(&all, &ends).map(|l| long(&sh, l, k)).fold(0.0, f32::max);
                        println!("{} on {screen}: {} lines, {k:.2}, {longest:.0}", l.code, ends.len());
                        assert!(longest <= screen - 2.0 * FREE + 0.5 && k >= 0.8, "{} on {screen}", l.code);
                        // Only what stood between the two lines is left out.
                        assert_eq!(parts(&all, &ends).map(|l| l.len()).sum::<usize>(), all.len() + 1 - ends.len());
                    }
                    continue;
                }
                let whole = long(&sh, &all, 1.0);
                println!("{} {whole:.0}, at the least {:.0}", l.code, long(&sh, &all, LEAST));
                for screen in [720.0, 800.0, 853.0, 1024.0, 1280.0, 1920.0] {
                    let k = snug(&sh, &all, screen);
                    assert!(long(&sh, &all, k) <= screen - 2.0 * FREE + 0.5, "{} on {screen}", l.code);
                    assert!(k == 1.0 || whole > screen - 2.0 * FREE);
                }
            }
        }
    }
}
