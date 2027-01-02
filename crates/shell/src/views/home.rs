//! The panel of the clock: the time, the month, and one line that says what comes next. Clicking a day puts what there is on
//! that day in the place of the line. The player that opens from the music is here too.
use super::bar::music_color;
use super::calendar;
use crate::calendar::Diary;
use crate::clock::course::Sky;
use crate::clock::{self, Clock, Look as Dress, Says};
use crate::state::*;
use crate::ui::*;
use smooth_core::config::Face;
use smooth_core::date::{countdown, minutes, part, Date, Part};
use smooth_core::diary::Id;
use smooth_core::i18n::{capital, long_date, month_year, plural, tr, weekday_day, weekday_short};
use smooth_core::moment::Moment;
use smooth_core::tips::Tip;
use smooth_core::{inner, rect, sun, Rect};
use smooth_platform as os;

/// The panel lies: the clock on the left, the month on the right. It is as large as this whatever the face, whatever is
/// planned and whether a day is open, and the clock has so much of its width.
const LYING: (f32, f32) = (680.0, 318.0);
const SHARE: f32 = 0.537;
/// Where a screen is too narrow for that the month is under the clock, and this is how wide it is at most and how high the
/// clock would like to be, and has to be.
const STANDING: f32 = 440.0;
const ABOVE: (f32, f32) = (250.0, 120.0);
/// Around the month: left, above, right.
const AROUND: (f32, f32, f32) = (14.0, 12.0, 16.0);
/// The month: its name with the arrows, the names of the days, and always six weeks, so that nothing in it ever moves.
const HEAD: f32 = 36.0;
const NAMES: f32 = 22.0;
const WEEK: f32 = 31.0;
const WEEKS: f32 = 6.0;
/// The line under the month, with the hairline over it: what comes next, and the ways to a session and to what was copied.
const LINE: f32 = 62.0;
/// Each of those two, and how large the ring is around the one while a session runs.
const KEY: f32 = 30.0;
const RING: f32 = 11.0;
/// The chosen day: its name, a row of it, the field, and the air around them.
const NAME: f32 = 34.0;
const PLAN: f32 = 30.0;
const ADD: f32 = 36.0;
const AIR: f32 = 7.0;
const END: f32 = 14.0;
/// How far the light of a row reaches past its words.
const REACH: f32 = 8.0;
/// How far the next month comes from.
const STEP: f32 = 64.0;
/// So many days ahead something is still what comes next.
const AHEAD: usize = 7;

/// Where everything is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Plan {
    size: (f32, f32),
    /// All that the clock may use, up to the edge of the panel.
    clock: Rect,
    /// The month, or what is left of it while a day is open.
    month: Rect,
    /// How high a week of it is.
    week: f32,
    /// Under it: the line, or the day.
    foot: Rect,
}
pub(super) fn next(st: &State) -> Option<(i64, Id)> {
    calendar::upcoming(st, AHEAD)
}
fn rows(st: &State) -> usize {
    st.agenda(st.day).len() + if st.cfg.home.todo { st.todo_on(st.day).len() } else { 0 }
}
fn plan(st: &State, ctx: Ctx) -> Plan {
    let room = (ctx.w - 24.0, ctx.h - 24.0);
    let lies = room.0 >= LYING.0;
    let days = LYING.1 - AROUND.1;
    let (w, h, clock) = if lies {
        let h = LYING.1.min(room.1);
        (LYING.0, h, rect(0.0, 0.0, (LYING.0 * SHARE).round(), h))
    } else {
        let w = STANDING.min(room.0);
        let above = (room.1 - days).clamp(ABOVE.1, ABOVE.0);
        (w, (above + days).min(room.1), rect(0.0, 0.0, w, above))
    };
    let mut a = if lies { rect(clock.right(), 0.0, w - clock.w, h) } else { rect(0.0, clock.h, w, h - clock.h) };
    if lies {
        a.cut_top(AROUND.1);
        a.cut_left(AROUND.0);
    } else {
        a.cut_left(AROUND.2);
        a.cut_top(AROUND.1 / 3.0);
    }
    a.cut_right(AROUND.2);
    let week = ((a.h - HEAD - NAMES - LINE) / WEEKS).max(20.0);
    let week = if st.cal.chosen { week.min(WEEK) } else { week };
    let month = a.cut_top(HEAD + NAMES + week * if st.cal.chosen { 1.0 } else { WEEKS });
    Plan { size: (w, h), clock, month, week, foot: a }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    plan(st, ctx).size
}
/// Where the wheel turns the month.
pub fn month_at(st: &State, ctx: Ctx) -> Rect {
    plan(st, ctx).month
}

