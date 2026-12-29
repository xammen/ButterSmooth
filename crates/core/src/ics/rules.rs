//! When something happens again: `FREQ=MONTHLY;BYDAY=2TU` and what else a calendar may ask for (RFC 5545, 3.3.10).
use super::stamp;
use crate::date::{Date, DAY};

/// Two hundred years of days.
const PERIODS: i64 = 73_000;
const NAMES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// The days it may be. What is not asked for is empty.
struct Days {
    /// "The second Tuesday": which one, or 0 for each, and the day of the week.
    by: Vec<(i64, usize)>,
    /// These three count from either end: 1 is the first and -1 the last.
    dates: Vec<i64>,
    of_year: Vec<i64>,
    weeks: Vec<i64>,
    months: Vec<i64>,
    /// Days of the week are counted through the whole year, not through a month.
    all_year: bool,
}
/// Is number `i`, from 0, of `len` asked for?
fn asked(list: &[i64], i: i64, len: i64) -> bool {
    list.is_empty() || list.contains(&(i + 1)) || list.contains(&(i - len))
}
/// Those of `len` that are asked for, from 0, in order and each once.
fn places(list: &[i64], len: i64) -> Vec<i64> {
    let mut all: Vec<i64> = list.iter().filter(|n| **n != 0).map(|&n| if n > 0 { n - 1 } else { len + n }).filter(|i| (0..len).contains(i)).collect();
    all.sort();
    all.dedup();
    all
}
fn first_of(y: i32) -> i64 {
    Date::new(y, 1, 1).days()
}
impl Days {
    fn fits(&self, day: i64) -> bool {
        let d = Date::from_days(day);
        let len = d.month_len() as i64;
        let (nth, of) = if self.all_year { (day - first_of(d.y), first_of(d.y + 1) - first_of(d.y)) } else { (d.d as i64 - 1, len) };
        let (nth, from_end) = (nth / 7 + 1, -((of - 1 - nth) / 7 + 1));
        (self.months.is_empty() || self.months.contains(&(d.m as i64)))
            && asked(&self.dates, d.d as i64 - 1, len)
            && (self.of_year.is_empty() || asked(&self.of_year, day - first_of(d.y), first_of(d.y + 1) - first_of(d.y)))
            && (self.by.is_empty() || self.by.iter().any(|&(n, w)| w == d.weekday() && (n == 0 || n == nth || n == from_end)))
    }
    fn in_month(&self, first: Date) -> Vec<i64> {
        let (from, len) = (first.days(), first.month_len() as i64);
        let days = if self.dates.is_empty() { (0..len).collect() } else { places(&self.dates, len) };
        days.into_iter().map(|i| from + i).filter(|d| self.fits(*d)).collect()
    }
    /// The first day of the first week of a year: the one with at least four days in it.
    fn week_one(y: i32, begin: usize) -> i64 {
        let d = Date::new(y, 1, 4);
        d.days() - into(d.weekday(), begin)
    }
    fn in_year(&self, y: i32, begin: usize) -> Vec<i64> {
        let days: Vec<i64> = if !self.weeks.is_empty() {
            let from = Self::week_one(y, begin);
            places(&self.weeks, (Self::week_one(y + 1, begin) - from) / 7).into_iter().flat_map(|w| (0..7).map(move |d| from + w * 7 + d)).collect()
        } else if !self.of_year.is_empty() {
            let from = first_of(y);
            places(&self.of_year, first_of(y + 1) - from).into_iter().map(|i| from + i).collect()
        } else {
            let months = if self.months.is_empty() { (1..=12).collect() } else { self.months.clone() };
            return months.into_iter().flat_map(|m| self.in_month(Date::new(y, m as u8, 1))).collect();
        };
        days.into_iter().filter(|d| self.fits(*d)).collect()
    }
}
/// How far a day is into a week that begins with `begin`.
fn into(weekday: usize, begin: usize) -> i64 {
    ((weekday + 7 - begin) % 7) as i64
}

