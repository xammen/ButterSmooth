// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The clocks of other places. A calendar should describe each zone it names, and many do not: then Windows is asked, which knows
//! all of them.
use super::{property, repeat, stamp, tzid, unescape};
use std::collections::HashSet;
use std::sync::OnceLock;

const STEPS: u32 = 400_000;
/// So many different names are looked up in one calendar.
const NAMES: usize = 200;

/// When the clocks of a zone change, in UTC, and how far ahead of UTC they are before and after. The first one says how it was
/// before all others.
pub type Changes = Vec<(i64, i64, i64)>;
/// Looks up a zone by a name such as `Europe/Paris` or `Romance Standard Time`. `platform` sets it.
pub static ZONES: OnceLock<fn(&str) -> Option<Changes>> = OnceLock::new();

/// What is known about a zone that has only a name.
fn named(name: &str) -> Option<Changes> {
    let name = name.trim();
    let always = |ahead| vec![(i64::MIN / 4, ahead, ahead)];
    if ["GMT", "UTC", "Z", "Etc/UTC", "Etc/GMT"].iter().any(|n| name.eq_ignore_ascii_case(n)) {
        return Some(always(0));
    }
    if let Some(ahead) = fixed(name) {
        return Some(always(ahead));
    }
    let ask = ZONES.get()?;
    // Some put a path of their own before it: `/mozilla.org/20050126_1/America/Argentina/Buenos_Aires`.
    let parts = name.rmatch_indices('/').map(|(i, _)| &name[i + 1..]).filter(|_| name.starts_with('/')).take(3).collect::<Vec<_>>();
    [name].into_iter().chain(parts.into_iter().rev()).find_map(ask)
}
/// `UTC+2`, `GMT-05:00`, `+0100`: always the same.
fn fixed(name: &str) -> Option<i64> {
    let rest = ["GMT", "UTC"].iter().find_map(|p| name.get(..3).filter(|n| n.eq_ignore_ascii_case(p)).map(|_| &name[3..])).unwrap_or(name).trim();
    let (sign, digits) = rest.split_at_checked(1)?;
    let sign = match sign {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    if !digits.bytes().all(|b| b.is_ascii_digit() || b == b':') {
        return None;
    }
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None if digits.len() == 4 => digits.split_at(2),
        None => (digits, "0"),
    };
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    (h <= 15 && m < 60).then_some(sign * (h * 3600 + m * 60))
}

/// `-0500` in seconds.
fn offset(v: &str) -> Option<i64> {
    let n = |a: usize| v.get(a..a + 2)?.parse::<i64>().ok();
    let t = n(1)? * 3600 + n(3)? * 60 + n(5).unwrap_or(0);
    match v.get(..1)? {
        "+" => Some(t),
        "-" => Some(-t),
        _ => None,
    }
}

/// A time zone, the way the calendar describes it, or as Windows knows it.
#[derive(Default)]
pub(super) struct Zone {
    pub name: String,
    /// When its clocks change, in UTC, and how far ahead of UTC they are before and after.
    changes: Vec<(i64, i64, i64)>,
}

impl Zone {
    fn ahead(&self, changed: usize) -> i64 {
        match changed {
            0 => self.changes.first().map_or(0, |c| c.1),
            n => self.changes[n - 1].2,
        }
    }
    /// What its clocks show at a moment in UTC.
    pub fn clock(&self, utc: i64) -> i64 {
        utc + self.ahead(self.changes.partition_point(|c| c.0 <= utc))
    }
    /// The moment in UTC when its clocks show `t`. When they are put back that happens twice, and the first time counts.
    /// When they are put forward some times never come, and are taken as if the clocks had not changed yet.
    pub fn utc(&self, t: i64) -> i64 {
        t - self.ahead(self.changes.partition_point(|c| c.0 + c.1.max(c.2) <= t))
    }
}

/// The time zones a calendar describes, with the changes of their clocks until `hi`.
pub(super) fn zones(text: &str, hi: i64) -> Vec<Zone> {
    // UTC needs no description.
    let mut all = vec![Zone { name: "UTC".into(), changes: vec![] }];
    let mut steps = STEPS;
    for block in text.split("\nBEGIN:VTIMEZONE\n").skip(1) {
        let block = block.split("\nEND:VTIMEZONE").next().unwrap_or("");
        let mut zone = Zone::default();
        // Standard time and summer time have a part each.
        for part in block.split("\nBEGIN:") {
            let (mut from, mut to, mut start, mut rule, mut dates) = (None, None, None, String::new(), vec![]);
            for (name, _, val) in part.lines().filter_map(property) {
                match name.as_str() {
                    "TZID" => zone.name = unescape(val),
                    "TZOFFSETFROM" => from = offset(val),
                    "TZOFFSETTO" => to = offset(val),
                    "DTSTART" => start = stamp(val, &|u| u),
                    "RRULE" => rule = val.to_ascii_uppercase(),
                    "RDATE" => dates.extend(val.split(',').filter_map(|v| stamp(v, &|u| u))),
                    _ => {}
                }
            }
            let (Some(from), Some(to), Some((start, _))) = (from, to, start) else { continue };
            // The clocks still show the old time when they change.
            let mut add = |t: i64| zone.changes.push((t - from, from, to));
            dates.iter().for_each(|d| add(d.0));
            repeat(&rule, start, i64::MIN, hi, &|u| u + from, &mut steps, &mut add);
        }
        zone.changes.sort();
        if !zone.changes.is_empty() {
            all.push(zone);
        }
    }
    // And those that are only named.
    let mut asked = HashSet::new();
    for (_, params, _) in text.lines().filter(|l| l.contains(';')).filter_map(property) {
        let Some(name) = tzid(params).filter(|n| !all.iter().any(|z| z.name == **n)) else { continue };
        if asked.len() < NAMES && asked.insert(name) {
            all.extend(named(name).map(|changes| Zone { name: name.into(), changes }));
        }
    }
    all
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::date::{Date, DAY};
    /// Paris in 2026 and 2027, and a place that never changes its clocks.
    pub fn know() {
        ZONES.get_or_init(|| {
            |name| {
                let sunday = |y, m, d| Date::new(y, m, d).days() * DAY + 3600;
                match name {
                    "Europe/Paris" | "Romance Standard Time" => {
                        Some(vec![(sunday(2026, 3, 29), 3600, 7200), (sunday(2026, 10, 25), 7200, 3600), (sunday(2027, 3, 28), 3600, 7200), (sunday(2027, 10, 31), 7200, 3600)])
                    }
                    "Asia/Dubai" => Some(vec![(i64::MIN / 4, 14_400, 14_400)]),
                    _ => None,
                }
            }
        });
    }
    #[test]
    fn names_as_programs_write_them() {
        know();
        let ahead = |n: &str| named(n).map(|c| c[0].1 / 60);
        for (n, minutes) in [("UTC", 0), ("gmt", 0), ("UTC+2", 120), ("GMT-05:00", -300), ("GMT+0530", 330), ("+0100", 60), ("Asia/Dubai", 240), ("/freeassociation.sourceforge.net/Asia/Dubai", 240)] {
            assert_eq!(ahead(n), Some(minutes), "{n}");
        }
        for n in ["", "/", "UTC+", "UTC+99", "+", "+1:2:3", "Home", "(UTC+01:00) Brussels", "é+1", "Customized Time Zone"] {
            assert_eq!(ahead(n), None, "{n}");
        }
    }
}