/// The cross that takes a row away. It shows while the pointer or the keyboard is on the row, whose place is the last spot.
pub(super) fn cross(ui: &mut Ui, right: f32, y: f32, label: &str, act: Act) {
    let of = ui.out.spots.len() - 1;
    ui.spot(rect(right - 21.0, y - 13.0, 26.0, 26.0), label, soft(26.0), act);
    ui.out.reveals.push(Reveal { of, at: of + 1, glyph: g::CLOSE, look: Look::Plain });
}
/// Words that do something, without the shape of a button.
pub(super) fn link(ui: &mut Ui, right: f32, y: f32, h: f32, text: &str, act: Act) {
    let w = ui.p.measure(text, 12.0, 400).ceil();
    let r = rect(right - w, y, w, h);
    ui.part(("link", text), r, |ui| ui.right(text, r, 12.0, 400, ui.c.dim));
    ui.spot(rect(r.x - 6.0, r.cy() - 11.0, w + 12.0, 22.0), text, 9.0, act);
}

fn hairline(ui: &mut Ui, a: &mut Rect) {
    let l = a.cut_top(1.0);
    ui.plate("hairline", rect(l.x + 10.0, l.y, l.w - 20.0, 1.0), 0.0, ui.c.line);
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let p = plan(st, ui.ctx);
    the_clock(ui, st.cfg.home.face, p.clock);
    month(ui, p.month, p.week);
    if st.cal.chosen {
        the_day(ui, p.foot);
    } else {
        coming(ui, p.foot);
    }
}
fn today(st: &State) -> String {
    capital(&long_date(st.today()))
}
/// The town the weather is for, if somebody has chosen one that can be on this clock, or else the city of the time zone.
fn place(st: &State) -> sun::Place {
    let far = |lon: f64| (lon - st.place.1 + 180.0).rem_euclid(360.0) - 180.0;
    st.cfg.weather.town.as_ref().map(|t| (t.lat, t.lon)).filter(|t| far(t.1).abs() < 30.0).unwrap_or(st.place)
}
/// Where the sun is on its way, and what is said about it.
fn sky(st: &State) -> Sky {
    let now = os::util::from_local(st.now - st.now.rem_euclid(60));
    let is = sun::course(place(st), now);
    let at = |t: i64| st.clock(minutes(os::util::to_local(t)));
    let rest = smooth_core::i18n::span((is.to - now).max(60));
    Sky {
        place: place(st),
        is,
        // As the clock on the wall counts now, whatever it does until then.
        from: (is.from + st.now - st.now.rem_euclid(60) - now).rem_euclid(86400) as f32,
        moon: sun::moon(now) as f32,
        ends: if is.whole { None } else { Some((at(is.from), at(is.to))) },
        left: match (is.whole, is.up) {
            (true, true) => tr("The sun does not set").into(),
            (true, false) => tr("The sun does not rise").into(),
            (_, true) => tr("{} of sun left").replace("{}", &rest),
            (_, false) => tr("Sun in {}").replace("{}", &rest),
        },
    }
}
fn says(st: &State, face: Face) -> Says {
    let now = st.today();
    Says {
        date: today(st),
        day: (capital(&weekday_day(now)), smooth_core::i18n::month_after(now.m).to_string()),
        week: (tr("week").into(), now.week().to_string()),
        sky: (face == Face::Course).then(|| sky(st)),
        tip: (st.tip == Some(Tip::Faces) && face == Face::Dial).then(|| (tr("right click").into(), tr("ten faces").into())),
        half: (!st.h24()).then(|| if minutes(st.now) < 720 { "AM" } else { "PM" }.into()),
    }
}
/// A face as it is in the panel, in the settings where it is chosen: as large as fits into `r`.
pub fn sample(ui: &mut Ui, face: Face, r: Rect, corner: f32) {
    let (st, says) = (ui.st, says(ui.st, face));
    let zoom = r.h / LYING.1;
    if ui.staged {
        ui.out.clock = Some(Clock { face, r, says, set: st.clock_set, zoom, corner });
    } else {
        let c = ui.c;
        ui.p.within(r, corner);
        ui.p.small(r, zoom, |p| clock::draw(p, face, p.area(), &Dress::new(&c, &says, st.h24(), false), Moment::new(st.now, 0)));
        ui.p.out();
    }
}
/// The same as a picture, whatever is on the page.
pub fn still(ui: &mut Ui, face: Face, r: Rect, corner: f32) {
    let was = std::mem::replace(&mut ui.staged, false);
    sample(ui, face, r, corner);
    ui.staged = was;
}
/// How wide that is for its height.
pub const SHAPE: f32 = LYING.0 * SHARE / LYING.1;
fn the_clock(ui: &mut Ui, face: Face, r: Rect) {
    let (st, now, says) = (ui.st, ui.st.today(), says(ui.st, face));
    let sky_words = says.sky.as_ref().map(|s| s.left.clone());
    if ui.staged {
        ui.out.clock = Some(Clock { face, r, says, set: st.clock_set, zoom: 1.0, corner: 0.0 });
    } else {
        // In a picture there is no glass that cuts the corners.
        let all = ui.p.area();
        ui.p.within(all, super::radius(&ui.c, &What::Home, all.h));
        clock::draw(ui.p, face, r, &Dress::new(&ui.c, &says, st.h24(), false), Moment::new(st.now, 0));
        ui.p.out();
    }
    if st.tip == Some(Tip::Faces) {
        st.tip_fits.set(true);
    }
    let s = ui.spot(r, tr("Clock"), 0.0, Act::None);
    s.detail = format!("{}, {}", st.clock(minutes(st.now)), long_date(now));
    if let Some(sky) = sky_words {
        s.detail = format!("{}, {sky}", s.detail);
    }
    (s.glow, s.alt) = (None, Act::Open(What::Menu(Menu::Face)));
}

