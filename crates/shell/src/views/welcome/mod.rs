// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The pages of the welcome, each in a panel that grows out of the bar. What is asked is `core::tour`, what a click does is `tour.rs`,
//! and the panel itself, the blocks of butter and all that flies are `overlay/table.rs`. Each step has a size of its own; places in it
//! count from the middle, and from the top or, below zero, from the bar.
use crate::logo;
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::Color;
use smooth_core::config::{Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::theme::ALL;
use smooth_core::tour::Moment;
use smooth_core::{rect, Rect};

pub mod clock;
mod extras;
mod install;
mod music;
mod ready;
mod style;
mod widgets;

/// How round the panel is, and how round what lies in it.
pub const ROUND: f32 = 18.0;
const TILE: f32 = 13.0;
/// The pixels of the name, and how far below the upper end of the panel it is.
const NAME: f32 = 3.6;
const NAME_Y: f32 = 26.0;
/// The bar is so much wider than the panel on both sides: its own corner, the one between the two, and a little of it straight.
pub const ASIDE: f32 = 32.0;
/// Between the panel in the middle of the screen and the sides of that.
const BESIDE: f32 = 36.0;
/// What the bar has of the screen, and what the block needs above the panel: when it is small, on its way in, and at the end.
const BAR: f32 = 52.0;
const ABOVE: f32 = 58.0;

/// How large the panel is, and how many units of the interface there are for one of the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub z: f32,
    pub w: f32,
    pub h: f32,
}
/// Some languages need more room for the same.
fn wordy() -> bool {
    matches!(smooth_core::i18n::tag().get(..2), Some("de" | "ru" | "pl" | "pt" | "es" | "it"))
}
/// What a step would like to have.
fn wants(st: &State, m: Moment) -> (f32, f32) {
    let (t, wordy) = (st.tour.unwrap_or_default(), wordy());
    match m {
        // Where the bar is at the top the block stands in the panel.
        Moment::Install => (if wordy { 500.0 } else { 430.0 }, if st.adrift || t.file != Leftover::None { 178.0 } else { 122.0 } + if st.cfg.bar.edge == Edge::Top { 124.0 } else { 0.0 }),
        Moment::Style => (704.0, 206.0),
        Moment::Clock => (704.0, 382.0),
        Moment::Widgets => (if wordy { 736.0 } else { 704.0 }, if t.more { 358.0 } else { 246.0 }),
        Moment::Music => (600.0, if t.source.is_some() { 336.0 } else { 212.0 }),
        Moment::Extras => (640.0, 318.0),
        Moment::Ready if st.plugs.len() > 1 => (if wordy { 760.0 } else { 704.0 }, 238.0),
        Moment::Ready => (if wordy { 600.0 } else { 560.0 }, 238.0),
    }
}
impl Body {
    /// The same drawing on every screen, and smaller where there is no room for it.
    pub fn of(st: &State, ctx: Ctx, m: Moment) -> Body {
        let (w, h) = wants(st, m);
        let z = ((ctx.w - 2.0 * BESIDE) / w).min((ctx.h - BAR - ABOVE) / h).clamp(0.6, 1.0);
        Body { z, w: (w * z / 2.0).round() * 2.0, h: (h * z).round() }
    }
    /// On this screen, while it is there.
    pub fn here(st: &State, ctx: Ctx) -> Option<Body> {
        let t = st.tour.filter(|t| t.stands() && st.main == ctx.monitor)?;
        Some(Body::of(st, ctx, t.at))
    }
    /// A place of the drawing, on the page: `x` from the middle, `y` from the top, or below zero from the bar.
    pub fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let z = self.z;
        let top = if y < 0.0 { self.h + y * z } else { y * z };
        rect((self.w / 2.0 + x * z).round(), top.round(), (w * z).round(), (h * z).round())
    }
    /// So many of the same size in rows of `cols`.
    fn row(&self, n: usize, (w, h): (f32, f32), gap: f32, y: f32, cols: usize) -> Vec<Rect> {
        let place = |i: usize| {
            let in_row = cols.min(n - i / cols * cols) as f32;
            let left = -(in_row * w + (in_row - 1.0) * gap) / 2.0;
            self.at(left + (i % cols) as f32 * (w + gap), y + (i / cols) as f32 * (h + gap), w, h)
        };
        (0..n).map(place).collect()
    }
    /// The tile of a theme, and where its block is on it.
    fn theme(&self, i: usize) -> Rect {
        self.at(i as f32 * 75.0 - 335.0, -146.0, 70.0, 84.0)
    }
    pub fn block(&self, i: usize) -> Rect {
        let (r, z) = (self.theme(i), self.z);
        rect(r.cx() - 21.0 * z, r.y + 9.0 * z, 42.0 * z, 42.0 * z)
    }
    /// The large clock.
    pub fn face(&self) -> Rect {
        self.at(-124.5, 54.0, 249.0, 216.0)
    }
}
/// What every page is drawn with.
#[derive(Clone, Copy)]
struct On {
    b: Body,
    z: f32,
}
impl On {
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        self.b.at(x, y, w, h)
    }
    /// Words, as large as they are drawn or as large as they fit.
    fn words(&self, ui: &Ui, text: &str, r: Rect, (size, weight): (f32, u16), color: Color, align: Align) {
        let size = self.fits(ui, text, r.w, size, weight);
        ui.p.text(text, r, Ui::style(size, weight, color, align));
    }
    fn fits(&self, ui: &Ui, text: &str, w: f32, size: f32, weight: u16) -> f32 {
        let size = size * self.z;
        let need = ui.p.measure(text, size, weight);
        // Smaller than that nobody can read it, and it ends in dots.
        if need <= w {
            size
        } else {
            (size * w / need * 0.995).max(size * 0.7)
        }
    }
    fn middle(&self, ui: &Ui, text: &str, r: Rect, how: (f32, u16), color: Color) {
        self.words(ui, text, r, how, color, Align::Center);
    }
    /// One of the pieces that lie on the panel.
    fn tile(&self, ui: &mut Ui, key: impl std::hash::Hash, r: Rect, round: f32) {
        ui.row_card(("tile", smooth_compose::painter::mark(key)), r, round * self.z, ui.c.card);
    }
    /// How wide a button is that says this.
    fn wide(&self, ui: &Ui, label: &str, glyph: bool) -> f32 {
        (ui.p.measure(label, 13.0 * self.z, 600) + if glyph { 48.0 } else { 28.0 } * self.z).ceil()
    }
    /// A button as wide as its words, with its left end at `r.x`.
    fn button<'u>(&self, ui: &'u mut Ui, x: f32, y: f32, label: &str, glyph: Option<char>, act: Act) -> &'u mut Spot {
        let z = self.z;
        let r = rect(x.round(), y.round(), self.wide(ui, label, glyph.is_some()), (34.0 * z).round());
        ui.row_card(("button", label), r, 10.0 * z, ui.c.card);
        ui.part(("button", label), r, |ui| {
            let mut q = r.inset(14.0 * z, 0.0);
            if let Some(g) = glyph {
                ui.p.icon(g, q.cut_right(13.0 * z), 12.0 * z, ui.c.text);
                q.cut_right(7.0 * z);
            }
            ui.center(label, q.inset(-4.0, 0.0), 13.0 * z, 600, ui.c.text);
        });
        ui.spot(r, label, 10.0 * z, act)
    }
    /// Several to choose from in a row, the chosen one with a light behind it. `cell`: how each is drawn.
    fn choices(&self, ui: &mut Ui, key: &str, cells: &[Rect], items: Vec<(String, bool, Act)>, cell: impl Fn(&mut Ui, usize, Rect, bool)) {
        let (Some(a), Some(b)) = (cells.first(), cells.last()) else { return };
        let k = 3.0 * self.z;
        let all = rect(a.x, a.y, b.right() - a.x, a.h).inset(-k, -k);
        ui.within(key, |ui| {
            ui.plate("ground", all, 12.0 * self.z, ui.c.well);
            if let Some(i) = items.iter().position(|i| i.1) {
                ui.light("chosen", all, cells[i], 9.0 * self.z, ui.c.raised);
            }
            for (i, ((label, on, act), r)) in items.into_iter().zip(cells).enumerate() {
                ui.part(("choice", i), *r, |ui| cell(ui, i, *r, on));
                ui.spot(*r, &label, 9.0 * self.z, act).role = Role::Radio(on);
            }
        });
    }
    /// The same with words. `cells`: see there.
    fn names(&self, ui: &mut Ui, key: &str, cells: &[Rect], items: Vec<(String, bool, Act)>) {
        let says: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        self.choices(ui, key, cells, items, |ui, i, r, on| ui.center(&says[i], r, 12.5 * self.z, 600, if on { ui.c.text } else { ui.c.dim }));
    }
    /// A place for each of these words, from the right end of all of them to the left. `right`, `y`: of their ground.
    fn cells<'t>(&self, ui: &Ui, (right, y): (f32, f32), says: impl DoubleEndedIterator<Item = &'t str>) -> Vec<Rect> {
        let z = self.z;
        let mut x = right - 3.0 * z;
        let mut all: Vec<Rect> = says
            .rev()
            .map(|t| {
                let w = (ui.p.measure(t, 12.5 * z, 600) + 22.0 * z).ceil();
                x -= w;
                let r = rect(x.round(), (y + 3.0 * z).round(), w, (30.0 * z).round());
                x -= 2.0 * z;
                r
            })
            .collect();
        all.reverse();
        all
    }
    /// The row of settings above the way on: its place, and how far in it begins and ends.
    fn line(&self, y: f32, pad: f32) -> Rect {
        let r = self.at(0.0, y, 0.0, 36.0);
        rect(pad * self.z, r.y, self.b.w - 2.0 * pad * self.z, r.h)
    }
}

