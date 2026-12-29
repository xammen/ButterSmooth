// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What there is on each day, out of everything that knows about days: the calendars, what the user has written down, and
//! what is to be done. Nothing is copied: an entry says where it comes from, and its words stay there.
use crate::date::{Date, DAY};
use crate::ics::Event;
use crate::store::{Often, OwnEvent, Repeat, Todo};
use std::cmp::Ordering;

/// Where an entry comes from, by its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Feed(usize),
    Own(usize),
    Todo(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub id: Id,
    /// The day it begins on: one of several, if it is repeated.
    pub day: Date,
    /// Local seconds. Without an end that is the same as the beginning.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub color: u8,
    pub done: bool,
    pub rings: bool,
}
impl Item {
    /// It has a place on the clock.
    pub fn timed(&self) -> bool {
        !self.all_day && !matches!(self.id, Id::Todo(_))
    }
    fn rank(&self) -> (u8, i64) {
        match self.id {
            Id::Todo(i) => (2, i as i64),
            _ if self.all_day => (0, self.start),
            _ => (1, self.start),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Book<'a> {
    pub feed: &'a [Event],
    pub own: &'a [OwnEvent],
    pub todos: &'a [Todo],
    /// The colour of each calendar.
    pub colors: &'a [u8],
    pub today: Date,
}
/// The colour of a calendar nobody has chosen one for: each another one, and never the accent, which is for one's own.
pub fn feed_color(colors: &[u8], feed: usize) -> u8 {
    colors.get(feed).copied().filter(|c| *c > 0).unwrap_or((feed % (COLORS - 1)) as u8 + 1)
}
/// How many colours there are for entries, with the accent.
pub const COLORS: usize = 6;

/// So many days in a row, and what is on each.
pub struct Days {
    first: i64,
    days: Vec<Vec<Item>>,
}
impl Days {
    /// Goes once through everything there is, however many days are asked for.
    pub fn new(book: Book, first: Date, n: usize) -> Days {
        let from = first.days();
        let mut days: Vec<Vec<Item>> = vec![vec![]; n];
        let (lo, hi) = (from * DAY, (from + n as i64) * DAY);
        // Each day it touches. What ends at midnight is over then.
        let mut put = |it: Item| {
            let last = if it.end > it.start { it.end - 1 } else { it.start };
            for d in (it.start.div_euclid(DAY) - from).max(0)..=(last.div_euclid(DAY) - from).min(n as i64 - 1) {
                days[d as usize].push(it);
            }
        };
        for (i, e) in book.feed.iter().enumerate().filter(|(_, e)| e.start < hi && e.end.max(e.start + 1) > lo) {
            put(Item { id: Id::Feed(i), day: Date::of(e.start), start: e.start, end: e.end.max(e.start), all_day: e.all_day, color: feed_color(book.colors, e.feed), done: false, rings: false });
        }
        for (i, e) in book.own.iter().enumerate() {
            let begins = |d: i64| {
                let day = Date::from_days(d);
                let start = d * DAY + e.start.rem_euclid(DAY);
                Item { id: Id::Own(i), day, start, end: start + length(e), all_day: e.all_day, color: e.color, done: e.done.contains(&day), rings: e.remind.is_some() }
            };
            if !e.repeat.on() {
                if e.start < hi && e.start + length(e).max(1) > lo {
                    put(begins(e.start.div_euclid(DAY)));
                }
                continue;
            }
            // Something that began the evening before may still go on.
            let over = (length(e) + DAY - 1) / DAY;
            for d in from - over..from + n as i64 {
                if occurs(e, Date::from_days(d)) && d * DAY + e.start.rem_euclid(DAY) + length(e).max(1) > lo {
                    put(begins(d));
                }
            }
        }
        for (i, t) in book.todos.iter().enumerate().filter(|t| !t.1.loose) {
            // What is not done yet waits under today.
            let day = if t.done { t.day } else { t.day.max(book.today) };
            for day in [Some(day), (t.day != day).then_some(t.day)].into_iter().flatten() {
                put(Item { id: Id::Todo(i), day, start: day.at(0), end: day.at(0), all_day: true, color: t.color, done: t.done, rings: false });
            }
        }
        for d in &mut days {
            d.sort_by_key(Item::rank);
        }
        Days { first: from, days }
    }
    pub fn on(&self, d: Date) -> &[Item] {
        usize::try_from(d.days() - self.first).ok().and_then(|i| self.days.get(i)).map_or(&[], Vec::as_slice)
    }
    /// What has no place on the clock, each once however many days it lasts: from which to before which of the days, and in
    /// which row, so that nothing lies on anything else.
    pub fn across(&self) -> Vec<(Item, usize, usize, usize)> {
        let mut out: Vec<(Item, usize, usize, usize)> = vec![];
        for (i, day) in self.days.iter().enumerate() {
            for it in day.iter().filter(|i| !i.timed()) {
                match out.iter_mut().find(|o| o.0.id == it.id && o.0.day == it.day && o.2 == i) {
                    Some(o) => o.2 = i + 1,
                    None => out.push((*it, i, i + 1, 0)),
                }
            }
        }
        let rows = columns(&out.iter().map(|o| (o.1 as i64, o.2 as i64)).collect::<Vec<_>>());
        out.iter_mut().zip(rows).for_each(|(o, r)| o.3 = r.0);
        out
    }
}
fn length(e: &OwnEvent) -> i64 {
    if e.all_day {
        DAY
    } else {
        // More than a month is a mistake in the file.
        e.minutes.clamp(0, 31 * 1440) * 60
    }
}

/// Does it take place on that day?
pub fn occurs(e: &OwnEvent, d: Date) -> bool {
    let (first, step) = (Date::of(e.start), e.repeat.every.max(1) as i64);
    if d < first || e.skip.contains(&d) {
        return false;
    }
    let days = d.days() - first.days();
    let months = (d.y - first.y) as i64 * 12 + d.m as i64 - first.m as i64;
    // The 31st is the last day where there is none.
    let same = d.d == first.d.min(d.month_len());
    match e.repeat.often {
        Often::Once => days == 0,
        Often::Daily => days % step == 0,
        Often::Weekdays => d.weekday() < 5,
        Often::Weekly => days % (7 * step) == 0,
        Often::Monthly => same && months % step == 0,
        Often::Yearly => same && months % (12 * step) == 0,
    }
}
/// The first day from `d` on.
pub fn next(e: &OwnEvent, d: Date) -> Option<Date> {
    let d = d.max(Date::of(e.start));
    // Some of them may be left out, and there is not a 29th of February every year.
    let far = match e.repeat.often {
        Often::Once => return Some(Date::of(e.start)).filter(|f| *f == d && occurs(e, d)),
        Often::Daily | Often::Weekdays | Often::Weekly => 7 * 60,
        Often::Monthly => 366 * 3,
        Often::Yearly => 366 * 9,
    } * e.repeat.every.max(1) as i64;
    (0..far).map(|i| d.add(i)).find(|d| occurs(e, *d))
}

/// What is all day rings in the morning.
const MORNING: i64 = 9 * 60;
fn bell(e: &OwnEvent, d: Date) -> Option<i64> {
    let at = if e.all_day { d.at(MORNING) } else { d.days() * DAY + e.start.rem_euclid(DAY) };
    Some(at - e.remind?.max(0) * 60)
}
/// The next appointment within so many days: when it begins, and which one it is. What takes all day has no time to come,
/// and what is to be done waits.
pub fn upcoming(book: Book, now: i64, days: usize) -> Option<(i64, Id)> {
    let first = book.today;
    let all = Days::new(book, first, days);
    let ahead = |i: &&Item| i.timed() && i.start > now && !i.done && !matches!(i.id, Id::Todo(_));
    (0..days as i64).flat_map(|n| all.on(first.add(n))).filter(ahead).map(|i| (i.start, i.id)).min_by_key(|i| i.0)
}
/// When the next one rings after `t`.
pub fn next_bell(own: &[OwnEvent], t: i64) -> Option<i64> {
    own.iter().filter_map(|e| bells(e, t).next().map(|b| b.0)).min()
}
fn bells(e: &OwnEvent, after: i64) -> impl Iterator<Item = (i64, Date)> + '_ {
    let mut from = Some(Date::of(after));
    std::iter::from_fn(move || loop {
        e.remind?;
        let d = next(e, from?)?;
        from = e.repeat.on().then_some(d.add(1));
        // Ticked off early, it has no reason to.
        if let Some(b) = bell(e, d).filter(|b| *b > after && !e.done.contains(&d)) {
            return Some((b, d));
        }
    })
}
/// Those that ring after `t` and until `now`, and the day each is about.
pub fn ringing(own: &[OwnEvent], t: i64, now: i64) -> Vec<(usize, Date)> {
    own.iter().enumerate().flat_map(|(i, e)| bells(e, t).take_while(move |b| b.0 <= now).last().map(|b| (i, b.1))).collect()
}

/// What can be said about the rest of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    /// Nothing that would be true and worth saying.
    Unsaid,
    /// There are things, but none has a time.
    Open,
    /// The last one ends then.
    After(i64),
    /// The last one begins then, and nobody knows how long it takes.
    Last(i64),
    /// It is today, and all of them are over.
    Over,
}
pub fn rest(items: &[Item], day: Date, now: i64) -> Rest {
    let (today, midnight) = (Date::of(now), day.add(1).at(0));
    if day < today || items.is_empty() {
        return Rest::Unsaid;
    }
    let timed = || items.iter().filter(|i| i.timed());
    let Some(end) = timed().map(|i| i.end).max() else { return Rest::Open };
    if end > midnight {
        return Rest::Unsaid;
    }
    let last = timed().filter(|i| i.end == i.start).map(|i| i.start).max().filter(|s| *s >= end);
    match last {
        // An hour after it began nobody can say any more.
        Some(s) if s + 3600 <= now => Rest::Unsaid,
        Some(s) => Rest::Last(s),
        None if end <= now => Rest::Over,
        None => Rest::After(end),
    }
}