fn month(ui: &mut Ui, mut a: Rect, week: f32) {
    let (st, c) = (ui.st, ui.c);
    let (page, now) = (st.cal_page(), st.today());
    let mut head = a.cut_top(HEAD);
    // The signs end where the last day does.
    for (glyph, label, act) in [(g::RIGHT, tr("Next month"), Diary::Turn(1)), (g::LEFT, tr("Previous month"), Diary::Turn(-1))] {
        let r = head.cut_right(32.0);
        ui.icon_button(rect(r.x + 2.0, r.y + 1.0, 30.0, 30.0), glyph, label, Act::Cal(act));
    }
    let r = head.cut_right(32.0);
    calendar::sign(ui, rect(r.x + 2.0, r.y + 1.0, 30.0, 30.0));
    head.cut_right(6.0);
    let name = capital(&month_year(page));
    let w = ui.p.measure(&name, 16.0, 600).ceil().min(head.w - 12.0);
    let words = rect(head.x + 10.0, head.y, w + 1.0, head.h);
    ui.part("month", words, |ui| ui.text(&name, words, 16.0, 600, c.text));
    let s = ui.spot(rect(words.x - REACH, words.y + 2.0, w + REACH * 2.0, words.h - 4.0), &name, 9.0, Act::Cal(Diary::Today));
    (s.detail, s.tip) = (tr("Back to today").into(), Some(tr("Back to today").into()));

    let first = Date::new(page.y, page.m, 1).week_start(st.cfg.general.week_starts_monday);
    for (i, r) in a.cut_top(NAMES).columns(7, 0.0).into_iter().enumerate() {
        ui.part(("weekday", i), r, |ui| ui.center(weekday_short(first.add(i as i64).weekday()), r, 11.5, 400, c.faint));
    }
    let days = calendar::days(st, first, 42);
    let side = (week - 1.0).min(32.0);
    let round = side * 0.35;
    let chosen = st.day.days() - first.days();
    // While a day is open its week is all there is of the month: it goes up to the first line and the others go out.
    let only = (st.cal.chosen && (0..42).contains(&chosen)).then_some(chosen / 7);
    let at = |i: i64| rect(a.x + (i % 7) as f32 * a.w / 7.0, a.y + (i / 7 - only.unwrap_or(0)) as f32 * week, a.w / 7.0, week);
    let tile = |r: Rect| r.center(side, side);
    if st.cal.chosen && st.day != now && (0..42).contains(&chosen) {
        ui.light("chosen day", a, tile(at(chosen)), round, c.picked());
    }
    ui.strip("month", page.y as i64 * 12 + page.m as i64, (STEP, 0.0), |ui| {
        for i in (0..42).filter(|i| only.is_none_or(|w| i / 7 == w)) {
            let (d, r) = (first.add(i), at(i));
            let (t, items, other) = (tile(r), days.on(d), d.m != page.m);
            ui.begin(("day", d.days()), r);
            if d == now {
                ui.p.fill(t, round, c.chosen);
            }
            let ink = match d.weekday() {
                _ if d == now => c.on_chosen,
                _ if other => c.faint.alpha(c.faint.a * 0.62),
                5 | 6 => c.dim,
                _ => c.text,
            };
            let dots = calendar::dots(items);
            let dots = &dots[..dots.len().min(3)];
            ui.center(&d.d.to_string(), t.offset(0.0, if dots.is_empty() { 0.0 } else { -1.5 }), 14.0, if d == now { 600 } else { 500 }, ink);
            for (k, (color, done)) in dots.iter().enumerate() {
                let light = if other { 0.35 } else { 1.0 } * if *done { 0.4 } else { 1.0 };
                let color = if d == now { c.on_chosen } else { c.tag(*color) };
                ui.p.circle(t.cx() + (k as f32 - (dots.len() as f32 - 1.0) / 2.0) * 5.5, t.bottom() - 4.5, 1.7, color.alpha(light));
            }
            ui.end();
            let s = calendar::day_spot(ui, st, r, d, items.len());
            let s = &mut ui.out.spots[s];
            s.role = Role::Radio(st.cal.chosen && d == st.day);
            (s.ground, s.glow) = (Some(t), Some(round));
            // Nothing else says that a day can be opened.
            s.tip = Some(tr("See or add").into());
        }
    });
}

