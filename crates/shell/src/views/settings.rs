//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use crate::block::Tile;
use crate::chat::{Chatting, WAYS};
use crate::dictation::Speak;
use crate::logo;
use crate::report::Reporting;
use crate::services::{self, Mark};
use crate::state::*;
use crate::toolbox::Tool;
use crate::ui::*;
use smooth_core::accounts::Gate;
use smooth_core::chat::Maker;
use smooth_core::config::*;
use smooth_core::date::minutes;
use smooth_core::i18n::{plural, tr};
use smooth_core::release::Version;
use smooth_core::screens::Reach;
use smooth_core::usage::seats;
use smooth_core::zones::Zone;
use smooth_core::{rect, Rect};
use smooth_platform::chat::Way;
use smooth_platform::package::{self, Starts};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 680.0;
/// The window can be made as small as this.
pub const LEAST: (f32, f32) = (800.0, 460.0);
/// How high the part is that the window can be held by, as far as there are no buttons.
pub const TITLE: f32 = 58.0;
/// Longer lines are hard to follow from one end to the other.
const WIDEST: f32 = 860.0;
const NAV: f32 = 216.0;
pub(super) const ROW_PAD: f32 = 16.0;
pub(super) const ROW_RADIUS: f32 = CARD;
/// How high a row is, with one line of words and with two.
const ROW_LOW: f32 = 48.0;
pub(super) const ROW_HIGH: f32 = 60.0;
/// Pages that belong together stand together.
const GROUPS: [Page; 3] = [Page::Alerts, Page::Chat, Page::About];
const BETWEEN: f32 = 12.0;
/// How high everything is that stands on the right of a row.
const CONTROL: f32 = 32.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Home => (g::CLOCK, tr("Clock panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Mail => (g::MAIL, tr("Mail")),
        Page::Music => (g::MUSIC, tr("Music and sound")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Chat => (g::CHAT, tr("Assistants")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
        Page::Crop => (g::PICTURE, tr("At the top of Start")),
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    if p == Page::Crop {
        return super::crop::draw(ui);
    }
    let c = ui.c;
    // The pages lie below each other, and so do the steps of a guide.
    let step = match p {
        Page::Music => super::connect::depth(ui.st),
        // Its other rows are above it.
        Page::Bar => super::company::depth(ui.st),
        Page::About => ui.st.report.is_some() as i32,
        _ => 0,
    };
    ui.out.place.1 = p as i32 * 100 + step;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    logo::icon(ui.p, top.cut_left(26.0).center(24.0, 24.0));
    top.cut_left(9.0);
    logo::word(ui.p, top, 1.0, c.text);
    nav.cut_top(6.0);
    // All of them can be seen in a low window, too.
    let high = ((nav.h - BETWEEN * GROUPS.len() as f32) / Page::ALL.len() as f32).min(38.0);
    let all = nav;
    for x in Page::ALL {
        if GROUPS.contains(&x) {
            nav.cut_top(BETWEEN);
        }
        let r = nav.cut_top(high).inset(0.0, 1.5);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            ui.light("here", all, r, CARD, c.track);
        }
        ui.spot(r, name, CARD, Act::Open(What::Settings(x))).role = Role::Radio(on);
        ui.part(("page", gl), r, |ui| {
            let mut q = r.inset(11.0, 0.0);
            ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.chosen } else { c.dim });
            q.cut_left(11.0);
            ui.text(name, q, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
            if x == Page::About && ui.st.update.newer().is_some() {
                ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
            }
        });
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.icon_button(head.cut_right(38.0).center(32.0, 32.0), g::MINIMIZE, tr("Minimize"), Act::Minimize);
    a = a.center(a.w.min(WIDEST), a.h);
    head.cut_left(a.x - head.x);
    ui.part("title", head, |ui| ui.text(page(p).1, head, 20.0, 600, c.text));
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true, groups: Groups::default(), of: None };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    // A row of the same name on another page is another row.
    ui.enter(page(p).0);
    // Once without painting: a card lies under its rows, so it has to know how many there will be.
    let mut l = List { ui, a: rect(a.x, a.y, a.w, 1e5), dry: true, groups: Groups::default(), of: None };
    rows(&mut l, p);
    let groups = Groups { high: l.groups.high, ..Default::default() };
    rows(&mut List { ui, a, dry: false, groups, of: None }, p);
}

/// Rows right below each other share one card. Anything between them, even a gap, ends it.
#[derive(Default)]
pub(super) struct Groups {
    /// How high each card is, from the first pass.
    high: Vec<f32>,
    /// How many there have been, and where the last one ends so far.
    count: usize,
    end: Option<f32>,
    /// The heading above, and how many cards there are under it. That is what a card is known by when others come and go.
    pub(super) under: (String, usize),
    /// The mark the next row begins with.
    mark: Option<Mark>,
    /// What was written as text, for those who cannot see it.
    pub(super) said: Vec<String>,
}

pub(super) struct List<'u, 'a, 'p> {
    pub(super) ui: &'u mut Ui<'a, 'p>,
    pub(super) a: Rect,
    pub(super) dry: bool,
    pub(super) groups: Groups,
    /// Whose mark the next row gets.
    pub(super) of: Option<String>,
}

/// All that can be unfolded, by name.
pub const FOLDS: [&str; 16] = ["trumpet", "without", "hide", "chat", "admin", "limits", "here", "online", "ways", "legal", "mail", "rights", "safe", "step", "free", "why"];
/// How high something folded away is, on a card and among the lines of a step.
const FOLD: f32 = 42.0;
const FOLD_IN: f32 = 32.0;
/// A mark in front of a row, and what it takes with the gap behind it.
const MARK: f32 = 20.0;
const MARK_ROOM: f32 = MARK + 14.0;

/// What lights up of a row under the pointer: a little inside of the card, so it fits between the lines and the corners.
const LIT: f32 = 4.0;
fn lit(r: Rect) -> Rect {
    r.inset(LIT, LIT)
}
fn control(row: Rect, w: f32) -> Rect {
    rect(row.right() - w, row.cy() - CONTROL / 2.0, w, CONTROL)
}

type Pick<'x> = (&'x str, bool, Change);