/// For things side by side: which column each has, and how many there are where it is. In the order of their beginning.
pub fn columns(spans: &[(i64, i64)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); spans.len()];
    // Where the last thing in each column ends, for those that touch each other.
    let (mut ends, mut first): (Vec<i64>, usize) = (vec![], 0);
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].0.cmp(&spans[*b].0).then(spans[*b].1.cmp(&spans[*a].1)).then(Ordering::Equal));
    let close = |out: &mut Vec<(usize, usize)>, of: &[usize], n: usize| of.iter().for_each(|i| out[*i].1 = n.max(1));
    for (n, &i) in order.iter().enumerate() {
        let (a, b) = spans[i];
        if ends.iter().all(|e| *e <= a) {
            close(&mut out, &order[first..n], ends.len());
            (ends, first) = (vec![], n);
        }
        let at = ends.iter().position(|e| *e <= a).unwrap_or_else(|| {
            ends.push(0);
            ends.len() - 1
        });
        ends[at] = b;
        out[i].0 = at;
    }
    close(&mut out, &order[first..], ends.len());
    out
}

/// The same thing at another time, or on another day. One day of a repetition leaves it and goes on by itself.
pub fn shift(own: &mut Vec<OwnEvent>, i: usize, day: Date, to: i64) {
    let Some(e) = own.get_mut(i) else { return };
    let to = if e.all_day { Date::of(to).at(0) } else { to };
    if !e.repeat.on() {
        // What was done on the day it was on is still done.
        if e.done.contains(&day) {
            e.done = vec![Date::of(to)];
        }
        e.start = to;
        return;
    }
    let done = if e.done.contains(&day) { vec![Date::of(to)] } else { vec![] };
    let alone = OwnEvent { start: to, repeat: Repeat::default(), skip: vec![], done, ..e.clone() };
    drop_day(e, day);
    own.push(alone);
}
/// That day it does not take place.
pub fn drop_day(e: &mut OwnEvent, day: Date) {
    e.done.retain(|d| *d != day);
    e.skip.push(day);
}
pub fn tick(e: &mut OwnEvent, day: Date) {
    match e.done.iter().position(|d| *d == day) {
        Some(i) => drop(e.done.remove(i)),
        None => e.done.push(day),
    }
}
/// Whether it still matters: something later than `old` belongs to it.
pub fn alive(e: &OwnEvent, old: i64) -> bool {
    e.repeat.on() || e.start + length(e) > old
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(m: u8, d: u8) -> Date {
        Date::new(2026, m, d)
    }
    fn own(title: &str, start: i64, minutes: i64) -> OwnEvent {
        OwnEvent { title: title.into(), start, minutes, ..Default::default() }
    }
    fn again(start: i64, often: Often, every: u8) -> OwnEvent {
        OwnEvent { repeat: Repeat::new(often, every), ..own("x", start, 60) }
    }
    fn feed(start: i64, end: i64, all_day: bool) -> Event {
        Event { title: "f".into(), place: String::new(), link: None, start, end, all_day, feed: 0, ..Default::default() }
    }
    fn book<'a>(feed: &'a [Event], own: &'a [OwnEvent], todos: &'a [Todo]) -> Book<'a> {
        Book { feed, own, todos, colors: &[], today: d(12, 23) }
    }
    fn ids(x: &[Item]) -> Vec<Id> {
        x.iter().map(|i| i.id).collect()
    }
    #[test]
    fn the_next_appointment_is_the_first_one_that_has_not_begun() {
        let w = d(12, 23);
        let now = w.at(600);
        let next = |f: &[Event], o: &[OwnEvent], t: &[Todo]| upcoming(book(f, o, t), now, 7);
        assert_eq!(next(&[], &[], &[]), None);
        // A holiday, what is to do, what has begun and what is over do not count.
        let f = [feed(w.at(0), w.add(1).at(0), true), feed(w.at(540), w.at(660), false), feed(w.add(1).at(480), w.add(1).at(500), false)];
        assert_eq!(next(&f[..2], &[], &[Todo { day: w, ..Default::default() }]), None);
        assert_eq!(next(&f, &[], &[]), Some((w.add(1).at(480), Id::Feed(2))), "tomorrow's");
        assert_eq!(next(&f, &[own("call", w.at(700), 30)], &[]), Some((w.at(700), Id::Own(0))));
        assert_eq!(next(&[], &[own("now", now, 30)], &[]), None);
        assert_eq!(next(&[], &[OwnEvent { done: vec![w], ..own("done", w.at(700), 30) }], &[]), None);
        assert_eq!(next(&[], &[own("far", w.add(7).at(600), 30)], &[]), None, "a week ahead and no further");
        assert_eq!(next(&[], &[again(w.add(-7).at(900), Often::Weekly, 1)], &[]), Some((w.at(900), Id::Own(0))));
    }
    #[test]
    fn what_is_rare_rings_as_well() {
        let day = Date::new(2024, 2, 29);
        for (often, every, then) in [(Often::Weekly, 100, day.add(700)), (Often::Monthly, 60, Date::new(2029, 2, 28)), (Often::Yearly, 12, Date::new(2036, 2, 29))] {
            let e = OwnEvent { start: day.at(600), remind: Some(10), repeat: Repeat::new(often, every), ..Default::default() };
            assert_eq!(next_bell(&[e], day.at(700)), Some(then.at(590)), "{often:?} every {every}");
        }
    }
    #[test]
    fn each_day_has_what_touches_it() {
        let w = d(12, 23);
        let f = [feed(w.at(600), w.at(660), false), feed(w.at(0), w.add(2).at(0), true), feed(w.at(1380), w.add(1).at(0), false), feed(w.at(1380), w.add(1).at(30), false)];
        let o = [own("early", w.at(540), 0)];
        let t = [Todo { text: "old".into(), day: w.add(-3), ..Default::default() }, Todo { loose: true, day: w, ..Default::default() }];
        let days = Days::new(book(&f, &o, &t), w.add(-3), 7);
        assert_eq!(ids(days.on(w)), [Id::Feed(1), Id::Own(0), Id::Feed(0), Id::Feed(2), Id::Feed(3), Id::Todo(0)], "all day first, and what is to do last");
        assert_eq!(ids(days.on(w.add(1))), [Id::Feed(1), Id::Feed(3)], "what ends at midnight does not reach into the next day");
        assert_eq!(ids(days.on(w.add(-3))), [Id::Todo(0)]);
        assert!(days.on(w.add(2)).is_empty() && days.on(w.add(40)).is_empty() && days.on(w.add(-40)).is_empty());
    }
    #[test]
    fn what_is_repeated_keeps_its_rhythm() {
        let on = |e: &OwnEvent, from: Date, n: i64| (0..n).map(|i| from.add(i)).filter(|d| occurs(e, *d)).map(|d| (d.m, d.d)).collect::<Vec<_>>();
        let from = Date::new(2026, 1, 1);
        let monthly = again(d(1, 31).at(600), Often::Monthly, 1);
        assert_eq!(on(&monthly, from, 120), [(1, 31), (2, 28), (3, 31), (4, 30)]);
        assert_eq!(on(&again(d(1, 5).at(0), Often::Weekly, 2), from, 40), [(1, 5), (1, 19), (2, 2)]);
        assert_eq!(on(&again(d(1, 1).at(0), Often::Weekdays, 1), from, 7), [(1, 1), (1, 2), (1, 5), (1, 6), (1, 7)]);
        assert_eq!(on(&again(d(1, 1).at(0), Often::Daily, 3), from, 8), [(1, 1), (1, 4), (1, 7)]);
        assert_eq!(on(&again(d(1, 1).at(0), Often::Monthly, 3), from, 200), [(1, 1), (4, 1), (7, 1)]);
        let leap = again(Date::new(2024, 2, 29).at(0), Often::Yearly, 1);
        assert_eq!(next(&leap, from), Some(d(2, 28)));
        let mut e = again(d(1, 5).at(600), Often::Weekly, 1);
        drop_day(&mut e, d(1, 12));
        assert_eq!(on(&e, from, 20), [(1, 5), (1, 19)]);
        // A night that is repeated.
        let night = OwnEvent { minutes: 240, ..again(d(1, 1).at(22 * 60), Often::Daily, 1) };
        let own = [night];
        assert_eq!(Days::new(book(&[], &own, &[]), d(1, 5), 1).on(d(1, 5)).len(), 2);
    }
    #[test]
    fn the_next_bell() {
        let w = d(12, 23);
        let e = OwnEvent { remind: Some(10), ..own("Dentist", w.at(960), 0) };
        assert_eq!(next_bell(std::slice::from_ref(&e), w.at(900)), Some(w.at(950)));
        assert_eq!(next_bell(std::slice::from_ref(&e), w.at(950)), None);
        assert_eq!(ringing(std::slice::from_ref(&e), w.at(900), w.at(949)), []);
        assert_eq!(ringing(std::slice::from_ref(&e), w.at(900), w.at(950)), [(0, w)]);
        // Just after midnight the bell is on the day before.
        let e = OwnEvent { remind: Some(60), ..own("Night", w.at(5), 0) };
        assert_eq!(next_bell(&[e], w.add(-1).at(1000)), Some(w.add(-1).at(1385)));
        let all = [OwnEvent { all_day: true, remind: Some(0), ..again(w.at(0), Often::Weekly, 1) }, own("quiet", w.at(1000), 0)];
        assert_eq!(next_bell(&all, w.at(541)), Some(w.add(7).at(540)));
        // Slept through a month of it: said once, for the last time.
        assert_eq!(ringing(&all, w.at(0), w.add(30).at(0)), [(0, w.add(28))]);
        let done = [OwnEvent { done: vec![w], ..all[0].clone() }];
        assert_eq!(next_bell(&done, w.at(0)), Some(w.add(7).at(540)));
    }
    #[test]
    fn the_rest_of_a_day_is_never_made_up() {
        let w = d(12, 23);
        let say = |own: &[OwnEvent], now: i64| rest(Days::new(book(&[], own, &[]), w, 1).on(w), w, now);
        let two = [own("a", w.at(570), 60), own("b", w.at(960), 60)];
        assert_eq!(say(&two, w.at(500)), Rest::After(w.at(1020)));
        assert_eq!(say(&two, w.at(1020)), Rest::Over);
        assert_eq!(say(&two, w.add(1).at(0)), Rest::Unsaid, "yesterday");
        assert_eq!(say(&two, w.add(-9).at(900)), Rest::After(w.at(1020)));
        // Nobody knows when the dentist is done.
        assert_eq!(say(&[own("a", w.at(960), 0)], w.at(500)), Rest::Last(w.at(960)));
        assert_eq!(say(&[own("a", w.at(960), 0)], w.at(1100)), Rest::Unsaid);
        assert_eq!(say(&[own("a", w.at(960), 0), own("b", w.at(900), 180)], w.at(500)), Rest::After(w.at(1080)));
        assert_eq!(say(&[own("a", w.at(1380), 120)], w.at(500)), Rest::Unsaid, "past midnight");
        assert_eq!(say(&[OwnEvent { all_day: true, ..own("a", w.at(0), 0) }], w.at(500)), Rest::Open);
        assert_eq!(say(&[], w.at(500)), Rest::Unsaid);
    }
    #[test]
    fn what_overlaps_stands_side_by_side() {
        assert_eq!(columns(&[(0, 60), (30, 90), (60, 120), (200, 260)]), [(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert_eq!(columns(&[(0, 100), (10, 20), (15, 40), (30, 50)]), [(0, 3), (1, 3), (2, 3), (1, 3)]);
        // Whatever order they come in.
        assert_eq!(columns(&[(200, 260), (30, 90), (0, 60)]), [(0, 1), (1, 2), (0, 2)]);
        assert_eq!(columns(&[]), []);
    }
    #[test]
    fn what_lasts_for_days_is_there_once() {
        let w = d(9, 21);
        let mut party = own("Party", w.add(2).at(0), 0);
        party.all_day = true;
        let f = [feed(w.add(2).at(0), w.add(5).at(0), true), feed(w.add(-3).at(0), w.add(1).at(0), true), feed(w.add(4).at(600), w.add(4).at(660), false)];
        let days = Days::new(book(&f, &[party], &[]), w, 7);
        let at: Vec<_> = days.across().iter().map(|o| (o.0.id, o.1, o.2, o.3)).collect();
        assert_eq!(at, [(Id::Feed(1), 0, 1, 0), (Id::Feed(0), 2, 5, 0), (Id::Own(0), 2, 3, 1)]);
    }
    #[test]
    fn moving_one_day_of_many_leaves_the_others() {
        let w = d(12, 21);
        let mut own = vec![again(w.at(600), Often::Weekly, 1)];
        tick(&mut own[0], w.add(7));
        shift(&mut own, 0, w.add(7), w.add(8).at(660));
        assert!(occurs(&own[0], w) && !occurs(&own[0], w.add(7)) && occurs(&own[0], w.add(14)));
        assert_eq!((own.len(), own[1].start, own[1].repeat.on(), own[1].done.clone()), (2, w.add(8).at(660), false, vec![w.add(8)]));
        shift(&mut own, 1, w.add(8), w.at(0));
        assert_eq!((own.len(), own[1].start), (2, w.at(0)));
        assert!(alive(&own[0], w.add(900).at(0)) && !alive(&own[1], w.add(900).at(0)));
    }
    #[test]
    fn a_year_of_two_thousand_entries_costs_nothing() {
        let first = Date::new(2026, 1, 1);
        let f: Vec<Event> = (0..2000).map(|i| feed(first.add(i * 7 % 365).at(480 + i * 37 % 600), first.add(i * 7 % 365).at(540 + i * 37 % 600), i % 20 == 0)).collect();
        let o: Vec<OwnEvent> = (0..60).map(|i| again(first.add(i).at(600), [Often::Weekly, Often::Monthly, Often::Daily][i as usize % 3], 1)).collect();
        let t = std::time::Instant::now();
        let days = (0..100).fold(None, |_, i| Some(Days::new(book(&f, &o, &[]), first.add(i * 3), 42))).unwrap();
        let each = t.elapsed() / 100;
        assert!((0..42).all(|i| days.on(first.add(297 + i)).len() >= 5));
        println!("{each:?} for a month");
        // Generous, for a debug build on a busy PC: painting has eight milliseconds at best.
        assert!(each.as_micros() < 8000, "{each:?}");
    }
}