pub fn size(st: &State, ctx: Ctx, step: u8) -> (f32, f32) {
    let b = Body::of(st, ctx, Moment::from(step));
    (b.w, b.h)
}
pub fn draw(ui: &mut Ui, step: u8) {
    let m = Moment::from(step);
    let b = Body::of(ui.st, ui.ctx, m);
    let on = On { b, z: b.z };
    ui.out.place.0 = step.into();
    title(ui, &on, m);
    ui.within(("moment", step), |ui| match m {
        Moment::Style => style::draw(ui, &on),
        Moment::Clock => clock::draw(ui, &on),
        Moment::Widgets => widgets::draw(ui, &on),
        Moment::Music => music::draw(ui, &on),
        Moment::Extras => extras::draw(ui, &on),
        Moment::Ready => ready::draw(ui, &on),
        Moment::Install => install::draw(ui, &on),
    });
    feet(ui, &on, m);
}
pub fn title_of(st: &State, m: Moment) -> &'static str {
    match m {
        Moment::Style => tr("Choose your butter."),
        Moment::Clock => tr("Which clock?"),
        Moment::Widgets => tr("What to keep in sight?"),
        Moment::Music => tr("Where is your music?"),
        Moment::Extras => tr("Two more good things."),
        Moment::Ready => tr("Over to you."),
        Moment::Install if st.adrift => tr("Install it on this PC?"),
        Moment::Install => tr("It is installed."),
    }
}
/// How large the pixels of the name are on the page that asks, and where its upper end is on the screen. `foot`: where the panel ends.
pub fn name_at(st: &State, ctx: Ctx, foot: f32) -> (f32, f32) {
    let b = Body::of(st, ctx, Moment::Install);
    (NAME * b.z, foot - b.h + (NAME_Y * b.z).round())
}
fn title(ui: &mut Ui, on: &On, m: Moment) {
    let (says, c, wide) = (title_of(ui.st, m), ui.c, on.b.w - 28.0 * on.z);
    if m == Moment::Install && ui.st.adrift {
        // The name stands where the title does, and the question under it.
        let k = NAME * on.z;
        let (w, h) = logo::word_size(k, ui.p.scale);
        let r = rect(((on.b.w - w) / 2.0).round(), (NAME_Y * on.z).round(), w, h);
        ui.part("name", r, |ui| {
            logo::word(ui.p, r, k, c.text);
        });
        let q = rect((on.b.w - wide) / 2.0, r.bottom() + 9.0 * on.z, wide, 22.0 * on.z);
        return ui.part(("below", says), q, |ui| on.middle(ui, says, q, (15.0, 500), c.text));
    }
    let r = Rect { x: (on.b.w - wide) / 2.0, w: wide, ..on.at(0.0, 17.0, 0.0, 30.0) };
    ui.part(("title", m as u8), r, |ui| on.middle(ui, says, r, (23.0, 600), c.text));
}