/// The line under the month: what comes next, and at its end the two ways that are always there.
fn coming(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(5.0);
    hairline(ui, &mut a);
    a.cut_top(4.0);
    let mut r = a.cut_top(42.0);
    // They stand under the arrows of the month.
    let clips = r.cut_right(KEY).center(KEY, KEY);
    r.cut_right(2.0);
    let focus = r.cut_right(KEY).center(KEY, KEY);
    r.cut_right(8.0);
    let Some((at, id)) = next(st) else {
        let words = r.inset(10.0, 0.0);
        ui.part("nothing", words, |ui| ui.text(tr("Nothing planned"), words, 14.0, 400, c.dim));
        return ways(ui, focus, clips);
    };
    let day = Date::of(at);
    let time = st.clock(minutes(at));
    let when = if day == st.today() { time } else { format!("{} {time}", calendar::near(st, day)) };
    let title = calendar::title(st, id).to_string();
    let s = ui.spot(rect(r.x, r.y + 3.0, r.w, r.h - 6.0), &title, 11.0, Act::Day(day));
    s.detail = format!("{}, {when}", tr("Up next"));
    ui.part(("next", at, &title), r, |ui| {
        let mut r = r.inset(10.0, 0.0);
        let w = ui.p.measure(&when, 14.0, 500).ceil() + 1.0;
        ui.text(&when, r.cut_left(w), 14.0, 500, c.dim);
        r.cut_left(12.0);
        ui.text(&title, r, 14.0, 500, c.text);
    });
    ways(ui, focus, clips);
}
/// To a session, with what is left of the one that runs around its sign, and to what was copied.
fn ways(ui: &mut Ui, focus: Rect, clips: Rect) {
    let st = ui.st;
    match &st.timer {
        Some(t) => {
            let name = if t.focus { tr("Focus") } else { tr("Timer") };
            let on = if t.paused.is_some() { tr("Paused").to_string() } else { tr("until {}").replace("{}", &st.clock(minutes(t.till))) };
            Hand { ring: (focus.cx(), focus.cy(), RING, 2.0), sign: 11.0, time: None }.show(ui);
            let s = ui.spot(focus, name, soft(KEY), Act::Open(What::Timer));
            s.tip = Some(format!("{name}, {on}"));
            s.detail = on;
        }
        None => ui.icon_button(focus, g::FOCUS, tr("Focus"), Act::Open(What::Timer)).tip = Some(tr("Focus").into()),
    }
    let keys = if st.cfg.general.clips_key && st.cfg.feeds.clipboard { "Win+V" } else { "" };
    let s = ui.icon_button(clips, g::STASH, tr("Clipboard"), Act::Open(What::Clips));
    s.tip = Some(format!("{}  {keys}", tr("Clipboard")).trim_end().into());
    s.detail = keys.into();
}
/// What there is on the chosen day, and a field to add to it.
fn the_day(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(AIR);
    hairline(ui, &mut a);
    a.cut_top(2.0);
    let mut head = a.cut_top(NAME);
    let b = head.cut_right(32.0);
    ui.icon_button(rect(b.x + 2.0, b.y + 2.0, 30.0, 30.0), g::CLOSE, tr("Close this day"), Act::Cal(Diary::Close));
    let words = rect(head.x + 10.0, head.y, head.w - 16.0, head.h);
    let name = capital(&weekday_day(st.day));
    ui.part("day", words, |ui| ui.text(&name, words, 14.0, 600, c.text));
    a.cut_bottom(END);
    let hint = if st.day == st.today() { tr("Lunch 13:00, timer 10 min…") } else { tr("Lunch 13:00, buy bread…") };
    ui.field(a.cut_bottom(ADD), Field::Add, hint, Some(g::ADD), 13.0);
    a.cut_bottom(AIR);
    // The light of the rows reaches further than their words.
    ui.out.body = Some((rect(a.x + 10.0 - REACH, a.y, a.w - 20.0 + REACH * 2.0, a.h), rows(st).max(1) as f32 * PLAN));
}
pub fn body(ui: &mut Ui) {
    let a = ui.p.area().inset(REACH, 0.0);
    // Another day comes from the side it lies on.
    ui.strip("plan", ui.st.day.days(), (16.0, 0.0), |ui| the_plan(ui, a));
}
use crate::state::Entry;
/// When it is on that day, or nothing if that is all day. What goes on over midnight only says there when it ends.
pub fn when(st: &State, day: Date, (start, end, _, _, own, _): &Entry) -> Option<String> {
    match part(*start, *end, day) {
        Part::Whole => None,
        // One of your own without a time is kept at midnight.
        Part::From(0) if own.is_some() => None,
        Part::From(m) => Some(st.clock(m)),
        Part::Until(m) => Some(format!("– {}", st.clock(m))),
    }
}