/// The times are by the clocks the rule goes by, and `to_local` turns UTC seconds into those.
pub fn repeat(rule: &str, start: i64, lo: i64, hi: i64, to_local: &dyn Fn(i64) -> i64, steps: &mut u32, push: &mut dyn FnMut(i64)) {
    let get = |k: &str| rule.split(';').find_map(|p| p.split_once('=').filter(|x| x.0.trim() == k).map(|x| x.1.trim()));
    // Each once, or a long list of the same would be gone through for every day.
    let numbers = |k: &str, from: i64, to: i64| -> Vec<i64> {
        let mut v: Vec<i64> = get(k).map(|v| v.split(',').filter_map(|n| n.parse().ok()).filter(|n| (from..=to).contains(n)).collect()).unwrap_or_default();
        v.sort();
        v.dedup();
        v
    };
    let step = get("INTERVAL").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).clamp(1, 10_000);
    let mut left = get("COUNT").and_then(|v| v.parse::<i64>().ok()).unwrap_or(i64::MAX);
    let until = get("UNTIL").and_then(|v| stamp(v, to_local)).map(|(t, day)| if day { t + DAY - 1 } else { t }).unwrap_or(i64::MAX);
    let freq = get("FREQ").unwrap_or("");
    let (d0, tod) = (Date::of(start), start.rem_euclid(DAY));
    let mut by: Vec<(i64, usize)> = get("BYDAY")
        .map(|v| {
            v.split(',')
                .filter_map(|x| {
                    let (n, d) = x.split_at_checked(x.len().checked_sub(2)?)?;
                    Some((n.parse().unwrap_or(0), NAMES.iter().position(|m| *m == d)?))
                })
                .filter(|b| (-53..=53).contains(&b.0))
                .collect()
        })
        .unwrap_or_default();
    by.sort();
    by.dedup();
    let (yearly, hourly) = (freq == "YEARLY", matches!(freq, "HOURLY" | "MINUTELY"));
    let chosen = numbers("BYSETPOS", -366, 366);
    let mut on = Days {
        by,
        dates: if freq == "WEEKLY" { vec![] } else { numbers("BYMONTHDAY", -31, 31) },
        of_year: if yearly || hourly { numbers("BYYEARDAY", -366, 366) } else { vec![] },
        weeks: if yearly { numbers("BYWEEKNO", -53, 53) } else { vec![] },
        months: numbers("BYMONTH", 1, 12),
        all_year: false,
    };
    // "The 20th Monday": days named in a yearly rule without months are counted through the whole year.
    on.all_year = yearly && on.months.is_empty();
    // Which one only means something in a month or a year.
    if !matches!(freq, "MONTHLY" | "YEARLY") || !on.weeks.is_empty() {
        on.by.iter_mut().for_each(|b| b.0 = 0);
    }
    // What a rule does not say, the first time does.
    if on.by.is_empty() && on.dates.is_empty() && on.of_year.is_empty() {
        match freq {
            "WEEKLY" => on.by.push((0, d0.weekday())),
            "YEARLY" if !on.weeks.is_empty() => on.by.push((0, d0.weekday())),
            "MONTHLY" | "YEARLY" => {
                on.dates.push(d0.d as i64);
                if yearly && on.months.is_empty() {
                    on.months.push(d0.m as i64);
                }
            }
            _ => {}
        }
    }
    let (hours, minutes) = (numbers("BYHOUR", 0, 23), numbers("BYMINUTE", 0, 59));
    let or = |list: &[i64], own: i64| if list.is_empty() { vec![own] } else { list.to_vec() };
    let past = or(&minutes, tod / 60 % 60);
    let times: Vec<i64> = or(&hours, tod / 3600).into_iter().flat_map(|h| past.iter().map(move |m| h * 3600 + m * 60 + tod % 60)).collect();
    // On Monday, unless the rule says otherwise. With an interval that decides which days share a week.
    let begin = get("WKST").and_then(|v| NAMES.iter().position(|n| *n == v)).unwrap_or(0);
    let week = d0.days() - into(d0.weekday(), begin);
    // The year the first week belongs to, which at its ends is not that of the day.
    let year = if on.weeks.is_empty() { d0.y } else { (d0.y - 1..=d0.y + 1).rfind(|y| Days::week_one(*y, begin) <= d0.days()).unwrap_or(d0.y) };
    // Go straight to the first that matter, unless those before have to be counted.
    let every = step
        * match freq {
            "MINUTELY" => 60,
            "HOURLY" => 3600,
            "DAILY" => DAY,
            "WEEKLY" => 7 * DAY,
            _ => 0,
        };
    let skipped = if every > 0 && left == i64::MAX { (lo.saturating_sub(start) / every - 1).max(0) } else { 0 };
    for k in (skipped..skipped + PERIODS).map(|i| i * step) {
        if *steps == 0 {
            return;
        }
        // Where this day, week, month or year begins, and when it is in there.
        let (from, all): (i64, Vec<i64>) = if hourly {
            let long = every / step;
            let t = start - start.rem_euclid(long) + k * long;
            let (day, of_day) = (t.div_euclid(DAY), t.rem_euclid(DAY));
            let good = (hours.is_empty() || hours.contains(&(of_day / 3600))) && on.fits(day);
            let all = match freq {
                _ if !good => vec![],
                "HOURLY" => past.iter().map(|m| t + m * 60 + tod % 60).collect(),
                _ if minutes.is_empty() || minutes.contains(&(of_day / 60 % 60)) => vec![t + tod % 60],
                _ => vec![],
            };
            (t, all)
        } else {
            let (from, days) = match freq {
                "DAILY" => (d0.days() + k, vec![d0.days() + k]),
                "WEEKLY" => (week + 7 * k, (0..7).map(|d| week + 7 * k + d).collect()),
                "MONTHLY" => {
                    let first = Date { d: 1, ..d0 }.add_months(k as i32);
                    (first.days(), on.in_month(first))
                }
                "YEARLY" => {
                    let y = year + k as i32;
                    // It is as much work as so many months.
                    *steps = steps.saturating_sub(if on.months.is_empty() { 11 } else { on.months.len() as u32 - 1 });
                    // Its first week may begin before it does.
                    (first_of(y) - 7, if (first_of(y) - 7) * DAY < hi { on.in_year(y, begin) } else { vec![] })
                }
                // Every second, or nothing anybody has heard of.
                _ => return push(start),
            };
            let days = days.into_iter().filter(|d| !matches!(freq, "DAILY" | "WEEKLY") || on.fits(*d));
            (from * DAY, days.flat_map(|d| times.iter().map(move |t| d * DAY + t)).collect())
        };
        if from >= hi {
            return;
        }
        *steps = steps.saturating_sub((all.len() as u32).max(1));
        let n = all.len() as i64;
        // "The second Tuesday" is `BYDAY=TU;BYSETPOS=2` in some programs, "the last working day" in all of them.
        for t in all.into_iter().zip(0..).filter(|(_, i)| asked(&chosen, *i, n)).map(|t| t.0).filter(|t| *t >= start) {
            if t > until || t >= hi || left <= 0 {
                return;
            }
            left -= 1;
            if t >= lo {
                push(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first of them as `9.2 9:00`, those of one day together.
    fn of(start: &str, rule: &str, n: usize) -> String {
        let (start, _) = stamp(start, &|u| u).unwrap();
        let (mut all, mut steps) = (vec![], super::super::STEPS);
        repeat(rule, start, i64::MIN, start + 40 * 366 * DAY, &|u| u, &mut steps, &mut |t| all.push(t));
        assert!(all.is_sorted_by(|a, b| a < b), "{rule}");
        let (mut out, mut last) = (String::new(), None);
        for t in all.into_iter().take(n) {
            let d = Date::of(t);
            if last != Some(d) {
                out += &format!("{}{}/{}/{}", if last.is_some() { " " } else { "" }, d.y, d.m, d.d);
                last = Some(d);
            }
            if t.rem_euclid(DAY) != 9 * 3600 {
                out += &format!(" {}", crate::date::clock(crate::date::minutes(t), true));
            }
        }
        out
    }
    /// The examples of RFC 5545, 3.8.5.3.
    #[test]
    fn as_the_standard_shows_it() {
        for (start, rule, n, days) in [
            ("19970902T090000", "FREQ=HOURLY;INTERVAL=3;UNTIL=19970902T170000", 9, "1997/9/2 12:00 15:00"),
            ("19970902T090000", "FREQ=MINUTELY;INTERVAL=15;COUNT=6", 9, "1997/9/2 9:15 9:30 9:45 10:00 10:15"),
            ("19970902T090000", "FREQ=DAILY;BYHOUR=9,10;BYMINUTE=0,20,40", 7, "1997/9/2 9:20 9:40 10:00 10:20 10:40 1997/9/3"),
            ("19970902T090000", "FREQ=MINUTELY;INTERVAL=20;BYHOUR=9,10", 7, "1997/9/2 9:20 9:40 10:00 10:20 10:40 1997/9/3"),
            ("19970101T090000", "FREQ=YEARLY;INTERVAL=3;COUNT=10;BYYEARDAY=1,100,200", 9, "1997/1/1 1997/4/10 1997/7/19 2000/1/1 2000/4/9 2000/7/18 2003/1/1 2003/4/10 2003/7/19"),
            ("19970512T090000", "FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO", 3, "1997/5/12 1998/5/11 1999/5/17"),
            ("19970519T090000", "FREQ=YEARLY;BYDAY=20MO", 3, "1997/5/19 1998/5/18 1999/5/17"),
            ("19970313T090000", "FREQ=YEARLY;BYMONTH=3;BYDAY=TH", 4, "1997/3/13 1997/3/20 1997/3/27 1998/3/5"),
            ("19970610T090000", "FREQ=YEARLY;COUNT=10;BYMONTH=6,7", 4, "1997/6/10 1997/7/10 1998/6/10 1998/7/10"),
            ("19980101T090000", "FREQ=DAILY;UNTIL=20000131T140000Z;BYMONTH=1", 99, &(1998..=2000).flat_map(|y| (1..=31).map(move |d| format!("{y}/1/{d}"))).collect::<Vec<_>>().join(" ")),
            ("19970928T090000", "FREQ=MONTHLY;BYMONTHDAY=-3", 3, "1997/9/28 1997/10/29 1997/11/28"),
            ("19970902T090000", "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", 3, "1998/2/13 1998/3/13 1998/11/13"),
            ("19961105T090000", "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8", 3, "1996/11/5 2000/11/7 2004/11/2"),
            ("19970904T090000", "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3", 9, "1997/9/4 1997/10/7 1997/11/6"),
            ("19970929T090000", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2", 4, "1997/9/29 1997/10/30 1997/11/27 1997/12/30"),
            ("19970805T090000", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO", 9, "1997/8/5 1997/8/10 1997/8/19 1997/8/24"),
            ("19970805T090000", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU", 9, "1997/8/5 1997/8/17 1997/8/19 1997/8/31"),
        ] {
            assert_eq!(of(start, rule, n), days, "{rule}");
        }
    }
    #[test]
    fn weeks_and_days_counted_through_the_year() {
        for (start, rule, n, days) in [
            // The first week of 2026 begins in 2025, and 2026 has 53 of them.
            ("20250101T090000", "FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO", 3, "2025/12/29 2027/1/4 2028/1/3"),
            ("20260101T090000", "FREQ=YEARLY;BYWEEKNO=53", 2, "2026/12/31 2032/12/30"),
            ("20260101T090000", "FREQ=YEARLY;BYWEEKNO=-1;BYDAY=FR", 3, "2027/1/1 2027/12/31 2028/12/29"),
            ("20260105T090000", "FREQ=YEARLY;INTERVAL=2;BYWEEKNO=2,3", 4, "2026/1/5 2026/1/12 2028/1/10 2028/1/17"),
            ("20260101T090000", "FREQ=YEARLY;BYYEARDAY=-1,60", 4, "2026/3/1 2026/12/31 2027/3/1 2027/12/31"),
            ("20240101T090000", "FREQ=YEARLY;BYYEARDAY=366", 2, "2024/12/31 2028/12/31"),
            ("20260101T090000", "FREQ=YEARLY;BYYEARDAY=1,2,3,4,5,6,7;BYDAY=MO", 2, "2026/1/5 2027/1/4"),
            ("20240229T090000", "FREQ=YEARLY", 3, "2024/2/29 2028/2/29 2032/2/29"),
            // Hours that are asked for, and those of a night.
            ("20261201T090000", "FREQ=HOURLY;BYDAY=TU;BYHOUR=9,11", 4, "2026/12/1 11:00 2026/12/8 11:00"),
            ("20261201T220000", "FREQ=HOURLY;INTERVAL=5", 3, "2026/12/1 22:00 2026/12/2 3:00 8:00"),
            ("20261201T093000", "FREQ=HOURLY;BYMINUTE=0,45;COUNT=3", 9, "2026/12/1 9:45 10:00 10:45"),
            ("20261201T090000", "FREQ=DAILY;BYHOUR=9,14,18;BYSETPOS=-1", 2, "2026/12/1 18:00 2026/12/2 18:00"),
            // Nothing there is.
            ("20261201T090000", "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30", 2, ""),
        ] {
            assert_eq!(of(start, rule, n), days, "{rule}");
        }
    }
    #[test]
    fn a_rule_that_went_on_for_long_begins_where_it_is_looked_at() {
        let start = Date::new(1990, 1, 1).at(0);
        let lo = Date::new(2026, 12, 1).at(0);
        for rule in ["FREQ=HOURLY;INTERVAL=5", "FREQ=MINUTELY;INTERVAL=30;BYHOUR=8,9", "FREQ=DAILY;INTERVAL=3;BYHOUR=1,2", "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU"] {
            let at = |lo: i64, steps: &mut u32| {
                let mut all = vec![];
                repeat(rule, start, lo, lo.max(start) + 30 * DAY, &|u| u, steps, &mut |t| all.push(t));
                all
            };
            let mut steps = 5000;
            let all = at(lo, &mut steps);
            assert!(!all.is_empty() && steps > 0 && all.iter().all(|t| *t >= lo), "{rule}");
        }
    }
}