/// Where one is, the way on, the way back, and the way out.
fn feet(ui: &mut Ui, on: &On, m: Moment) {
    let (st, z, c) = (ui.st, on.z, ui.c);
    let foot = on.at(0.0, -51.0, 0.0, 38.0);
    // The block stands there where the bar is at the top.
    let left = if st.cfg.bar.edge == Edge::Top && m != Moment::Install { 70.0 } else { 14.0 } * z;
    let skip = tr("Skip");
    let w = (ui.p.measure(skip, 14.0 * z, 400) + 24.0 * z).ceil();
    let r = rect((left - 2.0 * z).round(), foot.y, w, foot.h);
    ui.part("skip", r, |ui| ui.center(skip, r, 14.0 * z, 400, c.dim));
    ui.spot(r, skip, 11.0 * z, Act::Tour(Go::Skip));
    let y = on.at(0.0, -35.0, 0.0, 0.0).y;
    let mut x = r.right() + 8.0 * z;
    for (n, d) in Moment::asked(st.who()).enumerate() {
        let here = d == m;
        let q = rect(x.round(), y, if here { 15.0 * z } else { 5.0 * z }.round(), (5.0 * z).round());
        ui.plate(("dot", d as u8), q, 0.5, if here { c.text } else { c.text.alpha(0.28) });
        let s = ui.spot(q.inset(-2.5 * z, -12.0 * z), &tr("Step {}").replace("{}", &(n + 1).to_string()), 0.0, Act::Tour(Go::To(d)));
        (s.glow, s.role) = (None, Role::Radio(here));
        x += q.w + 5.0 * z;
    }

    let asks = m == Moment::Install && st.adrift;
    let (label, act) = match m {
        _ if asks && st.installing => (tr("One moment"), Act::None),
        _ if asks => (tr("Install"), Act::Tour(Go::Install)),
        Moment::Ready => (tr("Let’s go"), Act::Tour(Go::Next)),
        _ => (tr("Continue"), Act::Tour(Go::Next)),
    };
    let w = (ui.p.measure(label, 14.0 * z, 600) + 40.0 * z).ceil();
    let r = rect((on.b.w - 14.0 * z - w).round(), foot.y, w, foot.h);
    ui.plate("go", r, 11.0 * z, c.primary);
    ui.part(("go", label), r, |ui| ui.center(label, r, 14.0 * z, 600, c.on_primary));
    ui.spot(r, label, 11.0 * z, act);
    if asks {
        let label = tr("Just try it");
        let w = (ui.p.measure(label, 14.0 * z, 600) + 26.0 * z).ceil();
        let q = rect((r.x - 5.0 * z - w).round(), r.y, w, r.h);
        ui.part("try", q, |ui| ui.center(label, q, 14.0 * z, 600, c.text));
        ui.spot(q, label, 11.0 * z, Act::Tour(Go::Next));
    } else if m.back(st.who()).is_some() {
        let q = rect((r.x - 5.0 * z).round() - r.h, r.y, r.h, r.h);
        ui.part("back", q, |ui| ui.p.icon(g::LEFT, q, 15.0 * z, c.text));
        ui.spot(q, tr("Back"), 11.0 * z, Act::Tour(Go::Back));
    }
}