/// What there is on that day: the events, and then what is to be done.
fn the_plan(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let (day, today) = (st.day, st.today());
    if rows(st) == 0 {
        let r = a.cut_top(PLAN);
        return ui.part(("nothing", day.days()), r, |ui| ui.text(tr("Nothing planned"), r, 13.0, 400, c.dim));
    }
    for e in &st.agenda(day) {
        let (start, end, title, place, own, meeting) = e;
        let mut r = a.cut_top(PLAN);
        ui.begin(("event", start, title), r);
        let when = when(st, day, e);
        let past = if when.is_none() { day < today } else { *end.max(start) < st.now };
        let when = when.unwrap_or_else(|| tr("All day").into());
        // "All day" is longer than a time in some languages.
        let wide = ui.p.measure(&when, 13.0, 600);
        let size = if wide > 50.0 { (13.0 * 50.0 / wide).clamp(9.5, 11.0) } else { 13.0 };
        ui.text(&when, r.cut_left(52.0), size, 600, if past { c.faint } else { c.dim });
        if let Some(k) = own {
            ui.spot(rect(r.x - 52.0 - REACH, r.y + 1.0, r.w + 52.0 + REACH * 2.0, r.h - 2.0), title, 11.0, Act::None).detail = when.clone();
            cross(ui, r.right(), r.cy(), tr("Delete"), Act::EventDelete(*k));
            r.cut_right(26.0);
        }
        // The whole day, as some go in early and others late.
        if let Some(to) = meeting.as_ref().filter(|_| !past && day == today) {
            let (words, w) = (tr("Join"), ui.p.measure(tr("Join"), 12.5, 600).ceil());
            let at = rect(r.right() - w, r.y, w, r.h);
            ui.part("join", at, |ui| ui.right(words, at, 12.5, 600, c.accent));
            ui.spot(rect(at.x - 6.0, at.cy() - 11.0, w + 12.0, 22.0), words, 9.0, Act::Url(to.clone())).detail = title.clone();
            r.cut_right(w + 12.0);
        }
        let w = ui.p.measure(title, 13.0, 400).ceil().min(r.w);
        ui.text(title, r, 13.0, 400, if past { c.dim } else { c.text });
        // An address on the web says nothing beside the word that leads there.
        if !place.is_empty() && !(meeting.is_some() && place.contains("://")) && r.w - w > 60.0 {
            ui.right(place, rect(r.x + w + 10.0, r.y, r.w - w - 10.0, r.h), 12.0, 400, c.faint);
        }
        ui.end();
    }
    for i in if st.cfg.home.todo { st.todo_on(day) } else { vec![] } {
        let t = &st.todos[i];
        let mut r = a.cut_top(PLAN);
        ui.begin(("todo", &t.text), r);
        let s = ui.spot(rect(r.x - REACH, r.y + 1.0, r.w + REACH * 2.0, r.h - 2.0), &t.text, 11.0, Act::TodoDone(i));
        s.role = Role::Toggle(t.done);
        cross(ui, r.right(), r.cy(), tr("Delete"), Act::TodoDelete(i));
        let b = rect(r.x + 1.0, r.cy() - 8.0, 16.0, 16.0);
        ui.begin("box", b.inset(-1.0, -1.0));
        ui.ring(b, t.done, c.dim, c.accent.alpha(0.75));
        ui.end();
        r.cut_left(52.0);
        r.cut_right(26.0);
        ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
        ui.end();
    }
}

