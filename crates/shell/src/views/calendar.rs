// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The large calendar, which grows out of the small month under the clock: a month or a week, the chosen day beside it, and
//! one field to add to it in plain words. What can be done in it is in `crate::calendar`.
use crate::calendar::{Diary, Drop};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::{mark, Shared};
use smooth_core::centre::{self, Added};
use smooth_core::color::Color;
use smooth_core::date::{minutes, Date, DAY};
use smooth_core::diary::{self, Book, Days, Id, Item, Rest};
use smooth_core::i18n::{capital, day_month, long_date, month_year, plural, tr, weekday_day, weekday_short};
use smooth_core::store::{Often, OwnEvent, Repeat};
use smooth_core::{inner, rect, Rect};

const PAD: f32 = 12.0;
/// The two halves, and how wide the left one can get. A week has seven columns to read.
const RIGHT: f32 = 316.0;
const LEFT: (f32, f32, f32) = (440.0, 476.0, 644.0);
const ONE: f32 = 420.0;
const TALL: f32 = 560.0;
const TALL_ONE: f32 = 800.0;
const HEAD: f32 = 60.0;
const NAMES: f32 = 24.0;
const FIELD: f32 = 44.0;
/// How far the light of the field is from the edge of its card.
const EDGE: f32 = 8.0;
const ROUND: f32 = inner(PANEL, PAD);
/// The heading of the day.
const TOP: f32 = 56.0;
const ROW: f32 = 50.0;
/// One more line of a title.
const MORE: f32 = 18.0;
const TASK: f32 = 38.0;
const LABEL: f32 = 42.0;
/// An hour, and the room for what it is called.
const HOUR: f32 = 46.0;
const NAMED: f32 = 46.0;
/// A thing without an end has to be large enough to read, and to be taken hold of.
const LEAST: i64 = 30 * 60;
const CHIP: f32 = 24.0;
/// So many things that take all day have a place above the hours.
const FEW: usize = 2;
/// How far the next month and the next day come from.
const FROM_MONTH: f32 = 30.0;
const FROM_DAY: f32 = 16.0;

const GROW: char = '\u{E740}';
const SHRINK: char = '\u{E73F}';
const BELL_OFF: char = '\u{E7ED}';
const LIST: char = '\u{E8FD}';

/// Where the two halves are. On a small screen one stands above the other.
struct Shape {
    left: Rect,
    right: Rect,
}
fn two(ctx: Ctx) -> bool {
    ctx.w - 24.0 >= LEFT.0 + RIGHT + PAD * 3.0 && ctx.h >= 420.0
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let room = (ctx.w - 24.0, ctx.h - 24.0);
    if !two(ctx) {
        return (ONE.min(room.0), TALL_ONE.min(room.1));
    }
    let most = if st.cfg.calendar.week { LEFT.2 } else { LEFT.1 };
    ((room.0 - RIGHT - PAD * 3.0).min(most) + RIGHT + PAD * 3.0, TALL.min(room.1))
}
fn shape(ctx: Ctx, r: Rect) -> Shape {
    let mut a = r.inset(PAD, PAD);
    if two(ctx) {
        let right = a.cut_right(RIGHT);
        a.cut_right(PAD);
        return Shape { left: a, right };
    }
    // The day keeps enough to show two things of it.
    let row = ((a.h - PAD - HEAD - NAMES - FIELD - EDGE * 2.0 - TOP - 120.0) / 6.0).clamp(26.0, 46.0);
    let left = a.cut_top(HEAD + NAMES + row * 6.0 + FIELD + EDGE * 2.0);
    a.cut_top(PAD);
    Shape { left, right: a }
}
/// Where the month or the week is on the panel.
pub fn left(st: &State, ctx: Ctx) -> Rect {
    let (w, h) = size(st, ctx);
    shape(ctx, rect(0.0, 0.0, w, h)).left
}

pub fn key(st: &State) -> String {
    let c = &st.cfg.calendar;
    format!("{}{}{:?}", c.week, c.hours, st.cal.open.is_some())
}

fn book(st: &State) -> Book<'_> {
    Book { feed: &st.events, own: &st.own, todos: if st.cfg.home.todo { &st.todos } else { &[] }, colors: &st.cfg.feeds.colors, today: st.today() }
}
/// What comes next, within so many days.
pub(super) fn upcoming(st: &State, days: usize) -> Option<(i64, Id)> {
    diary::upcoming(book(st), st.now, days)
}
pub fn days(st: &State, first: Date, n: usize) -> Days {
    Days::new(book(st), first, n)
}
pub(super) fn title(st: &State, id: Id) -> &str {
    match id {
        Id::Feed(i) => st.events.get(i).map_or("", |e| &e.title),
        Id::Own(i) => st.own.get(i).map_or("", |e| &e.title),
        Id::Todo(i) => st.todos.get(i).map_or("", |t| &t.text),
    }
}
fn loose(st: &State) -> Vec<usize> {
    if !st.cfg.home.todo {
        return vec![];
    }
    let mut v: Vec<usize> = (0..st.todos.len()).filter(|i| st.todos[*i].loose).collect();
    v.sort_by_key(|i| st.todos[*i].done);
    v
}

// What is said about it.

fn often(r: Repeat) -> String {
    let n = |s: &'static str| s.replace("{}", &r.every.to_string());
    match (r.often, r.every > 1) {
        (Often::Once, _) => String::new(),
        (Often::Daily, false) => tr("Every day").into(),
        (Often::Daily, true) => n(tr("Every {} days")),
        (Often::Weekdays, _) => tr("Every weekday").into(),
        (Often::Weekly, false) => tr("Every week").into(),
        (Often::Weekly, true) => n(tr("Every {} weeks")),
        (Often::Monthly, false) => tr("Every month").into(),
        (Often::Monthly, true) => n(tr("Every {} months")),
        (Often::Yearly, false) => tr("Every year").into(),
        (Often::Yearly, true) => n(tr("Every {} years")),
    }
}
/// "Tomorrow", "Wed 23", "January 5".
pub(super) fn near(st: &State, d: Date) -> String {
    let today = st.today();
    match d.days() - today.days() {
        0 => tr("Today").into(),
        1 => tr("Tomorrow").into(),
        2..=6 => format!("{} {}", capital(weekday_short(d.weekday())), d.d),
        _ => day_month(d),
    }
}
/// `16:00`, or with its end.
fn span(st: &State, start: i64, end: i64) -> String {
    if end > start {
        format!("{} – {}", st.clock(minutes(start)), st.clock(minutes(end)))
    } else {
        st.clock(minutes(start))
    }
}
fn when(st: &State, e: &OwnEvent) -> String {
    let day = if e.repeat.on() { often(e.repeat) } else { near(st, Date::of(e.start)) };
    if e.all_day {
        // From when on, if that is not today.
        return if e.repeat.on() && Date::of(e.start) != st.today() { format!("{day}, {}", near(st, Date::of(e.start)).to_lowercase()) } else { day };
    }
    format!("{day} {}", span(st, e.start, e.start + e.minutes * 60))
}
/// What the text that is being written would become, and whether it could ring.
fn understood(st: &State) -> Option<(String, bool, Option<Diary>)> {
    let text = st.draft(Field::Add);
    Some(match centre::line(text, st.today(), st.day)? {
        Added::Timer(s, _) => (format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s.unwrap_or(st.cfg.home.focus_minutes * 60))), false, None),
        Added::Event(e) => (when(st, &e), true, None),
        Added::Todo { day, named: true, .. } => (near(st, day), false, None),
        Added::Todo { .. } if st.cal.loose => (tr("Any day").into(), false, Some(Diary::Loose(false))),
        Added::Todo { day, .. } => (near(st, day), false, Some(Diary::Loose(true))),
    })
}
/// "4 things, free after 17:00"
fn about(st: &State, items: &[Item], day: Date) -> String {
    if items.is_empty() {
        return tr("Nothing planned").into();
    }
    let n = plural(items.len() as u64, "thing", "things");
    let at = |s: &'static str, t: i64| s.replace("{}", &st.clock(minutes(t)));
    let rest = match diary::rest(items, day, st.now) {
        Rest::Unsaid => return n,
        Rest::Open => tr("no appointment").into(),
        Rest::After(t) => at(tr("free after {}"), t),
        Rest::Last(t) => at(tr("the last one at {}"), t),
        Rest::Over => tr("free for the rest of the day").into(),
    };
    format!("{n}, {rest}")
}
/// The same for those who cannot see it.
pub fn says(st: &State, day: Date) -> String {
    let days = days(st, day, 1);
    format!("{}, {}", long_date(day), about(st, days.on(day), day))
}
/// What is said when something rings.
pub fn rings(st: &State, i: usize, day: Date) -> (String, String) {
    let e = &st.own[i];
    let at = if e.all_day { day.at(0) } else { day.at(minutes(e.start)) };
    let left = at - st.now;
    let when = if e.all_day { near(st, day) } else { st.clock(minutes(at)) };
    let body = if left >= 60 && !e.all_day { format!("{when}, {}", tr("in {}").replace("{}", &smooth_core::i18n::span(left))) } else { when };
    (e.title.clone(), body)
}