/// What a widget is shown by, in the middle of `r`.
pub fn sign(ui: &mut Ui, i: Island, r: Rect, size: f32, color: Color) {
    ui.p.icon(super::menu::island_glyph(i), r, size, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_widest_and_the_tallest_step_fit_on_every_screen_with_the_block_on_them() {
        let mut st = crate::ui::tests::state();
        st.tour = Some(Tour { more: true, source: Some(0), ..Default::default() });
        for (w, h) in [(1366.0, 768.0), (1280.0, 720.0), (1024.0, 600.0), (1920.0, 1080.0), (2560.0, 1440.0), (3440.0, 1440.0), (960.0, 540.0), (911.0, 512.0), (683.0, 400.0)] {
            let ctx = Ctx { w, ..crate::ui::tests::screen(h) };
            for m in Moment::ALL {
                let b = Body::of(&st, ctx, m);
                assert!(b.w + 2.0 * ASIDE <= w && b.h + BAR <= h - 30.0 && b.w % 2.0 == 0.0, "{w}: {m:?} {b:?}");
                assert!(w < 1000.0 || b.z == 1.0, "{w}: {m:?} is smaller than it has to be");
            }
            // The names of the themes stay clear of the way on.
            let b = Body::of(&st, ctx, Moment::Style);
            assert!(b.theme(8).right() < b.w && b.theme(0).x > 0.0 && b.theme(0).bottom() < b.at(0.0, -51.0, 1.0, 1.0).y);
        }
    }
    #[test]
    fn places_count_from_the_top_or_from_the_bar() {
        let b = Body { z: 1.0, w: 600.0, h: 200.0 };
        assert_eq!((b.at(-10.0, 17.0, 20.0, 30.0), b.at(0.0, -51.0, 5.0, 38.0)), (rect(290.0, 17.0, 20.0, 30.0), rect(300.0, 149.0, 5.0, 38.0)));
    }
}