/// How large the player is that opens from the music in the bar.
pub const PLAYER: (f32, f32) = (396.0, 126.0);

/// What opens the app the music comes from: its window, or the app itself.
fn player_target(st: &State, source: &str) -> Option<Act> {
    if source.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    if let Some(id) = smooth_core::tasks::media_owner(source, windows) {
        return Some(Act::App(id.to_owned()));
    }
    let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let idx = smooth_core::tasks::media_app(source, &apps)?;
    Some(Act::Launch(st.apps[idx].id.clone()))
}

/// What is playing and nothing else.
pub fn player(ui: &mut Ui) {
    let all = ui.p.area();
    let tint = music_color(ui.st);
    ui.p.fill_gradient(all, PANEL, &[(0.0, tint.alpha(0.22)), (1.0, tint.alpha(0.04))], true);
    player_in(ui, all);
}
/// The same on top of something else.
pub fn player_in(ui: &mut Ui, all: Rect) {
    use smooth_platform::media::{Cmd, Repeat};
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let open = player_target(st, &t.app);
    let mut a = all.inset(14.0, 14.0);
    let row = a.cut_bottom((all.h - PLAYER.1).max(0.0)).offset(0.0, 6.0);
    super::tune::row(ui, row);
    let face = a.cut_left(98.0);
    if let Some(act) = &open {
        ui.spot(face, tr("Open"), cover_round(&t.app, inner(PANEL, 14.0)), act.clone()).detail = t.title.clone();
    }
    cover(ui, t, face, inner(PANEL, 14.0));
    a.cut_left(14.0);
    let mut top = a.cut_top(40.0);
    if !t.others.is_empty() {
        let b = top.cut_right(30.0);
        ui.icon_button(rect(b.x, b.y, 28.0, 28.0), g::CAST, tr("Choose another player"), Act::Media(Cmd::Other));
    }
    top.cut_right(6.0);
    if let Some(act) = open {
        let wide = ui.p.measure(&t.title, 14.5, 600).max(ui.p.measure(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, 12.5, 400));
        ui.spot(rect(top.x - 6.0, top.y - 2.0, (wide.ceil() + 12.0).min(top.w + 6.0), top.h + 2.0), tr("Open"), 8.0, act).detail = t.title.clone();
    }
    names(ui, t, top);
    let keys = a.cut_bottom(32.0);
    if t.duration > 0.0 {
        let mut line = a.center(a.w, 16.0);
        let w = if t.duration >= 3600.0 { 50.0 } else { 34.0 };
        ui.text(&countdown(t.now() as i64), line.cut_left(w), 11.5, 400, c.dim);
        ui.right(&countdown(t.duration as i64), line.cut_right(w), 11.5, 400, c.dim);
        timeline(ui, t, line);
    }
    transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    super::lyrics::door(ui, rect(keys.x, keys.y, 32.0, 32.0), false);
    if let Some(mode) = t.repeat {
        let r = rect(keys.right() - 32.0, keys.y, 32.0, 32.0);
        let (glyph, label) = match mode {
            Repeat::Off => (g::REPEAT, tr("Repeat: off")),
            Repeat::All => (g::REPEAT, tr("Repeat: all")),
            Repeat::One => (g::REPEAT_ONE, tr("Repeat: this one")),
        };
        ui.p.icon(glyph, r, 15.0, if mode == Repeat::Off { c.dim } else { c.accent });
        ui.spot(r, label, 16.0, Act::Media(Cmd::Repeat));
    }
}