// The panel.

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let s = shape(ui.ctx, ui.p.area());
    ui.row_card("left", s.left, ROUND, c.card);
    let mut a = s.left;
    head(ui, a.cut_top(HEAD));
    add(ui, a.cut_bottom(FIELD + EDGE * 2.0).inset(EDGE, EDGE));
    if st.cfg.calendar.week {
        week(ui, a.inset(10.0, 0.0));
    } else {
        month(ui, a.inset(10.0, 0.0));
    }

    let mut a = s.right;
    let day = st.day;
    let items = days(st, day, 1);
    let items = items.on(day);
    the_day(ui, a.cut_top(TOP), items);
    if st.cal.open.is_some() {
        // Further in, and back again.
        ui.out.place = (1, 0);
    } else if st.cfg.calendar.hours {
        let all: Vec<&Item> = items.iter().filter(|i| !i.timed()).collect();
        if !all.is_empty() {
            let n = if all.len() > FEW { FEW } else { all.len() };
            let r = a.cut_top(n as f32 * (CHIP + 4.0) + 6.0);
            whole_days(ui, r, &all, day);
        }
        let first = items.iter().filter(|i| i.timed()).map(|i| i.start.max(day.at(0))).min();
        let from = if day == st.today() { first.map_or(st.now, |f| f.min(st.now)) } else { first.unwrap_or(day.at(9 * 60)) };
        ui.out.begin = ((from - day.at(0)) as f32 / 3600.0 * HOUR - HOUR * 0.75).max(0.0);
    }
    let h = tall(ui.st, ui.p.shared(), a.w, items);
    // What rests in the middle of an empty day has all of the room.
    ui.out.list = 1;
    ui.out.body = Some((a, if idle(st, items) { h.max(a.h) } else { h }));
}

fn head(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let on = st.cfg.calendar.week;
    let mut a = r.inset(20.0, 0.0);
    let page = st.cal_page();
    let names = if on { (tr("Next week"), tr("Previous week")) } else { (tr("Next month"), tr("Previous month")) };
    ui.icon_button(rect(a.right() - 22.0, a.cy() - 15.0, 30.0, 30.0), g::RIGHT, names.0, Act::Cal(Diary::Turn(1)));
    ui.icon_button(rect(a.right() - 54.0, a.cy() - 15.0, 30.0, 30.0), g::LEFT, names.1, Act::Cal(Diary::Turn(-1)));
    a.cut_right(62.0);
    let items = [(tr("Month").to_string(), !on, Act::Cal(Diary::Week(false))), (tr("Week").to_string(), on, Act::Cal(Diary::Week(true)))];
    let w: Vec<f32> = items.iter().map(|i| ui.p.measure(&i.0, 12.5, 600).ceil() + 22.0).collect();
    let well = a.cut_right(w[0] + w[1]).center(w[0] + w[1], 28.0);
    let mut cells = well;
    let cells = [cells.cut_left(w[0]), cells];
    let was = ui.enter("spans");
    ui.choices(well, &cells, &items);
    ui.leave(was);
    a.cut_right(10.0);
    let text = if on {
        let first = page.week_start(st.cfg.general.week_starts_monday);
        let last = first.add(6);
        // "December 21 – 27" reads the same in every language only with both of them written out where the month changes.
        if first.m == last.m {
            tr("{} – {}").replacen("{}", &first.d.to_string(), 1).replacen("{}", &day_month(last), 1)
        } else {
            format!("{} – {}", day_month(first), day_month(last))
        }
    } else {
        capital(&month_year(page))
    };
    let w = ui.p.measure(tr("Today"), 12.0, 400).ceil() + 14.0;
    let size = [20.0, 17.0, 15.0].into_iter().find(|s| ui.p.measure(&text, *s, 600) <= a.w).unwrap_or(13.5);
    if (st.day != st.today() || st.cal.page.is_some()) && ui.p.measure(&text, size, 600) + w + 10.0 <= a.w {
        super::home::link(ui, a.right() - 4.0, a.y, a.h, tr("Today"), Act::Cal(Diary::Today));
    }
    ui.part("title", a, |ui| ui.text(&text, a, size, 600, c.text));
}

/// The dots of a day: so many colours, and those that are still ahead come first.
pub(super) fn dots(items: &[Item]) -> Vec<(u8, bool)> {
    let mut v: Vec<(u8, bool)> = items.iter().map(|i| (i.color, i.done)).collect();
    v.sort_by_key(|d| d.1);
    v.truncate(4);
    v
}
pub(super) fn day_spot(ui: &mut Ui, st: &State, r: Rect, d: Date, n: usize) -> usize {
    let about = if n > 0 { format!("{}, {}", long_date(d), plural(n as u64, "thing", "things")) } else { long_date(d) };
    let s = ui.spot(r, &about, 13.0, Act::Day(d));
    s.role = Role::Radio(d == st.day);
    ui.out.spots.len() - 1
}