/// The switch for a widget outside the page of the bar: it is on if any screen shows it, and then off on all of them. Put
/// there, it is on the main screen and on those that are like it.
pub fn on_the_bar(st: &State, i: Island) -> (bool, Act) {
    let (on, plugs) = (st.anywhere(i), st.plugs.clone());
    (on, Act::Set(Rc::new(move |c| if on { c.bar.arrange(&plugs, 0, Reach::Everywhere, |r| r.take_off(i)) } else { c.bar.add(i) })))
}
impl List<'_, '_, '_> {
    pub(super) fn section(&mut self, s: &str) {
        self.a.cut_top(14.0);
        let r = self.a.cut_top(28.0);
        self.groups.under = (s.into(), 0);
        if !self.dry {
            self.ui.part(("section", s), r, |ui| ui.text(s, r, 12.5, 600, ui.c.dim));
        }
    }
    /// Room for a row on the card it shares with those around it.
    pub(super) fn slot(&mut self, key: &str, h: f32) -> Option<Rect> {
        let r = self.a.cut_top(h);
        let g = &mut self.groups;
        let first = g.end.is_none_or(|e| (e - r.y).abs() > 0.5);
        g.end = Some(r.bottom());
        if first {
            g.count += 1;
            g.under.1 += 1;
        }
        if self.dry {
            if first {
                g.high.push(0.0);
            }
            *g.high.last_mut().unwrap() += h;
            return None;
        }
        let c = self.ui.c;
        if first {
            let all = g.high.get(g.count - 1).copied().unwrap_or(h);
            let name = ("rows", g.under.0.clone(), g.under.1);
            self.ui.row_card(name, rect(r.x, r.y, r.w, all), ROW_RADIUS, c.card);
        } else {
            let line = rect(r.x + ROW_PAD, r.y, r.w - 2.0 * ROW_PAD, 1.0);
            self.ui.part(("line", key), line, |ui| ui.p.fill(line, 0.0, c.line));
        }
        Some(r)
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let (mark, of) = (self.groups.mark.take(), self.of.take());
        let r = self.slot(title, if sub.is_empty() { ROW_LOW } else { ROW_HIGH })?;
        let c = self.ui.c;
        let mut q = r.inset(ROW_PAD, 0.0);
        let mut w = q.w - ctl - 14.0;
        // Some signs and letters begin a hair before their place.
        self.ui.part(("row", title), rect(q.x - 1.0, q.y, w + 1.0, q.h), |ui| {
            if mark.is_some() || of.is_some() {
                let at = q.cut_left(MARK);
                q.cut_left(MARK_ROOM - MARK);
                w -= MARK_ROOM;
                match (mark, of) {
                    (Some(m), _) => services::draw(ui, m, at.center(MARK, MARK)),
                    (_, Some(m)) => crate::marks::draw(ui, &m, at.center(22.0, 22.0), 1.0),
                    _ => {}
                }
            }
            if sub.is_empty() {
                ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
            } else {
                ui.text(title, rect(q.x, q.y + 10.0, w, 20.0), 13.5, 400, c.text);
                ui.text(sub, rect(q.x, q.y + 30.0, w, 18.0), 12.0, 400, c.dim);
            }
        });
        Some(r)
    }
    pub(super) fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    pub(super) fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(lit(r), ROW_PAD - LIT, ROW_RADIUS - LIT, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    pub(super) fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        // Each as wide as its word, and narrower only if they would leave no room for the title.
        let most = (self.a.w - 2.0 * ROW_PAD) * 0.66;
        let wide: Vec<f32> = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600).ceil() + 22.0).collect();
        let sum = wide.iter().sum::<f32>() + 2.0 * (items.len() as f32 - 1.0);
        let w = sum.min(most);
        // Where a word would be cut (22 of a cell are air, 8 have to stay), they stand under the title instead.
        if sub.is_empty() && wide.iter().any(|c| c * w / sum < c - 14.0) {
            return self.choose_below(title, &wide, items);
        }
        let Some(q) = self.row(title, sub, w) else { return };
        let r = control(q, w).inset(0.0, 1.0);
        let mut x = r.x;
        let mut cells = vec![];
        for c in &wide {
            cells.push(rect(x, r.y, c * w / sum, r.h));
            x += (c + 2.0) * w / sum;
        }
        let from = self.ui.out.spots.len();
        self.ui.within(title, |ui| ui.choices(r, &cells, items));
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// The title, and under it the choices in as many lines as they need. The first begins where the title does.
    fn choose_below(&mut self, title: &str, wide: &[f32], items: &[(String, bool, Act)]) {
        const LINE: f32 = 32.0;
        let room = self.a.w - 2.0 * ROW_PAD + 2.0 * LIT;
        let (mut x, mut y) = (0.0, 0.0);
        let mut cells: Vec<Rect> = vec![];
        for w in wide {
            if x > 0.0 && x + w > room {
                (x, y) = (0.0, y + LINE + 2.0);
            }
            cells.push(rect(x, y, *w, LINE));
            x += w + 2.0;
        }
        let high = y + LINE;
        let Some(r) = self.slot(title, ROW_LOW + high + 8.0) else { return };
        let c = self.ui.c;
        let mut q = r.inset(ROW_PAD, 0.0);
        let head = q.cut_top(ROW_LOW);
        self.ui.part(("row", title), rect(head.x - 1.0, head.y, head.w + 1.0, head.h), |ui| ui.text(title, head, 13.5, 400, c.text));
        let all = rect(q.x - LIT, q.y, room, high);
        let cells: Vec<Rect> = cells.iter().map(|c| c.offset(all.x, all.y)).collect();
        let from = self.ui.out.spots.len();
        self.ui.within(title, |ui| ui.choices(all, &cells, items));
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A widget of the bar: whether it is there, where, and how wide. What is not on the bar has only its switch.
    fn widget(&mut self, i: Island) {
        let (st, row) = (self.ui.st, self.ui.st.row_on(self.ui.st.on_desk()));
        let (name, at) = (island_name(i), row.order.iter().position(|o| *o == i));
        let (count, sizes, now) = (row.order.len(), st.cfg.widths(i), row.width(i));
        // So much stands at the right of it, and the rest is for its name.
        let controls = if at.is_none() {
            60.0
        } else if sizes.len() > 1 {
            440.0
        } else {
            210.0
        };
        let Some(card) = self.card(name, "", controls) else { return };
        let scope = self.ui.enter(name);
        self.widget_controls(i, card, (name, at, count, sizes, now));
        self.ui.leave(scope);
    }
    #[allow(clippy::type_complexity)]
    fn widget_controls(&mut self, i: Island, card: Rect, (name, at, count, sizes, now): (&'static str, Option<usize>, usize, &'static [Width], Width)) {
        const SWITCH: f32 = 42.0;
        const SEGMENT: f32 = 78.0;
        let ui = &mut *self.ui;
        let (c, st) = (ui.c, ui.st);
        let desk = st.on_desk();
        // On the screen this page is about.
        let does = |f: RowChange| -> Act {
            let plugs = st.plugs.clone();
            Act::Set(Rc::new(move |c| c.bar.arrange(&plugs, desk, Reach::Here, |r| f(r))))
        };
        let mut q = card.inset(ROW_PAD, 0.0);
        // Its spot comes first and the rows never change places, so the keyboard stays where it is.
        let end = q.cut_right(SWITCH);
        if st.keeps(desk, i) {
            let r = end.inset(-20.0, 0.0).offset(-20.0, 0.0);
            ui.part("always", r, |ui| ui.right(tr("Always"), r, 12.5, 400, c.faint));
        } else {
            let r = rect(end.x - 8.0, card.y, end.w + 8.0 + ROW_PAD, card.h);
            ui.toggle(r.inset(0.0, LIT), ROW_PAD, ROW_RADIUS - LIT, at.is_some(), name, does(Rc::new(move |r| if r.has(i) { r.take_off(i) } else { r.add(i) })));
        }
        q.cut_right(12.0);
        let Some(at) = at else { return };
        let place = format!("{name}, {} / {count}", at + 1);
        let bar = st.row_on(desk);
        let mut arrows = q.cut_right(110.0).center(110.0, 30.0);
        ui.begin("place", arrows);
        for (r, glyph, label, right, able) in
            [(arrows.cut_left(26.0), g::LEFT, tr("Move left"), false, bar.can_shift(i, false)), (arrows.cut_right(26.0), g::RIGHT, tr("Move right"), true, bar.can_shift(i, true))]
        {
            ui.p.icon(glyph, r, 12.0, if able { c.dim } else { c.faint.alpha(c.faint.a * 0.5) });
            let s = ui.spot(r, label, 10.0, does(Rc::new(move |r| r.shift(i, right))));
            s.detail = place.clone();
            if !able {
                (s.off, s.glow) = (true, None);
            }
        }
        // Between them: at the left of the screen, in the middle or at the right.
        for (z, r) in Zone::ALL.into_iter().zip(arrows.columns(3, 0.0)) {
            let on = bar.zone(i) == z;
            ui.p.fill(r.center(14.0, 5.0), 2.5, if on { c.chosen } else { c.faint.alpha(c.faint.a * 0.45) });
            let label = zone_name(z);
            let s = ui.spot(r, label, 8.0, does(Rc::new(move |r| r.stand(i, z))));
            (s.role, s.detail, s.tip) = (Role::Radio(on), name.into(), Some(label.into()));
        }
        ui.end();
        // What is right of it: one with it, or on its own.
        let (one, next) = (bar.linked(i), bar.neighbour(i, true));
        let r = q.cut_right(32.0).center(28.0, 30.0);
        if let Some(other) = one.or(next) {
            let label = if one.is_some() { tr("Separate from {}") } else { tr("Join with {}") }.replace("{}", island_name(other));
            ui.part("link", r, |ui| {
                if one.is_some() {
                    ui.p.fill(r, 10.0, c.accent.alpha(0.18));
                }
                ui.p.icon(g::LINK, r, 13.0, if one.is_some() { c.accent } else { c.dim });
                let s = ui.spot(r, &label, 10.0, does(Rc::new(move |r| if r.linked(i).is_some() { r.part(i) } else { r.link(i) })));
                (s.detail, s.tip) = (name.into(), Some(label.clone()));
            });
        }
        q.cut_right(4.0);
        if sizes.len() > 1 {
            let w = SEGMENT * sizes.len() as f32;
            // In one column, whether or not there are three of them.
            let r = q.cut_right(SEGMENT * 3.0).center(SEGMENT * 3.0, CONTROL);
            let v: Vec<_> = sizes.iter().copied().map(|s| (width_name(s).to_string(), s == now, does(Rc::new(move |r| r.size(i, s))))).collect();
            let from = ui.out.spots.len();
            let r = rect(r.right() - w, r.y + 1.0, w, r.h - 2.0);
            ui.choices(r, &r.columns(v.len(), 2.0), &v);
            ui.out.spots[from..].iter_mut().for_each(|s| s.detail = name.into());
        }
    }
    /// A line that only says how something is.
    pub(super) fn says(&mut self, title: &str, sub: &str) {
        self.row(title, sub, 0.0);
    }
    pub(super) fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            let detail = [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
            self.ui.within(title, |ui| ui.button(control(q, w), None, label, Kind::Normal, act).detail = detail);
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(control(q, w), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    /// The next row is about this service.
    fn mark(&mut self, m: Mark) -> &mut Self {
        self.groups.mark = Some(m);
        self
    }
    /// How high `f` gets in this width, and what it says.
    pub(super) fn trial(&mut self, w: f32, f: impl Fn(&mut List)) -> (f32, Vec<String>) {
        let mut l = List { ui: self.ui, a: rect(0.0, 0.0, w, 1e5), dry: true, groups: Groups::default(), of: None };
        f(&mut l);
        (1e5 - l.a.h, l.groups.said)
    }
    /// What only some want to know, or only once: a quiet row that opens in its place. Nothing else in the settings is
    /// longer than a line, so this is where every fact goes that does not fit there. `key`: its name in `State::unfolded`.
    pub(super) fn more(&mut self, key: &'static str, title: &str, f: impl Fn(&mut List)) {
        let open = self.ui.st.unfolded.contains(&key);
        let (h, said) = if open { self.trial(self.a.w - 2.0 * ROW_PAD, &f) } else { Default::default() };
        let Some(r) = self.slot(key, FOLD + if open { h + 14.0 } else { 0.0 }) else { return };
        self.fold(key, title, rect(r.x, r.y, r.w, FOLD), said, open);
        self.unfolded(key, r, rect(r.x + ROW_PAD, r.y + FOLD, r.w - 2.0 * ROW_PAD, h), open, f);
    }
    /// The same among the lines of a card that is about something else, such as a step of a guide.
    pub(super) fn aside(&mut self, key: &'static str, title: &str, f: impl Fn(&mut List)) {
        let open = self.ui.st.unfolded.contains(&key);
        let (h, said) = if open { self.trial(self.a.w, &f) } else { Default::default() };
        let r = self.a.cut_top(FOLD_IN + if open { h + 10.0 } else { 0.0 });
        if self.dry {
            return;
        }
        self.fold(key, title, rect(r.x - ROW_PAD, r.y - LIT, r.w + 2.0 * ROW_PAD, FOLD_IN + 2.0 * LIT), said, open);
        self.unfolded(key, r, rect(r.x, r.y + FOLD_IN + 4.0, r.w, h), open, f);
    }
    /// The row itself. Its name is painted last, because what opens under it belongs to it.
    fn fold(&mut self, key: &'static str, title: &str, r: Rect, said: Vec<String>, open: bool) {
        let about = self.groups.under.0.clone();
        let ui = &mut *self.ui;
        let s = ui.spot(lit(r), title, ROW_RADIUS - LIT, Act::Unfold(key));
        (s.role, s.detail, s.help) = (Role::Fold(open), about, said.join(" "));
        let mut q = r.inset(ROW_PAD, 0.0);
        let sign = q.cut_right(16.0);
        ui.part(("chevron", key), sign, |ui| ui.p.icon(if open { g::UP } else { g::DOWN }, sign, 11.0, ui.c.dim));
        ui.part(("fold", key), q, |ui| ui.text(title, q, 13.0, 400, ui.c.dim));
    }
    fn unfolded(&mut self, key: &'static str, all: Rect, a: Rect, open: bool, f: impl Fn(&mut List)) {
        if !open {
            return;
        }
        if self.ui.st.unfolded.last() == Some(&key) {
            self.ui.out.opened = Some(all);
        }
        let scope = self.ui.unfold(key);
        f(&mut List { ui: self.ui, a, dry: false, groups: Groups::default(), of: None });
        self.ui.leave(scope);
    }
    /// One of the things that are unfolded: as many lines as it takes, with a sign or a mark that tells it from the others.
    pub(super) fn fact(&mut self, m: Mark, s: &str) {
        let c = self.ui.c;
        let h = self.ui.p.height(s, 12.5, 400, self.a.w - MARK_ROOM).ceil();
        self.groups.said.push(s.into());
        let r = self.a.cut_top(h);
        self.a.cut_top(10.0);
        if !self.dry {
            self.ui.part(("fact", s), r, |ui| {
                services::draw(ui, m, rect(r.x, r.y + 0.5, MARK, 16.0).center(16.0, 16.0));
                ui.para(s, rect(r.x + MARK_ROOM, r.y, r.w - MARK_ROOM, r.h), 12.5, c.dim);
            });
        }
    }
    /// The apps that are open, and those that were left out: which of them may be written down?
    fn remembered(&mut self) {
        const HIGH: f32 = 38.0;
        let (st, w) = (self.ui.st, self.a.w);
        let mut all: Vec<&String> = st.cfg.resume.without.iter().chain(st.tasks.iter().filter(|t| !t.windows.is_empty()).map(|t| &t.id)).filter(|id| *id != SETTINGS).collect();
        all.sort_by_key(|id| st.app_name(id).to_lowercase());
        all.dedup();
        for id in all {
            let (r, name) = (self.a.cut_top(HIGH), st.app_name(id));
            if self.dry {
                continue;
            }
            let (ui, on, k) = (&mut *self.ui, !st.cfg.resume.without.contains(id), id.clone());
            ui.part(("app", id), rect(r.x, r.y, w - 60.0, r.h), |ui| {
                let mut q = r;
                ui.picture(&IconRef::App(id.clone()), q.cut_left(MARK).center(MARK, MARK));
                q.cut_left(MARK_ROOM - MARK);
                ui.text(&name, rect(q.x, q.y, q.w - 60.0, q.h), 13.0, 400, ui.c.text);
            });
            let change: Change = Rc::new(move |c| if c.resume.without.contains(&k) { c.resume.without.retain(|x| *x != k) } else { c.resume.without.push(k.clone()) });
            ui.toggle(r.inset(-8.0, 1.0), 8.0, 10.0, on, &name, Act::Set(change));
        }
        self.a.cut_top(6.0);
    }
    /// A service that is asked for something: which, for what, and whether it is at the moment. It leads to where that is set.
    fn service(&mut self, m: Mark, name: &str, what: &str, state: (&str, bool), to: Page) {
        const LOW: f32 = 44.0;
        const NAME: f32 = 138.0;
        let Some(r) = self.slot(name, LOW) else { return };
        let ui = &mut *self.ui;
        let c = ui.c;
        ui.spot(lit(r), name, ROW_RADIUS - LIT, Act::Open(What::Settings(to))).detail = format!("{what}, {}", state.0);
        let mut q = r.inset(ROW_PAD, 0.0);
        ui.part(("service", name), q, |ui| {
            ui.p.icon(g::RIGHT, q.cut_right(12.0), 10.0, c.faint);
            q.cut_right(12.0);
            services::draw(ui, m, q.cut_left(MARK).center(MARK, MARK));
            q.cut_left(MARK_ROOM - MARK);
            let w = ui.p.measure(state.0, 12.5, 400).ceil() + 1.0;
            ui.right(state.0, q.cut_right(w), 12.5, 400, if state.1 { c.text } else { c.dim });
            let dot = q.cut_right(15.0);
            ui.p.circle(dot.x + 5.0, dot.cy() + 0.5, 3.5, if state.1 { c.good } else { c.track });
            ui.text(name, q.cut_left(NAME), 13.5, 400, c.text);
            ui.text(what, q, 12.5, 400, c.dim);
        });
    }
    /// What can be typed into Start: a few examples to look at, or to click on.
    fn examples(&mut self) {
        let timer = if smooth_core::i18n::language_code() == "fr" { "minuteur 10" } else { "timer 10" };
        let all: [(Mark, &'static str, &str); 6] = [
            (Mark::Sign(g::CALC), "12*34", tr("Calculate")),
            (Mark::Youtube, "yt ", "YouTube"),
            (Mark::Sign(g::TIMER), timer, tr("Timer")),
            (Mark::Github, "gh ", "GitHub"),
            (Mark::GoogleMaps, "maps ", "Google Maps"),
            (Mark::Wikipedia, "wiki ", if smooth_core::i18n::language_code() == "fr" { "Wikipédia" } else { "Wikipedia" }),
        ];
        for pair in all.chunks(2) {
            let Some(r) = self.slot(pair[0].1, ROW_LOW) else { continue };
            let ui = &mut *self.ui;
            let c = ui.c;
            for ((m, words, name), cell) in pair.iter().zip(r.columns(2, 0.0)) {
                ui.spot(lit(cell), name, ROW_RADIUS - LIT, Act::Try(words)).detail = words.trim().into();
                let mut q = cell.inset(ROW_PAD, 0.0);
                ui.part(("example", name), q, |ui| {
                    services::draw(ui, *m, q.cut_left(MARK).center(MARK, MARK));
                    q.cut_left(MARK_ROOM - MARK);
                    // Something goes after it.
                    let key = if words.ends_with(' ') { format!("{words}…") } else { words.to_string() };
                    let w = ui.p.measure(&key, 12.5, 600).ceil() + 20.0;
                    let cap = q.cut_right(w).center(w, 26.0);
                    ui.p.fill(cap, 8.0, c.track);
                    ui.center(&key, cap, 12.5, 600, c.dim);
                    ui.text(name, q, 13.5, 400, c.text);
                });
            }
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock"),
        Island::System => tr("Network, sound, battery"),
        Island::Start => tr("Start"),
        Island::Tray => tr("Tray icons"),
        Island::Music => tr("Music"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Discord => "Discord",
        Island::Spaces => tr("Workspaces"),
        Island::Mail => tr("Mail"),
        Island::Trumpet => smooth_core::trumpet::NAME,
        Island::ShowDesktop => tr("Show desktop"),
        Island::Chat => tr("Assistants"),
        Island::Keyboard => tr("Keyboard language"),
        Island::Clips => tr("Clipboard"),
        Island::Toolbox => tr("Tools"),
        Island::Tools => tr("Arrange widgets"),
        Island::Parcel => tr("Finished downloads"),
    }
}
pub fn width_name(w: Width) -> &'static str {
    match w {
        Width::Compact => tr("Compact"),
        Width::Normal => tr("Normal"),
        Width::Wide => tr("Wide"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            // One that is not offered, from the file of another version, counts for nothing.
            let now = smooth_core::i18n::offered().map(|l| l.code).find(|c| *c == cfg.general.language).unwrap_or(smooth_core::i18n::AUTO);
            let language = |code: &str, name: &str| {
                let to = code.to_string();
                (name.to_string(), now == code, Act::Set(Rc::new(move |c: &mut Config| c.general.language = to.clone()) as Change))
            };
            let mut all = vec![language(smooth_core::i18n::AUTO, tr("Automatic"))];
            all.extend(smooth_core::i18n::offered().map(|l| language(l.code, l.name())));
            l.choose(tr("Language"), "", &all);
            l.field(tr("Your first name"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(
                tr("Size"),
                if st.look.text > 1.0 { tr("The text size of Windows counts as well") } else { "" },
                picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger),
            );
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.toggle(tr("Small tips"), tr("A useful gesture, at the right moment"), cfg.general.tips, |c| c.general.tips ^= true);
            l.section("Windows");
            if st.loose {
                let label = if st.installing { tr("One moment") } else { tr("Install") };
                l.button(tr("Install ButterSmooth"), tr("It joins your programs. Delete the download after a restart"), label, Act::Install);
            }
            match st.starts {
                Some(Starts::Forbidden) => l.button(tr("Start with Windows"), tr("Switched off in Windows, so only there it can be switched on again"), tr("Open"), Act::Url(package::STARTUP.into())),
                Some(Starts::Decided(on)) => l.says(tr("Start with Windows"), if on { tr("On, and your organisation decides about it") } else { tr("Off, and your organisation decides about it") }),
                // One that 0.1.0 has switched on can still be switched off.
                _ if st.adrift && !st.autostart => l.says(tr("Start with Windows"), tr("Once ButterSmooth is installed")),
                _ => l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart)),
            }
            if st.neighbour {
                l.button(tr("The other version is still installed"), tr("You no longer need it. Remove the ButterSmooth that is not from the Store"), tr("Open"), Act::Url(package::INSTALLED.into()));
            }
            l.toggle(tr("Replace the taskbar"), tr("It is hidden as long as ButterSmooth is open"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Hide the bar during games"), "", cfg.games.step_aside, |c| c.games.step_aside ^= true);
            // Only what it does without a game either.
            let (win, tab) = (cfg.general.win_key, cfg.general.alt_tab == AltTab::Bar);
            if cfg.games.step_aside && (win || tab) {
                l.more("games", tr("What keeps working"), |l| {
                    if win {
                        l.fact(Mark::Sign(g::KEYBOARD), tr("The Windows key still opens Start."));
                    }
                    if tab {
                        l.fact(Mark::Sign(g::WINDOW), tr("Alt+Tab still shows your windows."));
                    }
                });
            }
            l.section(tr("Dictation"));
            l.says(tr("Dictate"), tr("You can speak instead of typing. Click Dictate in the toolbox on the bar."));
            let now = &cfg.dictation.language;
            let speaks = |code: &'static str, name: &str| (name.to_string(), now == code, Act::Set(Rc::new(move |c: &mut Config| c.dictation.language = code.into()) as Change));
            let mut all = vec![speaks("", tr("Automatic"))];
            all.extend(smooth_core::dictation::LANGS.iter().map(|l| speaks(l.0, l.1)));
            l.choose(tr("Language you speak"), "", &all);
            if st.voice.takes > 0 {
                let much = tr("{} MB on this PC").replace("{}", &(st.voice.takes / 1_000_000).max(1).to_string());
                l.button(tr("Files for dictation"), &much, tr("Delete"), Act::Speak(Speak::Delete));
            }
            l.section(tr("After a restart"));
            l.toggle(tr("Remember what is open"), tr("The bar then offers to open it again. Nothing leaves this PC"), cfg.resume.on, |c| c.resume.on ^= true);
            if cfg.resume.on {
                l.more("without", tr("Choose which apps are remembered"), |l| l.remembered());
            }
        }
        Page::Look => {
            super::themes::gallery(l);
            l.section(tr("Bar and panels"));
            l.pick(tr("Light or dark"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("“Wallpaper” uses the least battery"),
                picks!(cfg.look.glass, look.glass; tr("Transparent") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if !st.may_shine() {
                l.says(tr("Transparency is off right now"), tr("Because of Windows, battery saver or a remote connection"));
            } else if let Some(q) = l.row(tr("Transparency"), tr("Text stays readable on any wallpaper"), 220.0) {
                let r = control(q, 220.0);
                l.ui.line_slider(r.inset(0.0, 2.0), cfg.look.clearness(), tr("Transparency"), Slide::Tint);
            }
            if st.may_shine() && cfg.look.glass != Glass::Solid && cfg.bar.dock() {
                l.toggle(tr("Keep the bar solid"), "", !cfg.look.bar_clear, |c| c.look.bar_clear ^= true);
            }
            l.pick(tr("Shadow"), "", picks!(cfg.look.shadow, look.shadow; tr("None") => Shadow::None, tr("Soft") => Shadow::Soft, tr("Normal") => Shadow::Normal));
            accent(l);
            super::layouts::choose(l);
            super::tiles::choose(l);
            if cfg.look.altered() {
                l.button(tr("You have changed this theme"), "", tr("Back to the original"), Act::Set(Rc::new(|c| c.look.restore())));
            }
            l.field(tr("Typeface"), tr("Leave it empty to use the one of Windows"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour the music like the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.button(
                    tr("Animations are off in Windows"),
                    tr("That is why ButterSmooth shows none either"),
                    tr("Open the Windows settings"),
                    Act::Url("ms-settings:easeofaccess-visualeffects".into()),
                );
            }
        }
        Page::Bar if st.company.guide.is_some() => super::company::guide(l),
        Page::Bar => {
            // With more than one of them it begins with the choice whose bar this is about.
            let many = st.plugs.len() > 1;
            if many {
                super::desk::screens(l);
                widgets(l);
            } else {
                preview(l);
            }
            l.section(tr("Position"));
            l.pick(tr("Shape"), "", picks!(cfg.bar.style, bar.style; tr("One bar") => BarStyle::Dock, tr("Several blocks") => BarStyle::Islands));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            if !many {
                super::layouts::choose_groups(l);
                l.toggle(tr("Show on every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            }
            if cfg.bar.all_screens {
                l.pick(
                    tr("Windows shown on each bar"),
                    match cfg.bar.apps_on {
                        AppsOn::Everywhere => tr("Each one shows all your windows"),
                        AppsOn::MainAndOwn => tr("The others show those of their screen"),
                        AppsOn::Own => tr("Each one shows those of its screen"),
                    },
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All of them") => AppsOn::Everywhere, tr("All on the main bar") => AppsOn::MainAndOwn, tr("By screen") => AppsOn::Own),
                );
            }
            if !cfg.bar.dock() {
                l.toggle(tr("Open panels beside the bar"), tr("The icons on the bar then no longer move"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            }
            l.pick(
                tr("Hide the bar"),
                tr("The mouse at the edge of the screen brings it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When a window reaches it") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows stop at the edge of the bar"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                hide => l.more("hide", tr("Learn more"), |l| {
                    if hide == Hide::Covered {
                        l.fact(Mark::Sign(g::WINDOW), tr("The bar hides as long as a window reaches it."));
                    }
                    l.fact(Mark::Sign(g::CLOCK), tr("The clock still comes out for notifications, codes and the volume."));
                }),
            }
            if !many {
                widgets(l);
            }
            if st.anywhere(Island::Disk) {
                l.pick(tr("The disk widget shows"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
            }
            if st.anywhere(Island::Discord) {
                l.toggle(tr("Always keep Discord on the bar"), tr("Otherwise it only shows up during a call"), cfg.bar.discord_stays, |c| c.bar.discord_stays ^= true);
            }
            // Whoever took the widget away can still disconnect.
            if st.anywhere(Island::Discord) || !cfg.bar.discord.is_empty() {
                super::company::row(l);
            }
            if st.anywhere(Island::Music) {
                l.pick(
                    tr("Music, when nothing plays"),
                    &if cfg.music.idle == Idle::Button { tr("One click opens {}").replace("{}", &st.source_name()) } else { String::new() },
                    picks!(cfg.music.idle, music.idle; tr("A button") => Idle::Button, tr("Nothing") => Idle::Nothing),
                );
            }
            if st.anywhere(Island::Music) && st.music.link == smooth_core::music::Link::On {
                l.pick(
                    tr("The Music widget also shows"),
                    if cfg.music.offers == Offers::Playlists { tr("Pin your playlists in the music panel") } else { tr("When it is set to “Wide”") },
                    picks!(cfg.music.offers, music.offers; tr("Next songs") => Offers::Songs, tr("Pinned playlists") => Offers::Playlists),
                );
            }
            l.section(tr("Apps"));
            l.toggle(tr("Volume of an app with the mouse wheel"), tr("Turn the wheel over its icon to make it louder or quieter"), cfg.bar.wheel_volume, |c| c.bar.wheel_volume ^= true);
            l.toggle(tr("Close an app with the mouse wheel"), tr("Clicking its icon with the wheel closes all its windows"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let slider = rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.line_slider(slider, (size - Bar::ICON_SIZE_MIN) / range, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                let r = rect(q.right() - 58.0, q.y, 58.0, q.h);
                l.ui.part("size", r, |ui| {
                    ui.live();
                    ui.right(&format!("{} px", size as u32), r, 12.5, 400, color)
                });
            }
            l.toggle(tr("Magnify icons while pointing"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
            if st.anywhere(Island::Toolbox) {
                toolbox(l);
            }
        }
        Page::Home => {
            l.section(tr("Clock"));
            super::layouts::choose_clock(l);
            l.section(tr("Calendar"));
            l.toggle(tr("To do"), tr("What you want to get done stands in the calendar too"), cfg.home.todo, |c| c.home.todo ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length of a session"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Search => {
            l.section(tr("Start"));
            super::layouts::choose_start(l);
            if cfg.look.start == smooth_core::config::Start::Band {
                super::crop::choose(l);
            }
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.toggle(tr("Show all apps"), tr("Search finds them even when they are hidden"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.button(tr("Pins of the Windows Start"), tr("Adds what is missing here. Windows keeps its own."), tr("Bring over"), Act::Pins(crate::pins::Pin::Import));
            start_button(l);
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Put what you often open first"), tr("ButterSmooth remembers this on this PC only"), cfg.search.habits, |c| c.search.habits ^= true);
            l.toggle(tr("Find files"), tr("ButterSmooth uses the file search of Windows"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Try these in Start"));
            l.examples();
        }
        Page::Crop => {}
        Page::Mail => super::mail::draw(l),
        Page::Music => super::connect::draw(l),
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New notifications wait behind the bell"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            if let Some(on) = st.noted.windows {
                let sub = if on && cfg.alerts.follow_windows { tr("It is on in Windows right now") } else { tr("When it is on there, ButterSmooth stays quiet too") };
                l.toggle(tr("Follow “Do not disturb” of Windows"), sub, cfg.alerts.follow_windows, |c| c.alerts.follow_windows ^= true);
            }
            l.toggle(tr("Show a bell beside the clock"), tr("Only when you have notifications to read"), cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Show notifications beside the clock"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; "4 s" => 4, "6 s" => 6, "10 s" => 10, "20 s" => 20));
            l.toggle(tr("Show the login codes and links you receive"), tr("One click copies the code or opens the link"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            if cfg.alerts.codes {
                l.toggle(tr("Copy codes as soon as they arrive"), tr("What you copied before stays in the clipboard list"), cfg.alerts.copy_codes, |c| c.alerts.copy_codes ^= true);
            }
            l.toggle(tr("Screenshots"), tr("Those you take with Windows open on the screen too, so that you can edit, save or copy them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.toggle(tr("Finished downloads"), tr("They wait at the end of the bar, and you can drag them anywhere"), cfg.alerts.downloads, |c| c.alerts.downloads ^= true);
            if cfg.alerts.downloads {
                let min = |n: u32| format!("{n} {}", tr("min"));
                l.pick(
                    tr("How long they stay"),
                    tr("The files stay in your downloads folder"),
                    picks!(cfg.alerts.downloads_seconds, alerts.downloads_seconds; "10 s" => 10, "30 s" => 30, &min(1) => 60, &min(5) => 300, tr("Until I remove them") => 0),
                );
                l.toggle(tr("Also show those on their way"), tr("With how far they are, if they take more than two seconds"), cfg.alerts.downloads_coming, |c| c.alerts.downloads_coming ^= true);
            }
            l.section("T3 Code");
            l.pick(
                tr("Tell me about AI agents"),
                if st.found.t3.is_some() { tr("Click the alert to open the chat") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Never") => Agents::Off, tr("When they wait for you") => Agents::Needed, tr("Also when they finish") => Agents::All),
            );
            l.section(tr("Notifications of other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("On mute: they wait behind the bell without showing up"), tr("Show again"), Act::Noting(crate::notes::Noting::Unmute(k)));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open the Windows settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            let own = Act::Url("ms-settings:notifications".into());
            if st.once() {
                l.button(tr("Windows no longer shows its own"), tr("“Do not disturb” is on in Windows. Switch it off there if you stop using ButterSmooth."), tr("Open the Windows settings"), own);
            } else if st.noted.windows.is_some() {
                let label = if st.noted.windows == Some(true) { tr("Only show them here") } else { tr("Open the Windows settings") };
                l.button(tr("Windows shows its own notifications too"), tr("Switch on “Do not disturb” in Windows"), label, Act::Noting(crate::notes::Noting::Once));
            } else {
                l.button(tr("Windows shows its own notifications too"), tr("You can switch them off in the Windows settings"), tr("Open the Windows settings"), own);
            }
        }
        Page::Keys => {
            l.section(tr("Keys that ButterSmooth uses"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.pick(
                "Alt+Tab",
                match cfg.general.alt_tab {
                    AltTab::Windows => tr("The usual window list of Windows"),
                    AltTab::Bar => tr("Your windows as pictures, while you hold Alt"),
                },
                picks!(cfg.general.alt_tab, general.alt_tab; "ButterSmooth" => AltTab::Bar, "Windows" => AltTab::Windows),
            );
            if cfg.general.alt_tab == AltTab::Bar && st.plugs.len() > 1 {
                l.pick(
                    tr("Windows to show"),
                    match cfg.general.alt_tab_of {
                        AltTabOf::Every => tr("Alt+Tab shows all your windows"),
                        AltTabOf::Here => tr("Alt+Tab only shows those of the screen you are on"),
                    },
                    picks!(cfg.general.alt_tab_of, general.alt_tab_of; tr("Every screen") => AltTabOf::Every, tr("This screen") => AltTabOf::Here),
                );
            }
            l.toggle(tr("Volume keys"), tr("The volume shows in the bar"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("Opens everything you have copied, pictures too") } else { tr("First switch on “Remember what I copy” in Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            assistants_key(l);
            l.section(tr("Tools"));
            tool_keys(l);
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("Open another window of that app")),
                ("Win + Ctrl + 1…9", tr("Go to the last window of that app")),
                ("Win + Alt + 1…9", tr("Open the menu of that app")),
                ("Win + Ctrl + Shift + 1…9", tr("Open that app as administrator")),
                ("Win + T", tr("Use the bar with the arrow keys")),
                ("Win + A", tr("Control centre")),
                ("Win + N", tr("Notifications")),
                ("Win + B", tr("Show the apps in the background")),
                ("Win + X", tr("Tools of Windows, as with a right click on Start")),
                ("Win + V", tr("Show what you have copied")),
                (chat_key(cfg.chat.key), tr("Ask Claude, ChatGPT or Gemini")),
                ("Win + Ctrl + V", tr("Sound")),
                ("Ctrl + Win + Alt + 1…9", tr("Open a workspace")),
                ("Ctrl + Win + Alt + 0", tr("All workspaces")),
                ("Alt + Tab", tr("Switch windows")),
                ("Alt + Tab, W", tr("Close the chosen window")),
                ("Ctrl + Alt + Tab", tr("Keep all windows in view, then choose")),
                ("Ctrl + Enter", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ]
            .into_iter()
            .filter(|k| !k.0.is_empty())
            {
                if let Some(q) = l.row(t, "", 190.0) {
                    let k = &keys(k);
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.part(("keys", k), r, |ui| {
                        ui.p.fill(r, 8.0, ui.c.track);
                        ui.center(k, r, 12.5, 600, ui.c.dim);
                    });
                }
            }
            l.more("admin", tr("What if a shortcut does not work?"), |l| {
                l.fact(Mark::Sign(g::SHIELD), tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."))
            });
        }
        Page::Chat => assistants(l),
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits"));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not installed on this PC"), 0.0);
                }
            }
            let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
                (true, true, _) => (Claude::Code, tr("Connected")),
                (true, _, true) => (Claude::App, tr("Read from the files of the app on this PC")),
                (false, _, true) => (Claude::Off, tr("Nothing is read")),
                _ => (Claude::Off, tr("Read from its status line, never from your account")),
            };
            let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
            ways.retain(|w| w.1 != Claude::App || st.found.claude);
            l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
            l.toggle("Codex", tr("Read from its files on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = source_name(s);
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), "", tr("Copy"), Act::Copy(EXAMPLE.into()));
            l.more("limits", tr("Learn more"), |l| {
                l.fact(Mark::Sign(g::CODE), tr("T3 Code knows the limits of all accounts you use in it."));
                l.fact(Mark::Sign(g::RESTART), tr("The numbers of Claude Code update while you use it."));
                l.fact(Mark::Sign(g::FILE), tr("Any other program or script can give its limits in a file."));
            });
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.of = Some(p.maker.clone());
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("Details shown"),
                tr("Click the widget to see everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("With numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let (on, put) = on_the_bar(st, Island::Ai);
            l.switch(tr("Show the limits on the bar"), "", on, put);
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When a limit is nearly used up, and when it is available again"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Provided by Open-Meteo"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                            // The others keep their colours.
                            if i < c.feeds.colors.len() {
                                c.feeds.colors.remove(i);
                            }
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("The private .ics address of your calendar"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.mark(Mark::Github).field("GitHub", tr("Public contributions"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays on this PC"));
            l.button(
                tr("There is no account to create, and nobody tracks you"),
                tr("Your data is in one folder on this PC"),
                tr("Open folder"),
                Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()),
            );
            l.toggle(tr("Remember what I copy"), tr("Except what comes from a password manager"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            if cfg.feeds.clipboard {
                l.toggle(tr("Mask passwords"), tr("They are recognised on this PC, and an eye shows them"), cfg.feeds.mask, |c| c.feeds.mask ^= true);
                if cfg.feeds.mask {
                    l.pick(
                        tr("Forget them after"),
                        tr("The ones you pin stay"),
                        picks!(cfg.feeds.forget, feeds.forget; tr("Never") => Forget::Never, tr("1 hour") => Forget::Hour, tr("1 day") => Forget::Day),
                    );
                }
            }
            l.more("here", tr("Learn more"), |l| {
                l.fact(
                    Mark::Sign(g::MIC),
                    tr("The microphone only opens when you click Dictate or press the key you chose for it, and closes when you are done. What you say is turned into text on this PC. Neither the sound nor the text is kept."),
                );
                l.fact(Mark::Sign(g::FOLDER), tr("Notes, clipboard and screen time live in that folder and are never sent anywhere."));
                l.fact(Mark::Sign(g::BELL), tr("Notifications are only read when you want to see them here, and login codes are forgotten when ButterSmooth closes, unless you pin one."));
                l.fact(Mark::Sign(g::KEY), tr("The passwords of your mailboxes and the key to Spotify are kept by Windows Credential Manager, not in the folder."));
            });
            if st.packaged {
                l.button(tr("Privacy policy"), tr("The same in full, on our website"), tr("Open"), Act::Url(PRIVACY.into()));
            }
            l.section(tr("What uses the internet"));
            online(l);
        }
        Page::About if st.report.is_some() => super::report::draw(l),
        Page::About => {
            hero(l);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                _ if st.packaged => l.button(&title, tr("The Microsoft Store brings new versions"), tr("Open the Store"), Act::Url(package::UPDATES.into())),
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (Stage::Held, _) => l.button(&title, tr("The update is ready"), tr("Restart the bar"), Act::Packet),
                (_, Some(r)) => l.button(&title, &tr("Version {} is available").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("ButterSmooth is up to date"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            if u.newer().is_none() && !u.papers.is_empty() {
                l.button(tr("What this version has brought"), "", tr("See what is new"), Act::Open(What::Update));
            }
            if !st.packaged {
                l.toggle(tr("Look for new versions automatically"), tr("They are only installed when you agree"), cfg.general.updates, |c| c.general.updates ^= true);
            }
            l.toggle(tr("The packet may speak"), tr("Three times at most for each version, and then it is quiet"), cfg.general.packet_talks, |c| c.general.packet_talks ^= true);
            l.button(tr("Report a bug"), tr("You write it here, and send it yourself on GitHub"), tr("Write a report"), Act::Report(Reporting::Start));
            l.section(tr("The project"));
            l.button(smooth_core::NAME, tr("See the code and the versions"), tr("Open"), Act::Url(format!("https://github.com/{}", smooth_core::release::REPO)));
            l.button(tr("Licences"), tr("The terms of everything by others in the program"), tr("Open"), Act::Notices);
            l.more("legal", tr("Licence and thanks"), |l| {
                l.fact(Mark::Sign(g::FILE), tr("ButterSmooth is free software under the GPL 3.0 licence. It started as a fork of Smooth by fursonek, and much of it is still that work."));
                l.fact(Mark::Sign(g::INFO), tr("An independent project, not connected with Microsoft or any other service it names. Their logos belong to them."));
                l.fact(Mark::Sign(g::TEXT), tr("The name above is set in Departure Mono by Helena Zhang."));
                l.fact(Mark::Sign(g::BRUSH), tr("The themes are inspired by the work of @ffddxx15931 on X."));
            });
            l.gap(10.0);
            l.button(tr("Quit"), tr("The Windows taskbar comes right back"), tr("Quit"), Act::Quit);
        }
    }
}

/// The Store wants it to be found in the program too.
const PRIVACY: &str = "https://buttersmooth.app/privacy";
/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

/// Everybody who is asked for something, and whether they are. Whatever is added to that belongs in here, too.
fn online(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let is = |on: bool| (if on { tr("On") } else { tr("Off") }, on);
    let mails = cfg.mail.accounts.iter().any(|a| a.enabled);
    let limits = cfg.ai.sources.iter().any(|s| s.starts_with("https://"));
    if !st.packaged {
        l.service(Mark::Github, "GitHub", tr("New versions"), is(cfg.general.updates), Page::About);
    }
    l.service(Mark::Sign(g::SUN), "Open-Meteo", tr("Weather"), is(cfg.weather.town.is_some()), Page::Feeds);
    l.service(Mark::Sign(g::CALENDAR), tr("Calendars"), tr("Read from the addresses you add"), is(!cfg.feeds.calendars.is_empty()), Page::Feeds);
    l.service(Mark::Sign(g::PERSON), tr("GitHub profile"), tr("Public contributions"), is(!cfg.feeds.github.is_empty()), Page::Feeds);
    l.service(Mark::Sign(g::MAIL), tr("Mail"), tr("Your last mails and login codes"), is(mails), Page::Mail);
    l.service(Mark::Spotify, "Spotify", tr("Next songs, playlists, search"), is(st.music.link == smooth_core::music::Link::On), Page::Music);
    if !st.packaged {
        l.service(Mark::YoutubeMusic, smooth_core::sites::TUBE, tr("Next songs, playlists, search"), is(cfg.music.tube), Page::Music);
    }
    l.service(Mark::Sign(g::MUSIC), "LRCLIB", tr("Lyrics"), is(cfg.music.lyrics), Page::Music);
    l.service(Mark::Discord, "Discord", tr("Who is in the call"), is(st.company.link == smooth_core::company::Link::On), Page::Bar);
    let asked = Maker::ALL.iter().any(|m| st.chat.ready(&cfg.chat, *m));
    l.service(Mark::Sign(g::CHAT), tr("Assistants"), tr("What you ask them"), is(asked), Page::Chat);
    l.service(Mark::Sign(g::BOLT), tr("AI limits"), tr("Read from the addresses you add"), is(limits), Page::Ai);
    l.service(Mark::Sign(g::MIC), tr("Dictation"), tr("Once, when you download it"), is(st.voice.takes > 0), Page::General);
    l.service(Mark::Sign(g::SEARCH), tr("Web searches"), engine_name(cfg.search.engine), (tr("Open in your browser"), true), Page::Search);
    l.more("online", tr("Who ButterSmooth asks, and when"), |l| {
        if l.ui.st.packaged {
            l.fact(Mark::Sign(g::GLOBE), tr("The Microsoft Store brings new versions, ButterSmooth does not look for them itself. It only contacts these services if you switch them on."));
        } else {
            l.fact(
                Mark::Github,
                tr("ButterSmooth asks GitHub for new versions after the start and every six hours, unless you switch that off. It only contacts the other services if you switch them on."),
            );
        }
        l.fact(Mark::Sign(g::SUN), tr("Open-Meteo gets the name of the town you look for, and then its position every half hour."));
        l.fact(Mark::Sign(g::CALENDAR), tr("Calendars are fetched every half hour, public contributions from GitHub every hour."));
        l.fact(
            Mark::Sign(g::MAIL),
            tr("ButterSmooth stays connected to the mailboxes you add, straight to your provider. It reads their last mails and changes something only when you click for it."),
        );
        l.fact(Mark::Spotify, tr("ButterSmooth contacts Spotify only while the music panel is open or the wide Music widget shows the next songs."));
        if !l.ui.st.packaged {
            l.fact(Mark::YoutubeMusic, tr("ButterSmooth never contacts YouTube Music itself. The extension asks the page you have open in your browser. Only covers are loaded from Google."));
        }
        l.fact(Mark::Sign(g::MUSIC), tr("LRCLIB gets the title, artist, album and length of a song when its lyrics are to be shown. The lyrics stay on this PC until you switch them off."));
        l.fact(
            Mark::Discord,
            tr("The Discord on this PC says who is in your call, if you connected it. From the internet ButterSmooth loads only the pictures of these people and renews its key. It keeps no names."),
        );
        l.fact(
            Mark::Sign(g::CHAT),
            tr("Your assistants get your question, what was said before in the same conversation and the pictures you add. Only the one you ask gets it, and only when you send it. With OpenRouter it goes through OpenRouter to the company of the model."),
        );
        l.fact(Mark::Sign(g::BOLT), tr("AI limits come from this PC. Only addresses you add yourself are asked, at most once a minute."));
        l.fact(Mark::Sign(g::MIC), tr("Dictation is downloaded from GitHub once, when you agree to it. After that it needs no internet."));
        l.fact(Mark::Sign(g::SEARCH), tr("Web searches open in your browser, with the search engine you chose."));
    });
}
/// The keys of the tools: none, unless somebody wants one.
fn tool_keys(l: &mut List) {
    let st = l.ui.st;
    for (t, k) in Tool::ALL.iter().zip(&st.toolbox.keys) {
        let hears = st.toolbox.hears == Some(*t);
        let sub = match &k.note {
            _ if hears => tr("Press the keys together. Esc leaves it as it was, Del takes it away."),
            Some(n) => n,
            None if k.name.is_empty() => tr("It has no key yet"),
            None => tr("No other program is known to use it"),
        };
        let label = if hears {
            tr("Press the keys…")
        } else if k.name.is_empty() {
            tr("Choose a key")
        } else {
            &k.name
        };
        l.button(t.name(), sub, label, Act::Hear(*t));
    }
}
/// Everything there is to choose about the toolbox.
fn toolbox(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("Tools"));
    let on = st.cfg.tools.save;
    l.toggle(tr("Save screenshots"), tr("One you leave alone is saved by itself after ten seconds. Without this it is only copied."), on, |c| c.tools.save ^= true);
    // Also without that: the button that saves one puts it there.
    let own = !st.cfg.tools.folder.is_empty();
    let items = [(tr("The usual one").to_string(), !own, Act::Set(Rc::new(|c: &mut Config| c.tools.folder.clear()))), (tr("Another one…").to_string(), own, Act::ShotFolder)];
    l.choose(tr("Folder"), &st.toolbox.folder, &items);
    tool_keys(l);
    l.toggle(tr("Win+Shift+S opens the bar’s tool"), tr("Instead of the Snipping Tool of Windows. While you play, it stays with Windows."), st.cfg.tools.snip_key, |c| c.tools.snip_key ^= true);
}
fn chat_key(k: ChatKey) -> &'static str {
    match k {
        ChatKey::Y => "Win + Y",
        ChatKey::C => "Win + C",
        ChatKey::J => "Win + J",
        ChatKey::Off => "",
    }
}
fn assistants_key(l: &mut List) {
    let now = l.ui.st.cfg.chat.key;
    let sub = if now == ChatKey::Off { tr("They are still in Start and on the bar") } else { "" };
    l.pick(tr("Open the assistants"), sub, picks!(now, chat.key; "Win+Y" => ChatKey::Y, "Win+C" => ChatKey::C, "Win+J" => ChatKey::J, tr("Off") => ChatKey::Off));
}
/// Who can be asked, and how.
fn assistants(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    chatgpt(l);
    l.section(Maker::Router.name());
    if st.chat.sites[Maker::Router as usize].key {
        let sub = state(st, Maker::Router, tr("Free models, and all the others with your credit there"));
        l.button(tr("You are signed in"), &sub, tr("Sign out"), Act::Chat(Chatting::Out(Maker::Router, Way::Key)));
    } else {
        l.button(tr("One account for many AIs"), tr("Free models with 50 questions a day, without a download"), tr("Continue"), Act::Chat(Chatting::Enter(Gate::Router)));
    }
    l.section(tr("Other ways"));
    l.more(WAYS, tr("With a key of your own, for Claude, Gemini or ChatGPT"), |l| {
        for m in [Maker::Claude, Maker::Gemini, Maker::ChatGpt] {
            key(l, m);
        }
    });
    l.section(tr("Conversations"));
    l.toggle(tr("Keep my conversations"), tr("On this PC only, encrypted for your Windows account"), cfg.chat.keep, |c| c.chat.keep ^= true);
    let n = st.chat.talks.len();
    let sub = if n == 0 { tr("There is none").to_string() } else { plural(n as u64, "conversation", "conversations") };
    l.button(tr("Delete everything"), &sub, if st.chat.sure { tr("Really delete?") } else { tr("Delete") }, Act::Chat(Chatting::Clear));
    l.section(tr("How to open them"));
    assistants_key(l);
    let (on, put) = on_the_bar(st, Island::Chat);
    l.switch(tr("A button on the bar"), tr("It also shows when an answer is ready"), on, put);
    l.more("chat", tr("Learn more"), |l| {
        l.fact(Mark::Sign(g::KEY), tr("Your keys and sign-ins stay on this PC, encrypted by Windows for your account. They only go to the company they are from, and signing out deletes them."));
        l.fact(Mark::Sign(g::CHAT), tr("With OpenRouter your questions go through OpenRouter to the company of the model you chose. Those behind free models may keep them and learn from them. You can restrict that in your settings there."));
        l.fact(Mark::Sign(g::PERSON), tr("A subscription to Claude or Gemini cannot be used here: Anthropic and Google do not allow it in other programs."));
        if st.packaged {
            l.fact(Mark::Sign(g::CODE), tr("Some ChatGPT plans need a program from OpenAI. The version from the Store may not fetch it, so with these plans choose OpenRouter or a key of your own."));
            l.fact(Mark::Sign(g::FLAG), tr("An answer that is dangerous, hurtful or false can be reported with the flag below it."));
            return l.fact(Mark::Sign(g::SHIELD), tr("Links in an answer only open when you click them, and nothing an answer says is ever run."));
        }
        l.fact(
            Mark::Sign(g::CODE),
            tr("Some ChatGPT plans need a program from OpenAI, a part of Codex. It is fetched only when you ask for it, checked before it is ever opened, and only runs while it answers. It has no tools and cannot see your files. A Codex of your own is left alone."),
        );
        l.fact(Mark::Sign(g::SHIELD), tr("Links in an answer only open when you click them, and nothing an answer says is ever run."));
    });
}
/// How it stands with somebody who can be asked. `well`: what there is to say if all is as it should be.
fn state(st: &State, m: Maker, well: &str) -> String {
    match &st.chat.sites[m as usize].models {
        Some(Err(t)) => t.says(m, |_| String::new()),
        Some(Ok(_)) => well.into(),
        None => tr("Trying it…").into(),
    }
}
/// ChatGPT with an account: straight, or through the program of OpenAI, which can be taken away again.
fn chatgpt(l: &mut List) {
    let st = l.ui.st;
    let m = Maker::ChatGpt;
    l.section(m.name());
    let way = st.chat.way(&st.cfg.chat, m);
    if st.chat.ready(&st.cfg.chat, m) && way != Way::Key {
        l.button(tr("You are signed in"), &state(st, m, tr("Your questions count towards your ChatGPT plan")), tr("Sign out"), Act::Chat(Chatting::Out(m, way)));
        l.button(tr("My usage"), tr("How much of your plan is used up, on your ChatGPT page"), tr("Open the page"), Act::Chat(Chatting::Usage));
    } else {
        l.button(tr("With your ChatGPT account"), tr("One sign-in in your browser. There is no key to copy"), tr("Continue"), Act::Chat(Chatting::Enter(Gate::ChatGpt)));
    }
    let h = &st.chat.helper;
    if let Some(v) = h.version {
        let sub = tr("Codex {version}, {size} MB on this PC. It only runs while it answers").replace("{version}", v).replace("{size}", &(h.bytes / 1_000_000).to_string());
        l.button(tr("The program from OpenAI"), &sub, tr("Remove"), Act::Chat(Chatting::Out(m, Way::Program)));
        if h.old {
            l.button(
                tr("There is a newer one"),
                &tr("{} MB to download. The old one goes on working").replace("{}", &smooth_platform::helper::megabytes().to_string()),
                tr("Update"),
                Act::Chat(Chatting::Fetch),
            );
        }
    }
}
/// A key somebody has made themselves.
fn key(l: &mut List, m: Maker) {
    let st = l.ui.st;
    let site = &st.chat.sites[m as usize];
    let Some(field) = Field::key_of(m) else { return };
    if site.key {
        let sub = if st.chat.way(&st.cfg.chat, m) == Way::Key { state(st, m, tr("Ready")) } else { tr("Kept, but not used while you are signed in").to_string() };
        return l.button(&tr("Your {} key").replace("{}", m.name()), &sub, tr("Remove"), Act::Chat(Chatting::ForgetKey(m)));
    }
    let sub = if st.chat.bad == Some(m) { tr("This does not look like a key. Copy it once more") } else { tr("Paste it, then press Enter") };
    l.field(&tr("Your {} key").replace("{}", m.name()), sub, field, tr("Paste your key here"));
    let costs = match m {
        // Not every key costs something.
        Maker::Gemini => tr("Sometimes free. Google then learns from your questions"),
        _ => tr("You pay {} for what you use"),
    };
    l.button(tr("Where do I get a key?"), &costs.replace("{}", m.company()), tr("Open the page"), Act::Chat(Chatting::KeyPage(m)));
}
fn engine_name(e: Engine) -> &'static str {
    match e {
        Engine::Google => "Google",
        Engine::DuckDuckGo => "DuckDuckGo",
        Engine::Bing => "Bing",
        Engine::Brave => "Brave",
    }
}

/// Where a widget stands.
fn zone_name(z: Zone) -> &'static str {
    match z {
        Zone::Left => tr("On the left"),
        Zone::Centre => tr("In the centre"),
        Zone::Right => tr("On the right"),
    }
}
/// The bar in small, as it is set right now. It changes along with the rows below.
/// All there are for the bar of the screen this page is about: which of them are on it, where, and how large.
fn widgets(l: &mut List) {
    let st = l.ui.st;
    let desk = st.on_desk();
    if !st.cfg.bar.on(&st.plugs, desk) {
        return;
    }
    l.section(tr("Widgets"));
    if st.plugs.len() > 1 {
        super::layouts::choose_groups(l);
    }
    l.button(tr("Choose and move the widgets"), tr("You can also hold the mouse button down on a widget"), tr("Arrange"), Act::Arrange(true));
    l.more("join", tr("Join widgets"), |l| {
        l.fact(Mark::Sign(g::LINK), tr("Drag a widget onto another one to join them."));
        l.fact(Mark::Sign(g::CLOSE), tr("To separate them, right-click one of them or drag it away."));
    });
    for i in [Island::Start]
        .iter()
        .chain(Island::ALL)
        .copied()
        .filter(|i| !matches!(i, Island::Tray | Island::Start) || st.row_on(desk).has(*i))
        .filter(|i| *i != Island::Keyboard || crate::keyboard::several(st))
    {
        l.widget(i);
    }
    l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
}

fn preview(l: &mut List) {
    let r = l.a.cut_top(116.0);
    if !l.dry {
        super::small::bar(l.ui, r);
    }
}

/// Who this is.
fn hero(l: &mut List) {
    let mut r = l.a.cut_top(96.0);
    if l.dry {
        return;
    }
    let c = l.ui.c;
    l.ui.part("hero", r, |ui| {
        r.cut_left(ROW_PAD);
        logo::icon(ui.p, r.cut_left(64.0).center(64.0, 64.0));
        r.cut_left(20.0);
        logo::word(ui.p, rect(r.x, r.cy() - 24.0, r.w, 18.0), 2.0, c.text);
        ui.text(tr("Smooth as butter."), rect(r.x, r.cy() + 4.0, r.w, 20.0), 13.5, 400, c.dim);
    });
}

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Main colour"), tr("A is the wallpaper, W is Windows"), 352.0) else { return };
    let c = l.ui.c;
    let mut choices = vec![BUTTER, WALLPAPER, WINDOWS, "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    // The colour of the theme comes first where there is one. For butter it is butter.
    let theirs = smooth_core::theme::find(&st.cfg.look.scheme).coats.is_some().then(|| {
        choices[0] = THEME;
        st.colours(&smooth_core::config::Look { accent: THEME.into(), ..st.cfg.look.clone() }).accent
    });
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let letter = match *hex {
            WALLPAPER => "A",
            WINDOWS => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == WINDOWS).map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = if let Some(t) = theirs.filter(|_| *hex == THEME) {
            t
        } else if *hex == BUTTER {
            smooth_core::color::BUTTER
        } else {
            own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent)
        };
        l.ui.begin(("accent", hex), r.inset(-1.0, -1.0));
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::ink_on(col));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        l.ui.end();
        let v = hex.to_string();
        let name = match *hex {
            BUTTER => tr("Butter"),
            THEME => tr("Colour of the theme"),
            WALLPAPER => tr("Automatic (wallpaper)"),
            WINDOWS => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

/// What the button of Start does while it opens and closes: each way on a tile, where the block does it.
fn start_button(l: &mut List) {
    const TILE: f32 = 82.0;
    const BLOCK: f32 = 32.0;
    let title = tr("Animation of the Start button");
    let now = l.ui.st.cfg.search.button;
    let Some(r) = l.slot(title, ROW_LOW + TILE + ROW_PAD - 4.0) else { return };
    let c = l.ui.c;
    let mut q = r.inset(ROW_PAD, 0.0);
    let head = q.cut_top(ROW_LOW);
    l.ui.part(("row", title), head, |ui| ui.text(title, head, 13.5, 400, c.text));
    // The tiles begin and end with the lines between the rows.
    let all = q.cut_top(TILE);
    let w = all.w / StartMotion::ALL.len() as f32;
    let cell = |i: usize| rect(all.x + i as f32 * w, all.y, w, all.h).inset(2.0, 0.0);
    l.ui.within(title, |ui| {
        if let Some(i) = StartMotion::ALL.iter().position(|w| *w == now) {
            ui.light("chosen", all, cell(i), 10.0, c.track);
        }
        for (i, way) in StartMotion::ALL.iter().copied().enumerate() {
            let (r, on) = (cell(i), way == now);
            let name = match way {
                StartMotion::Melt => tr("Melting"),
                StartMotion::Paper => tr("The paper"),
                StartMotion::Slice => tr("The slice"),
                StartMotion::Soft => tr("Soft butter"),
                StartMotion::Curl => tr("The curl"),
                StartMotion::Random => tr("By chance"),
            };
            let word = rect(r.x, r.bottom() - 27.0, r.w, 18.0);
            ui.part(("choice", i), word, |ui| ui.center(name, word.inset(2.0, 0.0), 12.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim }));
            let at = ui.out.spots.len();
            let s = ui.spot(r, name, 10.0, Act::Set(Rc::new(move |c| c.search.button = way)));
            (s.role, s.detail) = (Role::Radio(on), title.into());
            let block = rect(r.x, r.y + 13.0, r.w, BLOCK).center(BLOCK, BLOCK);
            ui.out.tiles.push(Tile { way, r: block, at, on });
        }
    });
}

/// What a source of limits is called: where it is, but not all of the address.
pub(super) fn source_name(s: &str) -> String {
    if s.starts_with("https://") {
        short_url(s)
    } else {
        smooth_platform::util::file_stem(s)
    }
}
fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