/// Covers of Spotify may only have small corners.
pub fn cover_round(app: &str, round: f32) -> f32 {
    if smooth_core::music::is_spotify(app) {
        round.min(super::spotify::CORNER)
    } else {
        round
    }
}
pub(super) fn cover(ui: &mut Ui, t: &smooth_platform::media::Track, r: Rect, round: f32) {
    let round = cover_round(&t.app, round);
    ui.part("cover", r, |ui| match &ui.st.cover {
        Some(k) if ui.st.film() => ui.p.image(&k.1, r.center(r.w, (r.w * 9.0 / 16.0).round()), round.min(10.0), 1.0),
        Some(k) => {
            ui.solid();
            ui.p.image(&k.1, r, round, 1.0);
        }
        None => {
            ui.p.fill(r, round, ui.c.track);
            let s = (r.w * 0.45).round().max(16.0);
            if ui.st.tube() {
                // A mark that large would be all there is to see.
                let s = s.min((r.w * 0.28).max(28.0));
                return crate::services::draw(ui, crate::services::Mark::YoutubeMusic, r.center(s, s));
            }
            ui.picture(&IconRef::App(ui.st.player_icon(&t.app, &t.title)), r.center(s, s));
        }
    });
}
fn names(ui: &mut Ui, t: &smooth_platform::media::Track, r: Rect) {
    ui.begin("names", rect(r.x, r.y, r.w, 40.0));
    ui.text(&t.title, rect(r.x, r.y, r.w, 21.0), 14.5, 600, ui.c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(r.x, r.y + 20.0, r.w, 18.0), 12.5, 400, ui.c.dim);
    ui.end();
}
/// How far the song is, to be dragged if the player allows it.
pub(super) fn timeline(ui: &mut Ui, t: &smooth_platform::media::Track, line: Rect) {
    let c = ui.c;
    let tint = music_color(ui.st);
    let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
    let v = (t.now() / t.duration) as f32;
    // The point reaches a little further than the line.
    ui.begin("line", rect(line.x - 6.0, line.y, line.w + 12.0, line.h));
    ui.live();
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, tint);
    if t.can_seek {
        ui.p.circle(bar.x + bar.w * v, bar.cy(), 5.0, tint.mix(c.text, 0.3));
    }
    ui.end();
    if t.can_seek {
        let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    playing: bool,
    prev: Option<smooth_platform::media::Cmd>,
    toggle: Option<smooth_platform::media::Cmd>,
    next: Option<smooth_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(128.0, 32.0);
    let [p, k, n] = [0.0, 48.0, 96.0].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.begin("toggle", k);
        ui.p.circle(k.cx(), k.cy(), 16.0, c.text);
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, c.on_text);
        ui.end();
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 16.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 => format!("{} {}", s / 60, tr("min")),
        3600..=86399 => format!("{} {}", s / 3600, tr("h")),
        _ => plural((s / 86400) as u64, "day", "days"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ctx(w: f32, h: f32) -> Ctx {
        Ctx { docked: false, apps: 0, monitor: 1, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }
    }
    fn demo() -> State {
        crate::render::demo(true, None, None)
    }
    #[test]
    fn everything_has_its_place_on_every_screen() {
        let mut st = demo();
        for (w, h) in [(1920.0, 1032.0), (1706.0, 900.0), (1280.0, 680.0), (960.0, 1650.0), (1366.0, 720.0), (1280.0, 560.0), (1024.0, 330.0), (600.0, 900.0), (600.0, 480.0), (340.0, 700.0)] {
            for chosen in [false, true] {
                st.cal.chosen = chosen;
                let p = plan(&st, ctx(w, h));
                let about = format!("{w}x{h} {chosen}: {p:?}");
                assert!(p.size.0 <= w - 24.0 && p.size.1 <= h - 24.0, "{about}");
                assert!(p.clock.right() <= p.month.x || p.clock.bottom() <= p.month.y, "{about}");
                assert!(p.clock.w >= 300.0 && p.clock.h >= 120.0 && p.week >= 20.0, "{about}");
                assert!(p.month.bottom() <= p.foot.y + 0.1 && p.foot.bottom() <= p.size.1 + 0.1, "{about}");
                if h >= 560.0 {
                    let least = if chosen { NAME + ADD + PLAN * 3.0 } else { 40.0 };
                    assert!(p.foot.h >= least, "{about}");
                }
            }
        }
    }
    #[test]
    fn the_panel_is_as_large_whatever_is_in_it() {
        let mut st = demo();
        let c = ctx(1920.0, 1032.0);
        let was = plan(&st, c);
        assert_eq!(was.size, LYING);
        assert_eq!((was.clock.x, was.clock.y, was.clock.h), (0.0, 0.0, LYING.1), "the clock has all of its part");
        for face in Face::ALL {
            st.cfg.home.face = *face;
            assert_eq!(plan(&st, c), was);
        }
        st.cal.chosen = true;
        let open = plan(&st, c);
        assert_eq!((open.size, open.clock, open.month.y, open.week), (was.size, was.clock, was.month.y, was.week), "the day has the room of the weeks");
        assert!(open.month.h < was.month.h && open.foot.h > was.foot.h);
        // On a narrow screen one stands above the other.
        let p = plan(&st, ctx(600.0, 1032.0));
        assert!(p.clock.bottom() <= p.month.y && p.clock.w == p.size.0);
    }
    #[test]
    fn the_line_keeps_its_place_with_nothing_to_say() {
        let mut st = demo();
        let c = ctx(1920.0, 1032.0);
        let with = plan(&st, c);
        assert!(next(&st).is_some());
        (st.events, st.own, st.todos) = (vec![], vec![], vec![]);
        assert_eq!(next(&st), None);
        assert_eq!(plan(&st, c), with, "a session and the clipboard are found there, whatever is planned");
        assert!(with.foot.h >= LINE);
    }
    #[test]
    fn six_weeks_whatever_the_month() {
        // A February that needs four, and a month that begins on a Sunday.
        for monday in [true, false] {
            for (y, m) in [(2027, 2), (2026, 11), (2026, 12), (2028, 2)] {
                let first = Date::new(y, m, 1);
                let start = first.week_start(monday);
                let into = first.days() - start.days();
                assert!((0..7).contains(&into) && into + first.month_len() as i64 <= 42, "{y}-{m}");
                assert_eq!(start.weekday(), if monday { 0 } else { 6 });
            }
        }
    }
    #[test]
    fn what_is_left_over_waits_under_today_until_it_is_done() {
        let mut st = demo();
        let today = st.today();
        let todo = |t: &str, d: i64, done| smooth_core::store::Todo { text: t.into(), done, day: today.add(d), ..Default::default() };
        st.todos = vec![todo("old", -3, false), todo("long done", -3, true), todo("now", 0, true), todo("later", 2, false)];
        assert_eq!((st.todo_on(today), st.todo_on(today.add(2)), st.todo_on(today.add(-3))), (vec![0, 2], vec![3], vec![0, 1]));
    }
}