fn month(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (page, today) = (st.cal_page(), st.today());
    let monday = st.cfg.general.week_starts_monday;
    let first = Date::new(page.y, page.m, 1).week_start(monday);
    for (i, r) in a.cut_top(NAMES).columns(7, 0.0).into_iter().enumerate() {
        ui.part(("weekday", i), r, |ui| ui.center(weekday_short(first.add(i as i64).weekday()), r, 11.5, 400, c.faint));
    }
    let days = days(st, first, 42);
    let cell = a.h / 6.0;
    let side = (cell - 13.0).clamp(22.0, 40.0);
    let size = if side < 30.0 { 13.0 } else { 15.0 };
    let at = |d: Date| {
        let i = d.days() - first.days();
        (0..42).contains(&i).then(|| rect(a.x + (i % 7) as f32 * a.w / 7.0, a.y + (i / 7) as f32 * cell, a.w / 7.0, cell))
    };
    let tile = |r: Rect| rect(r.cx() - side / 2.0, r.y + (cell - side - 9.0) / 2.0, side, side);
    let round = side * 0.32;
    if let Some(r) = at(st.day).filter(|_| st.day != today) {
        ui.light("chosen day", a, tile(r), round, c.picked());
    }
    if let Some(r) = st.cal.held.and_then(|h| h.to).and_then(|t| if let Drop::Day(d) = t { at(d) } else { None }) {
        ui.plate("drop", tile(r).inset(-2.0, -2.0), round + 2.0, c.accent.alpha(0.32));
    }
    let number = page.y as i64 * 12 + page.m as i64;
    ui.strip("month", number, (FROM_MONTH, 0.0), |ui| {
        for i in 0..42 {
            let d = first.add(i);
            let (r, items) = (at(d).unwrap(), days.on(d));
            let (t, other) = (tile(r), d.m != page.m);
            ui.begin(("day", d.days()), r);
            let ink = match d.weekday() {
                _ if d == today => c.on_chosen,
                _ if d == st.day => c.text,
                _ if other => c.faint.alpha(c.faint.a * 0.7),
                5 | 6 => c.dim,
                _ => c.text,
            };
            if d == today {
                ui.p.fill(t, round, c.chosen);
            }
            ui.center(&d.d.to_string(), t, size, if d == today || d == st.day { 600 } else { 500 }, ink);
            let dots = dots(items);
            let step = 6.5;
            for (k, (color, done)) in dots.iter().enumerate() {
                let light = if other { 0.4 } else { 1.0 } * if *done { 0.4 } else { 1.0 };
                ui.p.circle(t.cx() + (k as f32 - (dots.len() as f32 - 1.0) / 2.0) * step, t.bottom() + 6.0, 2.1, c.tag(*color).alpha(light));
            }
            ui.end();
            let s = day_spot(ui, st, r, d, items.len());
            let s = &mut ui.out.spots[s];
            (s.ground, s.glow) = (Some(t), Some(round));
        }
    });
}

/// Which hours a week has to show: the usual ones, and those in which there is something.
fn hours(days: &Days, first: Date) -> (i64, i64) {
    let (mut from, mut to) = (8, 20);
    for i in 0..7 {
        let d = first.add(i);
        for it in days.on(d).iter().filter(|i| i.timed()) {
            let (a, b) = clip(it, d, LEAST);
            (from, to) = (from.min(a / 3600), to.max((b + 3599) / 3600));
        }
    }
    (from, to.min(24))
}
/// Its seconds on that day, and as long as it has to be to be seen.
fn clip(it: &Item, d: Date, least: i64) -> (i64, i64) {
    let least = least.min(DAY);
    let a = (it.start - d.at(0)).clamp(0, DAY - least);
    (a, (it.end - d.at(0)).min(DAY).max(a + least))
}
fn hour(st: &State, h: i64) -> String {
    if st.h24() {
        format!("{}:00", h % 24)
    } else {
        format!("{} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h % 24 < 12 { "AM" } else { "PM" })
    }
}

fn week(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let first = st.cal_page().week_start(st.cfg.general.week_starts_monday);
    let days = days(st, first, 7);
    a.cut_bottom(2.0);
    let mut lab = a;
    let grid = {
        lab.w = 40.0;
        rect(a.x + 40.0, a.y, a.w - 40.0, a.h)
    };
    let col = |i: i64| rect(grid.x + i as f32 * grid.w / 7.0, grid.y, grid.w / 7.0, grid.h);
    // The column of the chosen day, all the way down.
    if let Some(i) = Some(st.day.days() - first.days()).filter(|i| (0..7).contains(i)) {
        ui.light("chosen column", grid, col(i).inset(1.5, 0.0), 14.0, c.glow);
    }
    let across = days.across();
    // One more row says how many there are besides.
    let rows = across.iter().map(|o| o.3 + 1).max().unwrap_or(0).min(FEW + 1);
    let heading = 48.0;
    let above = if rows > 0 { rows as f32 * 20.0 + 6.0 } else { 0.0 };
    // On a screen this low there is hardly any room for them, but never none.
    let clock = rect(grid.x, grid.y + heading + above + 4.0, grid.w, (grid.h - heading - above - 10.0).max(24.0));
    let (from, to) = hours(&days, first);
    let step = clock.h / (to - from) as f32;
    let y = |secs: i64| clock.y + (secs as f32 / 3600.0 - from as f32) * step;
    // As many of the hours are named as there is room for.
    let every = [1, 2, 3, 4, 6].into_iter().find(|n| *n as f32 * step >= 34.0).unwrap_or(6);
    ui.part(("hours", from, to, clock.y.to_bits()), rect(lab.x, clock.y - 8.0, a.w, clock.h + 16.0), |ui| {
        for h in (from..=to).filter(|h| (h - from) % every == 0) {
            let y = y(h * 3600);
            ui.p.fill(rect(clock.x, y, clock.w, 1.0), 0.0, c.line.alpha(c.line.a * 0.7));
            if h < to {
                ui.right(&hour(st, h), rect(lab.x - 8.0, y - 8.0, 40.0, 16.0), 10.5, 400, c.faint);
            }
        }
    });
    let number = first.days().div_euclid(7);
    ui.strip("week", number, (FROM_MONTH, 0.0), |ui| {
        for i in 0..7 {
            let d = first.add(i);
            let (r, items) = (col(i), days.on(d));
            let top = rect(r.x, r.y, r.w, heading);
            ui.part(("heading", i), top, |ui| {
                ui.center(weekday_short(d.weekday()), rect(r.x, r.y + 6.0, r.w, 14.0), 11.0, 400, c.faint);
                let ink = if d == today {
                    c.accent
                } else if d.weekday() > 4 && d != st.day {
                    c.dim
                } else {
                    c.text
                };
                ui.center(&d.d.to_string(), rect(r.x, r.y + 21.0, r.w, 22.0), 16.0, 600, ink);
            });
            day_spot(ui, st, top.inset(2.0, 2.0), d, items.len());
            let s = ui.spot(rect(r.x, clock.y, r.w, clock.h), &long_date(d), 0.0, Act::Cal(Diary::At(d, from * 60, to * 60)));
            s.glow = None;
            let more = across.iter().filter(|o| o.3 >= FEW && (o.1..o.2).contains(&(i as usize))).count();
            if more > 0 {
                let r = rect(r.x + 3.0, r.y + heading + FEW as f32 * 20.0, r.w - 6.0, 18.0);
                ui.part(("more", i), r, |ui| ui.center(&format!("+{more}"), r, 10.5, 600, c.dim));
                ui.spot(r, &plural(more as u64, "thing", "things"), 6.0, Act::Day(d));
            }
            blocks(ui, rect(r.x + 2.0, clock.y, r.w - 4.0, clock.h), d, items, true, &y);
        }
        for (it, from, to, row) in across.iter().filter(|o| o.3 < FEW) {
            let (a, b) = (col(*from as i64), col(*to as i64 - 1));
            chip(ui, rect(a.x + 3.0, a.y + heading + *row as f32 * 20.0, b.right() - a.x - 6.0, 18.0), it, 10.5);
        }
    });
    if let Some(i) = Some(today.days() - first.days()).filter(|i| (0..7).contains(i)) {
        let s = st.now - today.at(0);
        if (from * 3600..to * 3600).contains(&s) {
            now_line(ui, col(i).x + 1.0, col(i).right() - 1.0, y(s));
        }
    }
}
fn now_line(ui: &mut Ui, x: f32, right: f32, y: f32) {
    let c = ui.c;
    ui.part("now", rect(x - 3.0, y - 4.0, right - x + 3.0, 8.0), |ui| {
        ui.p.fill(rect(x, y - 0.75, right - x, 1.5), 0.75, c.bad);
        ui.p.circle(x, y, 3.0, c.bad);
    });
}

/// The ring with which something is ticked off. What comes from a calendar out there has a dot: nothing can be done about it.
fn ring(ui: &mut Ui, x: f32, y: f32, radius: f32, it: &Item) {
    let c = ui.c;
    let color = if matches!(it.id, Id::Todo(_)) && it.color == 0 { c.dim } else { c.tag(it.color) };
    if matches!(it.id, Id::Feed(_)) {
        return ui.p.circle(x, y, radius * 0.45, color);
    }
    ui.ring(rect(x - radius, y - radius, radius * 2.0, radius * 2.0), it.done, color, c.tag(it.color).alpha(0.75));
}
fn tick_spot(ui: &mut Ui, r: Rect, it: &Item, name: &str) {
    if !matches!(it.id, Id::Feed(_)) {
        let s = ui.spot(r, &tr("Done: {}").replace("{}", name), soft(r.w), Act::Cal(Diary::Tick(it.id, it.day)));
        s.role = Role::Toggle(it.done);
    }
}
/// Words that are done with have a line through them.
fn struck(ui: &Ui, s: &str, r: Rect, size: f32, weight: u16, done: bool, color: Color) {
    ui.text(s, r, size, weight, if done { ui.c.faint } else { color });
    if done {
        let w = ui.p.measure(s, size, weight).min(r.w);
        ui.p.fill(rect(r.x, (r.cy() + size * 0.08).round(), w, 1.0), 0.5, ui.c.faint);
    }
}
fn held(st: &State, it: &Item) -> bool {
    st.cal.held.is_some_and(|h| h.id == it.id && h.day == it.day && h.to.is_some())
}
fn faded(c: Color, by: f32) -> Color {
    c.alpha(c.a * by)
}

/// Something without a place on the clock, above the hours.
fn chip(ui: &mut Ui, r: Rect, it: &Item, size: f32) {
    let (st, c) = (ui.st, ui.c);
    let name = title(st, it.id);
    let light = if held(st, it) { 0.4 } else { 1.0 };
    ui.begin(("chip", it.day.days(), name), r);
    let color = c.tag(it.color);
    ui.p.fill(r, 6.0, color.alpha(if it.done { 0.1 } else { 0.2 } * light));
    let mut a = r.inset(7.0, 0.0);
    if r.h > 20.0 {
        let x = a.cut_left(12.0);
        ring(ui, x.cx(), x.cy(), 6.0, it);
        a.cut_left(7.0);
    }
    struck(ui, name, a, size, 500, it.done, faded(c.text, light));
    ui.end();
    ui.spot(r, name, 6.0, Act::Cal(Diary::Open(it.id, it.day))).detail = tr("All day").into();
}
fn whole_days(ui: &mut Ui, mut a: Rect, all: &[&Item], day: Date) {
    let c = ui.c;
    ui.strip("whole days", day.days(), (FROM_DAY, 0.0), |ui| {
        for (k, it) in all.iter().take(FEW).enumerate() {
            let mut r = a.cut_top(CHIP);
            a.cut_top(4.0);
            let more = all.len() - FEW.min(all.len());
            if k + 1 == FEW && more > 0 {
                let text = format!("+{more}");
                let m = r.cut_right(40.0);
                r.cut_right(4.0);
                ui.part("more", m, |ui| {
                    ui.p.fill(m, 6.0, c.track);
                    ui.center(&text, m, 11.5, 600, c.dim);
                });
                ui.spot(m, tr("Show the day as a list"), 6.0, Act::Cal(Diary::Hours(false)));
            }
            chip(ui, r, it, 12.0);
        }
    });
}

/// What has a time, where that is. Things at the same time stand side by side.
fn blocks(ui: &mut Ui, a: Rect, d: Date, items: &[Item], small: bool, y: &dyn Fn(i64) -> f32) {
    let (st, c) = (ui.st, ui.c);
    let timed: Vec<&Item> = items.iter().filter(|i| i.timed()).collect();
    // Where an hour is low, more of them make up one line.
    let line = if small { 14.0 } else { 17.0 };
    let least = ((line + 5.0) / (y(3600) - y(0)) * 3600.0) as i64;
    let spans: Vec<(i64, i64)> = timed.iter().map(|i| clip(i, d, least.max(LEAST))).collect();
    for ((it, (from, to)), (at, of)) in timed.iter().zip(&spans).zip(diary::columns(&spans)) {
        let w = (a.w + 2.0) / of as f32;
        let r = rect(a.x + at as f32 * w, y(*from) + 0.5, w - 2.0, y(*to) - y(*from) - 1.5);
        let (name, color) = (title(st, it.id), c.tag(it.color));
        let away = held(st, it);
        ui.begin(("block", it.day.days(), name), r);
        let q = 7.0f32.min(r.h / 2.0);
        // The lines of the hours end where it begins.
        ui.p.fill(r, q, c.solid);
        ui.p.fill(r, q, faded(color, if away || it.done { 0.1 } else { 0.24 }));
        // One's own have a ring to tick, and those of a calendar out there a bar.
        let mut t = rect(r.x + 7.0, r.y, r.w - 10.0, r.h);
        let wide = !small && r.w > 90.0;
        if matches!(it.id, Id::Feed(_)) || !wide {
            ui.p.fill(rect(r.x + 3.0, r.y + 3.0, 2.5, r.h - 6.0), 1.25, faded(color, if it.done { 0.5 } else { 1.0 }));
            t = rect(r.x + 9.0, r.y, r.w - 11.0, r.h);
        }
        let two = r.h >= line * 2.0 + 4.0;
        let mut first = if two { rect(t.x, r.y + 4.0, t.w, line) } else { rect(t.x, r.y, t.w, r.h) };
        let mut tick = None;
        if wide && !matches!(it.id, Id::Feed(_)) {
            let x = first.cut_left(13.0);
            ring(ui, x.cx(), first.cy(), 6.5, it);
            tick = Some(rect(r.x + 1.0, first.cy() - 12.0, 24.0, 24.0));
            first.cut_left(7.0);
        }
        let size = if small { 10.5 } else { 12.5 };
        let ink = faded(c.text, if away { 0.5 } else { 1.0 });
        let time = span(st, it.start, it.end);
        if !two && !small {
            // Beside it, if both have room.
            let (tw, nw) = (ui.p.measure(&time, 11.0, 400), ui.p.measure(name, size, 600));
            if nw + tw + 14.0 < first.w {
                ui.right(&time, first.inset(4.0, 0.0), 11.0, 400, c.dim);
            }
        }
        // A single letter says less than the colour alone.
        if first.w > 26.0 {
            let most = if two { ((r.h - 6.0) / line) as usize } else { 1 };
            for (k, s) in broken(ui.p.shared(), name, first.w, size, 600, most.min(3)).iter().enumerate() {
                struck(ui, s, first.offset(0.0, k as f32 * line), size, 600, it.done, ink);
                t.y = first.y + (k + 1) as f32 * line;
            }
            if two && t.y + line <= r.bottom() - 1.0 {
                ui.text(&time, rect(first.x, t.y, t.right() - first.x, line), size - 1.0, 400, faded(c.dim, if it.done { 0.6 } else { 1.0 }));
            }
        }
        ui.end();
        let s = ui.spot(r, name, q, Act::Cal(Diary::Open(it.id, it.day)));
        s.detail = time;
        if let Some(t) = tick {
            tick_spot(ui, t, it, name);
        }
    }
    // Where it would go.
    if let Some((h, t)) = st.cal.held.and_then(|h| Some((h, if let Some(Drop::At(t)) = h.to { t } else { return None }))).filter(|x| Date::of(x.1) == d) {
        let (len, color) = match h.id {
            Id::Own(i) => st.own.get(i).map_or((0, 0), |e| (e.minutes.clamp(0, 1440) * 60, e.color)),
            _ => (0, 0),
        };
        let from = (t - d.at(0)).min(DAY - LEAST);
        let r = rect(a.x, y(from) + 0.5, a.w, y((from + len.max(LEAST)).min(DAY)) - y(from) - 1.5);
        ui.plate("ghost", r, 7.0, c.tag(color).alpha(0.5));
        ui.begin("ghost", r);
        ui.live();
        ui.text(&st.clock(minutes(t)), rect(r.x + 8.0, r.y, r.w - 10.0, r.h.min(22.0)), if small { 10.5 } else { 12.0 }, 600, c.text);
        ui.end();
    }
}

/// The one line that adds something, and what it has understood so far.
fn add(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let on = st.field == Some(Field::Add);
    ui.plate("entry field", r, inner(ROUND, EDGE), if on { c.picked() } else { c.well });
    let mut a = r.inset(14.0, 0.0);
    let s = ui.spot(r, tr("Add to the calendar"), CARD, Act::Field(Field::Add));
    s.role = Role::Field;
    s.glow = None;
    let known = understood(st);
    let mut right = rect(a.x, a.y, a.w + 6.0, a.h);
    if let Some((text, _, act)) = &known {
        let w = (ui.p.measure(text, 12.5, 600).ceil() + 24.0).min(a.w * 0.5);
        let q = right.cut_right(w).center(w, 28.0);
        ui.plate("pill", q, inner(inner(ROUND, EDGE), 8.0).max(9.0), c.accent.alpha(0.16));
        ui.begin("pill", q);
        ui.live();
        ui.center(text, q.inset(8.0, 0.0), 12.5, 600, c.accent);
        ui.end();
        if let Some(d) = act {
            let label = if *d == Diary::Loose(true) { tr("Leave it without a day") } else { tr("Put it on this day") };
            let s = ui.spot(q, label, 9.0, Act::Cal(*d));
            s.tip = Some(label.into());
            s.detail = text.clone();
        }
        right.cut_right(4.0);
    }
    let bell = st.cfg.calendar.bell;
    // A bell needs a time.
    let off = known.as_ref().is_some_and(|k| !k.1);
    let b = right.cut_right(30.0).center(30.0, 30.0);
    let (glyph, color) = if bell && !off { (g::BELL, c.accent) } else { (BELL_OFF, if off { faded(c.faint, 0.6) } else { c.dim }) };
    ui.part("bell", b, |ui| ui.p.icon(glyph, b, 15.0, color));
    let label = tr("Remind me {} before").replace("{}", &format!("{}\u{a0}{}", crate::calendar::EARLY, tr("min")));
    let s = ui.spot(b, &label, soft(30.0), Act::Cal(Diary::Bell));
    (s.role, s.tip, s.off) = (Role::Toggle(bell), Some(label), off);
    let icon = a.cut_left(18.0);
    ui.part("entry sign", icon, |ui| ui.p.icon(g::ADD, icon, 15.0, c.dim));
    a.cut_left(8.0);
    let a = rect(a.x, a.y, b.x - a.x - 6.0, a.h);
    ui.begin("entry field", a);
    ui.live();
    let hints = [tr("Dentist 16:00, gym every Monday 18:30…"), tr("Dentist tomorrow 16:00…"), tr("Add")];
    let hint = hints.into_iter().find(|h| ui.p.measure(h, 13.5, 400) <= a.w).unwrap_or("");
    ui.edit(a, Field::Add, hint, 13.5);
    ui.end();
}

/// The heading of the chosen day.
fn the_day(ui: &mut Ui, r: Rect, items: &[Item]) {
    let (st, c) = (ui.st, ui.c);
    let mut a = rect(r.x + 8.0, r.y + 6.0, r.w - 10.0, 44.0);
    ui.icon_button(a.cut_right(30.0).center(30.0, 30.0).offset(0.0, -6.0), SHRINK, tr("Make the calendar small again"), Act::Cal(Diary::Shrink));
    a.cut_right(2.0);
    if let Some((_, day)) = st.cal.open {
        let b = a.cut_left(28.0).center(28.0, 30.0).offset(0.0, -6.0);
        ui.back(b, tr("Back"), Act::Cal(Diary::Back));
        let t = rect(a.x, b.y, a.w, b.h);
        let text = capital(&long_date(day));
        return ui.part("entry of", t, |ui| ui.text(&text, t, TITLE, 600, c.text));
    }
    let hours = st.cfg.calendar.hours;
    let (glyph, label) = if hours { (LIST, tr("Show the day as a list")) } else { (g::CLOCK, tr("Show the day by the hour")) };
    ui.icon_button(a.cut_right(30.0).center(30.0, 30.0).offset(0.0, -6.0), glyph, label, Act::Cal(Diary::Hours(!hours)));
    a.cut_right(6.0);
    let (top, sub) = (rect(a.x, a.y - 2.0, a.w, 26.0), rect(a.x, a.y + 24.0, r.right() - a.x, 18.0));
    let name = capital(&weekday_day(st.day));
    ui.part("day", top, |ui| ui.text(&name, top, 20.0, 600, c.text));
    if let Some(b) = &st.cal.before {
        let w = ui.p.measure(b.says, 12.5, 400).ceil();
        ui.part("before", rect(sub.x, sub.y, w, sub.h), |ui| ui.text(b.says, sub, 12.5, 400, c.dim));
        let u = ui.p.measure(tr("Undo"), 12.5, 600).ceil();
        let q = rect(sub.x + w + 10.0, sub.y, u, sub.h);
        ui.part("undo", q, |ui| ui.text(tr("Undo"), q, 12.5, 600, c.accent));
        ui.spot(q.inset(-7.0, -3.0), tr("Undo"), 8.0, Act::Cal(Diary::Undo)).tip = Some("Ctrl + Z".into());
        return;
    }
    let text = about(st, items, st.day);
    ui.part("about", sub, |ui| ui.text(&text, sub, 12.5, 400, c.dim));
}

// The scrolled part: the day as a list, by the hour, or one entry of it.

fn tall(st: &State, sh: &Shared, w: f32, items: &[Item]) -> f32 {
    if let Some((id, _)) = st.cal.open {
        return entry_height(st, sh, w, id);
    }
    if st.cfg.calendar.hours {
        return HOUR * 24.0 + 20.0;
    }
    let list = if items.is_empty() { 0.0 } else { items.iter().map(|i| Row::new(st, sh, w, i).height()).sum::<f32>() + 8.0 + 10.0 };
    let tasks = if st.cfg.home.todo { LABEL + loose(st).len() as f32 * TASK + if loose(st).is_empty() { 0.0 } else { 8.0 } } else { 0.0 };
    list + tasks
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let a = ui.p.area();
    if let Some((id, day)) = st.cal.open {
        return entry(ui, a, id, day);
    }
    let days = days(st, st.day, 1);
    if st.cfg.calendar.hours {
        by_the_hour(ui, a, days.on(st.day));
    } else {
        list(ui, a, days.on(st.day));
    }
}

/// Nothing on that day, and nothing without one.
fn idle(st: &State, items: &[Item]) -> bool {
    items.is_empty() && st.cal.open.is_none() && !st.cfg.calendar.hours && loose(st).is_empty()
}
fn list(ui: &mut Ui, mut a: Rect, items: &[Item]) {
    let (st, c) = (ui.st, ui.c);
    if idle(st, items) && a.h >= 220.0 {
        use crate::logo::{still, Still, STILL_SIZE};
        let r = rect(a.x, a.y + LABEL, a.w, a.h - LABEL * 1.6).center(STILL_SIZE.0 * 2.0, STILL_SIZE.1 * 2.0);
        ui.part("rest", r, |ui| still(ui.p, Still::Whole, r));
    }
    if !items.is_empty() {
        let all: Vec<Row> = items.iter().map(|i| Row::new(st, ui.p.shared(), a.w, i)).collect();
        let card = a.cut_top(all.iter().map(Row::height).sum::<f32>() + 8.0);
        a.cut_top(10.0);
        ui.row_card("entries", card, ROUND, c.card);
        let mut rows = card.inset(0.0, 4.0);
        ui.strip("plan", st.day.days(), (FROM_DAY, 0.0), |ui| {
            for (n, (it, of)) in items.iter().zip(all).enumerate() {
                let r = rows.cut_top(of.height());
                if n > 0 {
                    ui.part(("line", n), rect(r.x + 48.0, r.y, r.w - 64.0, 1.0), |ui| ui.p.fill(rect(r.x + 48.0, r.y, r.w - 64.0, 1.0), 0.0, c.line));
                }
                row(ui, r, it, of);
            }
        });
    }
    if !st.cfg.home.todo {
        return;
    }
    let all = loose(st);
    let card = a.cut_top(LABEL + all.len() as f32 * TASK + if all.is_empty() { 0.0 } else { 8.0 });
    let over = st.cal.held.is_some_and(|h| h.to == Some(Drop::Loose));
    ui.row_card("loose", card, ROUND, c.card);
    if over {
        ui.plate("drop", card, ROUND, c.accent.alpha(0.14));
    }
    if st.cal.held.is_some() {
        ui.spot(card, tr("To do"), 0.0, Act::Cal(Diary::Shelf)).glow = None;
    }
    let mut a = card;
    let top = a.cut_top(LABEL);
    let t = rect(top.x + 18.0, top.y, top.w - 60.0, top.h);
    ui.part("to do", t, |ui| ui.text(tr("To do"), t, 12.5, 600, c.dim));
    let b = rect(top.right() - 42.0, top.cy() - 14.0, 28.0, 28.0);
    ui.icon_button(b, g::ADD, tr("Add something without a day"), Act::Cal(Diary::Loose(true)));
    for i in all {
        let r = a.cut_top(TASK);
        let t = &st.todos[i];
        let it = Item { id: Id::Todo(i), day: t.day, start: 0, end: 0, all_day: true, color: t.color, done: t.done, rings: false };
        ui.begin(("task", &t.text), r);
        ring(ui, r.x + 25.0, r.cy(), 8.5, &it);
        let away = if held(st, &it) { 0.4 } else { 1.0 };
        struck(ui, &t.text, rect(r.x + 48.0, r.y, r.w - 64.0, r.h), 13.5, 500, t.done, faded(c.text, away));
        ui.end();
        ui.spot(r.inset(6.0, 1.0), &t.text, 12.0, Act::Cal(Diary::Open(it.id, it.day)));
        tick_spot(ui, rect(r.x + 10.0, r.cy() - 15.0, 30.0, 30.0), &it, &t.text);
    }
}
/// Breaks a text into so many lines at most. The last one takes what is left, and ends in an ellipsis if that is too much.
fn broken(sh: &Shared, s: &str, w: f32, size: f32, weight: u16, most: usize) -> Vec<String> {
    let fits = |s: &str| sh.measure(s, size, weight, None).0 <= w;
    let (mut out, mut rest) = (vec![], s.trim());
    while out.len() + 1 < most && !fits(rest) {
        let ends = rest.match_indices(' ').map(|m| m.0);
        let Some(at) = ends.clone().take_while(|i| fits(&rest[..*i])).last().or(ends.clone().next()) else { break };
        out.push(rest[..at].to_string());
        rest = rest[at..].trim_start();
    }
    out.push(rest.to_string());
    out
}
/// What a row of the list says, broken into lines.
struct Row {
    name: Vec<String>,
    /// At its end.
    time: String,
    sub: String,
}
impl Row {
    fn new(st: &State, sh: &Shared, w: f32, it: &Item) -> Row {
        let time = match it.id {
            Id::Todo(_) => String::new(),
            _ if it.all_day => String::new(),
            // It began the day before.
            _ if it.start < st.day.at(0) => tr("until {}").replace("{}", &st.clock(minutes(it.end))),
            _ => st.clock(minutes(it.start)),
        };
        let bell = if it.rings && !it.done { 24.0 } else { 0.0 };
        let end = if time.is_empty() { 0.0 } else { sh.measure(&time, 13.0, 500, None).0.ceil() + 11.0 };
        Row { name: broken(sh, title(st, it.id), w - 64.0 - bell - end, 14.0, 600, 2), time, sub: under(st, it) }
    }
    fn height(&self) -> f32 {
        match (self.name.len() > 1, self.sub.is_empty()) {
            (false, _) => ROW,
            (true, true) => ROW + 4.0,
            (true, false) => ROW + MORE,
        }
    }
}
/// The second line of a row: where it is, and how often.
fn under(st: &State, it: &Item) -> String {
    let all = if it.all_day && !matches!(it.id, Id::Todo(_)) { tr("All day") } else { "" };
    [all, &more(st, it)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}
fn more(st: &State, it: &Item) -> String {
    match it.id {
        Id::Feed(i) => {
            let e = &st.events[i];
            let strange = if e.unknown_zone.is_some() { tr("Time zone unknown") } else { "" };
            [strange, &e.place].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
        }
        Id::Own(i) => {
            let e = &st.own[i];
            let end = if e.minutes > 0 && !e.all_day { tr("until {}").replace("{}", &st.clock(minutes(it.end))) } else { String::new() };
            let again = match often(e.repeat) {
                s if end.is_empty() && !e.all_day => s,
                s => s.to_lowercase(),
            };
            [end, again].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
        }
        Id::Todo(i) if !it.done && st.todos[i].day < it.day => tr("since {}").replace("{}", &day_month(st.todos[i].day)),
        Id::Todo(_) => String::new(),
    }
}
fn row(ui: &mut Ui, r: Rect, it: &Item, Row { name: lines, time, sub }: Row) {
    let (st, c) = (ui.st, ui.c);
    let name = title(st, it.id);
    ui.begin(("row", it.day.days(), name), r);
    let away = if held(st, it) { 0.4 } else { 1.0 };
    let past = it.timed() && it.end.max(it.start) < st.now;
    ring(ui, r.x + 25.0, r.cy(), 9.5, it);
    let mut a = rect(r.x + 48.0, r.y, r.w - 64.0, r.h);
    if !time.is_empty() {
        let w = ui.p.measure(&time, 13.0, 500).ceil();
        let t = a.cut_right(w + 1.0);
        ui.right(
            &time,
            t,
            13.0,
            500,
            if it.done {
                c.faint
            } else if past {
                c.dim
            } else {
                faded(c.text, 0.9 * away)
            },
        );
        a.cut_right(10.0);
    }
    if it.rings && !it.done {
        ui.p.icon(g::BELL, a.cut_right(16.0), 13.0, if past { c.faint } else { c.accent });
        a.cut_right(8.0);
    }
    let ink = faded(if past { c.dim } else { c.text }, away);
    let below = if sub.is_empty() { 0.0 } else { 17.0 };
    let mut words = a.center(a.w, lines.len() as f32 * MORE + below);
    for s in &lines {
        struck(ui, s, words.cut_top(MORE), 14.0, 600, it.done, ink);
    }
    if below > 0.0 {
        ui.text(&sub, words, 12.0, 400, if it.done { c.faint } else { c.dim });
    }
    ui.end();
    let mut detail = vec![time, sub];
    if it.rings {
        detail.push(tr("Rings").into());
    }
    detail.retain(|d| !d.is_empty());
    ui.spot(r.inset(6.0, 2.0), name, 14.0, Act::Cal(Diary::Open(it.id, it.day))).detail = detail.join(", ");
    tick_spot(ui, rect(r.x + 9.0, r.cy() - 16.0, 32.0, 32.0), it, name);
}

fn by_the_hour(ui: &mut Ui, a: Rect, items: &[Item]) {
    let (st, c) = (ui.st, ui.c);
    let day = st.day;
    let zero = a.y + 10.0;
    let grid = rect(a.x + NAMED, zero, a.w - NAMED - 4.0, HOUR * 24.0);
    let here = (day == st.today()).then(|| st.now - day.at(0));
    let y = |secs: i64| zero + secs as f32 / 3600.0 * HOUR;
    for h in 0..=24 {
        let y = y(h * 3600);
        let r = rect(a.x, y - 8.0, a.w - 4.0, 16.0);
        // The time it is stands in the place of an hour that is too near.
        let hidden = here.is_some_and(|n| (n - h * 3600).abs() < 900);
        ui.part(("hour", h), r, |ui| {
            ui.p.fill(rect(grid.x, y, grid.w, 1.0), 0.0, c.line.alpha(c.line.a * 0.8));
            if h < 24 && !hidden {
                ui.right(&hour(st, h), rect(a.x, r.y, NAMED - 9.0, 16.0), 11.0, 400, c.faint);
            }
        });
    }
    let s = ui.spot(grid, &long_date(day), 0.0, Act::Cal(Diary::At(day, 0, 1440)));
    s.glow = None;
    ui.strip("plan", day.days(), (FROM_DAY, 0.0), |ui| blocks(ui, rect(grid.x + 3.0, grid.y, grid.w - 3.0, grid.h), day, items, false, &y));
    if let Some(n) = here {
        let y = y(n);
        let t = rect(a.x, y - 8.0, NAMED - 9.0, 16.0);
        ui.part("time", t, |ui| ui.right(&st.clock(minutes(st.now)), t, 11.0, 600, c.bad));
        now_line(ui, grid.x, grid.right(), y);
    }
}

// One entry.

/// Buttons one after the other, and in the next line when they do not fit.
fn lines(sh: &Shared, a: Rect, words: &[String]) -> Vec<Rect> {
    let (mut x, mut y) = (a.x, a.y);
    words
        .iter()
        .map(|t| {
            let w = (sh.measure(t, 12.5, 600, None).0.ceil() + 24.0).min(a.w);
            if x > a.x && x + w > a.right() {
                (x, y) = (a.x, y + 36.0);
            }
            let r = rect(x, y, w, 30.0);
            x += w + 6.0;
            r
        })
        .collect()
}
const HEADING: f32 = 28.0;
const CELL: f32 = 32.0;
/// Choices of the same width, as many beside each other as the longest one lets.
fn grid(sh: &Shared, w: f32, all: &[Choice]) -> (usize, f32) {
    let most = all.iter().map(|c| sh.measure(&c.0, 12.5, 600, None).0).fold(0.0, f32::max) + 14.0;
    let n = if (w - 6.0) / 3.0 >= most { 3 } else { 2 };
    (n, all.len().div_ceil(n) as f32 * CELL + 6.0)
}
type Choice = (String, bool, Act);
/// What can be chosen for an entry of one's own: when it rings, and how often it takes place.
fn choices(st: &State, id: Id) -> Vec<(&'static str, Vec<Choice>)> {
    let Id::Own(i) = id else { return vec![] };
    let Some(e) = st.own.get(i) else { return vec![] };
    let before = |m: i64| format!("{m}\u{a0}{}", tr("min"));
    let mut when = vec![(None, tr("Never").to_string())];
    if e.all_day {
        when.extend([(Some(0), tr("That morning").into()), (Some(1440), tr("The day before").into())]);
    } else {
        when.extend([(Some(0), tr("When it begins").to_string()), (Some(10), before(10)), (Some(30), before(30)), (Some(60), tr("1 hour").into()), (Some(1440), tr("1 day").into())]);
    }
    let rings = when.into_iter().map(|(m, t)| (t, e.remind == m, Act::Cal(Diary::Remind(id, m)))).collect();
    let all = [
        (Often::Once, tr("Never")),
        (Often::Daily, tr("Every day")),
        (Often::Weekdays, tr("Every weekday")),
        (Often::Weekly, tr("Every week")),
        (Often::Monthly, tr("Every month")),
        (Often::Yearly, tr("Every year")),
    ];
    // "Every 2 weeks" is shown as what it is.
    let again = all.into_iter().map(|(o, t)| (if o == e.repeat.often && e.repeat.every > 1 { often(e.repeat) } else { t.into() }, o == e.repeat.often, Act::Cal(Diary::Repeat(id, o))));
    vec![(if e.all_day { tr("Reminder") } else { tr("Remind me before") }, rings), (tr("Repeat"), again.collect())]
}
/// What can be taken away, and what that is called.
fn removals(st: &State, id: Id, day: Date) -> Vec<Choice> {
    let del = |t: &str, d: Option<Date>| (t.to_string(), false, Act::Cal(Diary::Delete(id, d)));
    match id {
        Id::Feed(_) => vec![],
        Id::Own(i) if st.own.get(i).is_some_and(|e| e.repeat.on()) => vec![del(tr("Delete on this day"), Some(day)), del(tr("Delete all of them"), None)],
        _ => vec![del(tr("Delete"), None)],
    }
}
/// The meeting somebody can still go into.
fn meeting(st: &State, i: usize) -> Option<&String> {
    st.events.get(i).filter(|e| e.end.max(e.start) >= st.now)?.link.as_ref()
}
const JOIN: f32 = 32.0;
/// What is written about an entry that is not one's own.
fn facts(st: &State, i: usize) -> Vec<(char, String)> {
    let Some(e) = st.events.get(i) else { return vec![] };
    let time = if e.all_day {
        let last = Date::of(e.end.max(e.start + 1) - 1);
        if last > Date::of(e.start) {
            format!("{} – {}", day_month(Date::of(e.start)), day_month(last))
        } else {
            tr("All day").into()
        }
    } else {
        span(st, e.start, e.end)
    };
    let from = match st.calendars.get(e.feed).filter(|n| !n.is_empty()) {
        Some(n) => tr("From the calendar “{}”, where it can be changed").replace("{}", n),
        None => tr("From a calendar you follow, where it can be changed").into(),
    };
    let mut v = vec![(g::CLOCK, time)];
    if let Some(zone) = &e.unknown_zone {
        v.push((g::GLOBE, tr("The calendar names the time zone “{}”, which Windows does not know. The time is the one written there.").replace("{}", zone)));
    }
    if !e.place.is_empty() && meeting(st, i).is_none_or(|_| !e.place.contains("://")) {
        v.push((g::PLACE, e.place.clone()));
    }
    v.push((g::LINK, from));
    v
}
fn entry_height(st: &State, sh: &Shared, w: f32, id: Id) -> f32 {
    let a = rect(0.0, 0.0, w - 36.0, 0.0);
    let rows = |v: &[Choice]| lines(sh, a, &v.iter().map(|c| c.0.clone()).collect::<Vec<_>>()).last().map_or(0.0, |r| r.bottom());
    let sections: f32 = choices(st, id).iter().map(|c| HEADING + grid(sh, a.w, &c.1).1 + 16.0).sum();
    let top = match id {
        Id::Feed(i) => {
            let tall = |t: &str, size, weight| sh.measure(t, size, weight, Some(a.w)).1;
            let facts: f32 = facts(st, i).iter().map(|f| sh.measure(&f.1, 13.0, 400, Some(a.w - 26.0)).1.max(18.0) + 10.0).sum();
            st.events.get(i).map_or(0.0, |e| tall(&e.title, 16.0, 600)) + 14.0 + facts + 8.0 + if meeting(st, i).is_some() { JOIN + 14.0 } else { 0.0 }
        }
        _ => FIELD + 36.0,
    };
    let end = removals(st, id, st.day);
    // One card, and what takes it away below it.
    14.0 + top + sections + HEADING + 34.0 + 14.0 + if end.is_empty() { 0.0 } else { 12.0 + rows(&end) + 4.0 }
}
fn entry(ui: &mut Ui, a: Rect, id: Id, day: Date) {
    let (st, c) = (ui.st, ui.c);
    let end = removals(st, id, day);
    let words = |v: &[Choice]| v.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
    let sh = ui.p.shared();
    let below = lines(sh, rect(0.0, 0.0, a.w - 36.0, 0.0), &words(&end)).last().map_or(0.0, |r| r.bottom() + 16.0);
    let card = rect(a.x, a.y, a.w, entry_height(st, sh, a.w, id) - below);
    ui.row_card("entry", card, ROUND, c.card);
    let mut a = rect(card.x + 18.0, card.y + 14.0, card.w - 36.0, card.h);
    let color = match id {
        Id::Feed(i) => {
            let Some(e) = st.events.get(i) else { return };
            let h = sh.measure(&e.title, 16.0, 600, Some(a.w)).1;
            let r = a.cut_top(h);
            ui.part("name", r, |ui| ui.p.text(&e.title, rect(r.x, r.y, r.w, r.h + 1.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(16.0, 600, c.text, smooth_compose::Align::Left) }));
            a.cut_top(14.0);
            for (glyph, text) in facts(st, i) {
                let h = sh.measure(&text, 13.0, 400, Some(a.w - 26.0)).1.max(18.0);
                let r = a.cut_top(h);
                ui.part(("fact", glyph), r, |ui| {
                    ui.p.icon(glyph, rect(r.x, r.y, 16.0, 18.0), 13.0, c.dim);
                    ui.para(&text, rect(r.x + 26.0, r.y, r.w - 26.0, r.h), 13.0, c.dim);
                });
                a.cut_top(10.0);
            }
            a.cut_top(8.0);
            if let Some(to) = meeting(st, i) {
                let r = a.cut_top(JOIN);
                let w = ui.p.measure(tr("Join"), 13.0, 600).ceil() + 52.0;
                ui.button(rect(r.x, r.y, w, r.h), Some(g::VIDEO), tr("Join"), Kind::Primary, Act::Url(to.clone()));
                a.cut_top(14.0);
            }
            diary::feed_color(&st.cfg.feeds.colors, e.feed)
        }
        _ => {
            let r = a.cut_top(FIELD);
            let f = rect(r.x - 10.0, r.y - 4.0, r.w + 20.0, FIELD);
            let on = st.field == Some(Field::Entry);
            ui.plate(("field", Field::Entry), f, inner(ROUND, 8.0), if on { c.picked() } else { c.well });
            let s = ui.spot(f, tr("What and when"), 12.0, Act::Field(Field::Entry));
            (s.role, s.glow) = (Role::Field, None);
            ui.begin(("field", Field::Entry), f);
            ui.live();
            ui.edit(f.inset(12.0, 0.0), Field::Entry, tr("What and when"), 14.0);
            ui.end();
            // What Enter would make of it, or when it is.
            let r = a.cut_top(36.0);
            let new = st.rewritten(id, day, st.draft(Field::Entry));
            let text = match (&new, id) {
                (Some(Added::Event(e)), _) => when(st, e),
                (Some(Added::Todo { day: d, named, .. }), Id::Todo(i)) if *named || st.todos.get(i).is_some_and(|t| !t.loose) => near(st, *d),
                (Some(_), _) => tr("Any day").into(),
                // The field says when. What it cannot say is on which day, or how often.
                (None, Id::Own(i)) => st.own.get(i).map_or(String::new(), |e| if e.repeat.on() { often(e.repeat) } else { near(st, day) }),
                (None, Id::Todo(i)) => st.todos.get(i).map_or(String::new(), |t| if t.loose { tr("Any day").into() } else { near(st, t.day) }),
                _ => String::new(),
            };
            let mut t = rect(r.x + 2.0, r.y - 2.0, r.w - 2.0, 30.0);
            if new.is_some() {
                let w = ui.p.measure(tr("Save"), 12.5, 600).ceil() + 24.0;
                ui.button(t.cut_right(w).center(w, 26.0).offset(8.0, 2.0), None, tr("Save"), Kind::Primary, Act::Cal(Diary::Save));
                t.cut_right(4.0);
            }
            ui.begin("when", t);
            ui.live();
            ui.text(&text, t, 12.5, 500, if new.is_some() { c.accent } else { c.dim });
            ui.end();
            match id {
                Id::Own(i) => st.own.get(i).map_or(0, |e| e.color),
                Id::Todo(i) => st.todos.get(i).map_or(0, |t| t.color),
                _ => 0,
            }
        }
    };
    for (n, (name, all)) in choices(st, id).into_iter().enumerate() {
        let h = a.cut_top(HEADING);
        ui.part(("heading", n), h, |ui| ui.text(name, rect(h.x, h.y, h.w, 24.0), 12.5, 600, c.dim));
        let (across, h) = grid(sh, a.w, &all);
        let well = a.cut_top(h);
        ui.plate(("well", n), well, 12.0, c.well);
        let mut rows = well.inset(3.0, 3.0);
        let cells: Vec<Rect> = (0..all.len().div_ceil(across)).flat_map(|_| rows.cut_top(CELL).columns(across, 0.0)).map(|r| r.inset(0.0, 1.0)).collect();
        let was = ui.enter(("choices", n));
        ui.choices(well, &cells[..all.len()], &all);
        ui.leave(was);
        a.cut_top(16.0);
    }
    let h = a.cut_top(HEADING);
    let feed = matches!(id, Id::Feed(_));
    let name = if feed { tr("Colour of this calendar") } else { tr("Colour") };
    ui.part("colour", h, |ui| ui.text(name, rect(h.x, h.y, h.w, 24.0), 12.5, 600, c.dim));
    // The accent is for what is one's own.
    let from = feed as u8;
    for (k, n) in (from..diary::COLORS as u8).enumerate() {
        let r = rect(a.x - 4.0 + k as f32 * 38.0, a.y, 32.0, 32.0);
        if n == color {
            ui.light("chosen colour", rect(a.x, a.y, a.w, 32.0), r, 16.0, c.picked());
        }
        ui.part(("colour", n), r.inset(6.0, 6.0), |ui| ui.p.circle(r.cx(), r.cy(), 8.0, c.tag(n)));
        ui.spot(r, &tr("Colour {}").replace("{}", &(k + 1).to_string()), 16.0, Act::Cal(Diary::Color(id, n))).role = Role::Radio(n == color);
    }
    let foot = rect(card.x + 6.0, card.bottom() + 12.0, card.w - 12.0, 40.0);
    for (r, (label, _, act)) in lines(sh, rect(foot.x, foot.y, foot.w - 24.0, 0.0), &words(&end)).into_iter().zip(end) {
        ui.part(("remove", mark(&label)), r, |ui| ui.center(&label, r, 12.5, 600, c.bad));
        ui.spot(r, &label, 12.0, act);
    }
}

/// The quiet sign beside the small month that opens the large one.
pub fn sign(ui: &mut Ui, r: Rect) {
    let c = ui.c;
    ui.part("grow", r, |ui| ui.p.icon(GROW, r, 12.0, c.dim));
    let label = tr("Open the large calendar");
    ui.spot(r, label, soft(r.w), Act::Cal(Diary::Grow(ui.st.day))).tip = Some(label.into());
}
