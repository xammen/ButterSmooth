//! Reads calendars in iCalendar form and lists what happens between two days.
use crate::date::{Date, DAY};
use std::collections::{BinaryHeap, HashMap, HashSet};

mod rules;
mod zones;
use rules::repeat;
use zones::{zones, Zone};
pub use zones::{Changes, ZONES};

/// More than anybody has, but a file from the internet can say anything: that ten thousand things happen every day,
/// say, with a novel for a title.
const EVENTS: usize = 20_000;
/// How many entries of a calendar are looked at, besides those that are over.
const ENTRIES: usize = 100_000;
const TITLE: usize = 300;
const PLACE: usize = 1000;
/// Who writes more than this about an event has the meeting somewhere else. In bytes.
const WORDS: usize = 64 * 1024;
/// Nothing lasts longer than a hundred years, in seconds.
const LONGEST: i64 = 36_525 * DAY;
/// How many times all the rules of a calendar may be asked for their next day.
const STEPS: u32 = 2_000_000;
/// An event that is moved with all that follow is moved by a year at most.
const LATER: i64 = 366 * DAY;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    /// The meeting it leads to, if it is one of `meet`.
    pub link: Option<String>,
    /// Local seconds.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// Which of the calendars it comes from.
    pub feed: usize,
    /// The time zone it was written in, if nobody knows that one. The times are as they were written, then.
    pub unknown_zone: Option<String>,
}

#[derive(Default, Clone)]
struct Raw<'a> {
    title: String,
    place: String,
    /// And how good the field was it comes from: the lowest counts.
    link: Option<(u8, String)>,
    /// By the clocks of its zone, as is everything with one. The other times are local seconds.
    start: Option<(i64, bool, Option<&'a Zone>)>,
    unknown_zone: Option<&'a str>,
    end: Option<(i64, Option<&'a Zone>)>,
    length: Option<i64>,
    rule: String,
    skip: Vec<i64>,
    /// Further days besides those of the rule.
    more: Vec<(i64, Option<&'a Zone>)>,
    recurrence_id: Option<i64>,
    /// What it says goes for all those that follow as well.
    onwards: bool,
    uid: String,
    cancelled: bool,
}

impl Raw<'_> {
    /// It was over before `t` and does not come again. Not so one that says something about a day of another.
    fn over(&self, t: i64) -> bool {
        let once = self.rule.is_empty() && self.more.is_empty() && self.recurrence_id.is_none();
        let end = |start: i64| self.end.map_or(start + self.length.unwrap_or(DAY), |e| e.0.max(start));
        once && self.start.is_none_or(|s| end(s.0) < t)
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s.chars();
    while let Some(c) = rest.next() {
        match if c == '\\' { rest.next() } else { None } {
            Some('n' | 'N') => out.push(' '),
            Some(sign @ (',' | ';' | '\\')) => out.push(sign),
            // Nothing that needs one, so it stands for itself.
            Some(other) => out.extend([c, other]),
            None => out.push(c),
        }
    }
    out.trim().to_string()
}

/// A line as name, parameters and value. A colon in quotes belongs to a parameter.
fn property(line: &str) -> Option<(String, &str, &str)> {
    let mut quoted = false;
    let at = line.find(|c| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    let (name, params) = line[..at].split_once(';').unwrap_or((&line[..at], ""));
    Some((name.to_ascii_uppercase(), params, &line[at + 1..]))
}

/// `TZID=Europe/Warsaw` among the parameters.
fn tzid(params: &str) -> Option<&str> {
    params.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0.eq_ignore_ascii_case("TZID")).map(|p| p.1.trim_matches('"'))
}

/// `20261224T150000Z`, `20261224T150000`, `20261224`. Returns local seconds and "is a whole day".
fn stamp(v: &str, to_local: &dyn Fn(i64) -> i64) -> Option<(i64, bool)> {
    let n = |a: usize, b: usize| v.get(a..b)?.parse::<i64>().ok();
    let d = Date::new(n(0, 4)? as i32, n(4, 6)? as u8, n(6, 8)? as u8);
    if !(1..=12).contains(&d.m) || d.d == 0 || d.d > d.month_len() {
        return None;
    }
    if v.len() < 15 {
        return Some((d.days() * DAY, true));
    }
    // Some write midnight as 24:00, and there are seconds with the number 60.
    let (h, m, s) = (n(9, 11)?, n(11, 13)?, n(13, 15)?);
    if !(0..=24).contains(&h) || !(0..60).contains(&m) || !(0..=60).contains(&s) {
        return None;
    }
    let t = d.days() * DAY + h * 3600 + m * 60 + s;
    Some((if v.ends_with(['Z', 'z']) { to_local(t) } else { t }, false))
}

/// `PT1H30M`, `P2D`, `P1W` → seconds. Negative lengths and months are not lengths an event can have.
fn length(v: &str) -> Option<i64> {
    let v = v.trim();
    let v = v.strip_prefix('+').unwrap_or(v).strip_prefix('P')?;
    let (mut total, mut num, mut time, mut any) = (0i64, String::new(), false, false);
    for c in v.chars() {
        let k = match c {
            '0'..='9' => {
                num.push(c);
                continue;
            }
            'T' if num.is_empty() && !time => {
                time = true;
                continue;
            }
            'W' | 'D' if !time => DAY * if c == 'W' { 7 } else { 1 },
            'H' if time => 3600,
            'M' if time => 60,
            'S' if time => 1,
            _ => return None,
        };
        total = total.checked_add(num.parse::<i64>().ok()?.checked_mul(k)?)?;
        num.clear();
        any = true;
    }
    (any && num.is_empty()).then_some(total.min(LONGEST))
}

/// Editors of Windows may save as UTF-16: the same as UTF-8, or `None` if it is no such text.
fn narrow(bytes: &[u8]) -> Option<Vec<u8>> {
    let (little, rest) = match bytes {
        [0xff, 0xfe, rest @ ..] => (true, rest),
        [0xfe, 0xff, rest @ ..] => (false, rest),
        // Without the mark. It begins with a B.
        [b'B' | b'b', 0, ..] => (true, bytes),
        [0, b'B' | b'b', ..] => (false, bytes),
        _ => return None,
    };
    let units = rest.as_chunks::<2>().0.iter().map(|c| if little { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) });
    Some(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect::<String>().into_bytes())
}
/// The text of a calendar as it came. Long lines are broken after so many bytes, also in the middle of a letter, so they are put
/// together before anything is taken for one.
pub fn text(bytes: &[u8]) -> String {
    let narrow = narrow(bytes);
    let bytes = narrow.as_deref().unwrap_or(bytes);
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut whole = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(at) = rest.iter().position(|b| *b == b'\n') {
        let (line, tail) = (rest[..at].strip_suffix(b"\r").unwrap_or(&rest[..at]), &rest[at + 1..]);
        whole.extend_from_slice(line);
        rest = match tail {
            [b' ' | b'\t', more @ ..] => more,
            _ => {
                whole.push(b'\n');
                tail
            }
        };
    }
    whole.extend_from_slice(rest);
    String::from_utf8_lossy(&whole).into_owned()
}
/// What a calendar calls itself, if it does.
pub fn name(text: &str) -> Option<String> {
    let head = text.lines().take_while(|l| !l.trim_end().eq_ignore_ascii_case("BEGIN:VEVENT")).filter_map(property);
    let name = head.filter(|p| p.0 == "X-WR-CALNAME" || p.0 == "NAME").map(|p| unescape(p.2)).find(|n| !n.is_empty())?;
    Some(name.chars().take(TITLE).collect())
}

/// Whether this is a calendar with nothing missing at its end, as there is after a connection that broke off. Some servers
/// put a note of their own behind it.
pub fn whole(text: &str) -> bool {
    let last = text.lines().rev().map(str::trim).find(|l| ["BEGIN:VCALENDAR", "END:VCALENDAR"].iter().any(|p| l.eq_ignore_ascii_case(p)));
    last.is_some_and(|l| l.len() == "END:VCALENDAR".len())
}

/// The lines of a calendar: the long ones put together again, and what begins or ends a part in capitals.
fn unfold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            out.push_str(rest);
            continue;
        }
        out.push('\n');
        let from = out.len();
        out.push_str(line);
        if ["BEGIN:", "END:"].iter().any(|p| line.get(..p.len()).is_some_and(|l| l.eq_ignore_ascii_case(p))) {
            out[from..].make_ascii_uppercase();
        }
    }
    out
}

/// Everything touching `from..to` (days, `to` excluded). `to_local` turns UTC seconds into local ones.
pub fn events(text: &str, from: Date, to: Date, to_local: &dyn Fn(i64) -> i64) -> Vec<Event> {
    let unfolded = unfold(text);
    let (lo, hi) = (from.days() * DAY, to.days() * DAY);
    // No two clocks in the world are further apart.
    const APART: i64 = 2 * DAY;
    let zones = zones(&unfolded, hi + APART);
    // A time, whether it is a whole day, and the zone it is written in. Whole days are the same everywhere, and a time in a
    // zone nobody knows is taken as a local one, which is said.
    let read = |params: &str, val: &str| {
        let (t, day) = stamp(val, &|u| u)?;
        let name = if val.ends_with(['Z', 'z']) { Some("UTC") } else { tzid(params) };
        Some((t, day, zones.iter().find(|z| !day && name == Some(z.name.as_str()))))
    };
    let here = |t: i64, zone: Option<&Zone>| zone.map_or(t, |z| to_local(z.utc(t)));
    let local = |params: &str, val: &str| read(params, val).map(|(t, _, zone)| here(t, zone));
    let mut raws: Vec<Raw> = Vec::new();
    let mut cur: Option<Raw> = None;
    let mut nested = 0usize;
    for (name, params, val) in unfolded.lines().filter_map(property) {
        match (name.as_str(), val) {
            // An alarm that was never closed belongs to the event before.
            ("BEGIN", "VEVENT") => (cur, nested) = (Some(Raw::default()), 0),
            // Many years of appointments are mostly past ones.
            ("END", "VEVENT") if raws.len() < ENTRIES => raws.extend(cur.take().filter(|r| !r.over(lo - APART))),
            ("BEGIN", _) if cur.is_some() => nested += 1,
            ("END", _) if cur.is_some() => nested = nested.saturating_sub(1),
            _ => {}
        }
        let Some(r) = cur.as_mut().filter(|_| nested == 0) else { continue };
        // First the fields that are there for it, then those in which it stands among other words.
        let good = match name.as_str() {
            "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" | "CONFERENCE" => 0,
            "URL" => 1,
            "LOCATION" => 2,
            "DESCRIPTION" => 3,
            _ => u8::MAX,
        };
        if good < r.link.as_ref().map_or(u8::MAX, |l| l.0) {
            let end = (0..=WORDS.min(val.len())).rfind(|i| val.is_char_boundary(*i)).unwrap_or(0);
            r.link = crate::meet::link(&unescape(&val[..end])).map(|l| (good, l)).or(r.link.take());
        }
        match name.as_str() {
            "SUMMARY" => r.title = unescape(val).chars().take(TITLE).collect(),
            "LOCATION" => r.place = unescape(val).chars().take(PLACE).collect(),
            "DTSTART" => {
                r.start = read(params, val);
                r.unknown_zone = tzid(params).filter(|n| !n.is_empty() && !val.ends_with('Z') && r.start.is_some_and(|s| !s.1 && s.2.is_none()));
            }
            "DTEND" => r.end = read(params, val).map(|(t, _, zone)| (t, zone)),
            "DURATION" => r.length = length(val),
            "RRULE" => r.rule = val.to_ascii_uppercase(),
            "EXDATE" => r.skip.extend(val.split(',').filter_map(|v| local(params, v))),
            // It can be a time with a length. The length of the event has to do.
            "RDATE" => r.more.extend(val.split(',').filter_map(|v| read(params, v.split('/').next()?)).map(|(t, _, zone)| (t, zone))),
            "RECURRENCE-ID" => {
                r.recurrence_id = local(params, val);
                r.onwards = params.to_ascii_uppercase().split(';').any(|p| p == "RANGE=THISANDFUTURE");
            }
            "UID" => r.uid = val.to_string(),
            "STATUS" => r.cancelled = val.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    let moved: HashSet<(&str, i64)> = raws.iter().filter_map(|r| r.recurrence_id.map(|t| (r.uid.as_str(), t))).collect();
    // "This and all following": from when on, which entry says so, and how much later or earlier they are than they were.
    let mut onwards: HashMap<&str, Vec<(i64, usize, i64)>> = HashMap::new();
    for (at, r) in raws.iter().enumerate().filter(|r| r.1.onwards) {
        let Some(was) = r.recurrence_id else { continue };
        let is = r.start.map_or(was, |s| here(s.0, s.2));
        onwards.entry(&r.uid).or_default().push((was, at, (is - was).clamp(-LATER, LATER)));
    }
    onwards.values_mut().for_each(|v| v.sort());
    let mut steps = STEPS;
    // Start, number of the event and end, with the last start on top: when more happens than fits, that one has to go.
    let mut kept: BinaryHeap<(i64, usize, i64)> = BinaryHeap::new();
    // When it begins here, and how long it takes by these clocks.
    let long = |r: &Raw| {
        let (first, all_day, zone) = r.start?;
        let start = here(first, zone);
        let end = r.end.map(|(t, zone)| here(t, zone)).or(r.length.map(|l| start + l)).unwrap_or(start + if all_day { DAY } else { 0 });
        Some((start, (end - start).max(0)))
    };
    for (at, r) in raws.iter().enumerate() {
        let (Some((first, _, zone)), Some((_, len))) = (r.start, long(r)) else { continue };
        if r.cancelled {
            continue;
        }
        // The clocks here may change while it lasts, on one of its days and not on the others. So where the zone is known, each
        // one takes as long as the first really does. A length in days ends at the same time of the day.
        let real = match (r.end, r.length) {
            (Some((end, there)), _) => zone.zip(there).map(|(a, b)| (b.utc(end) - a.utc(first)).max(0)),
            (None, length) => length.filter(|l| l % DAY != 0),
        };
        let span = |t: i64, zone: Option<&Zone>| {
            let start = here(t, zone);
            (start, zone.zip(real).map_or(start + len, |(z, real)| to_local(z.utc(t) + real)))
        };
        let later: &[(i64, usize, i64)] = if r.recurrence_id.is_none() { onwards.get(r.uid.as_str()).map_or(&[], |v| v) } else { &[] };
        let mut spans = vec![];
        if r.rule.is_empty() || r.recurrence_id.is_some() {
            spans.push(span(first, zone));
        } else {
            // Those that were moved may come from outside of what is looked at.
            let far = later.iter().map(|l| l.2.abs() + long(&raws[l.1]).map_or(0, |l| l.1)).max().unwrap_or(0).max(len) + APART;
            // It repeats by the clocks of its zone. Those here may change on another day, so each one is translated by itself.
            repeat(&r.rule, first, lo - far, hi + far, &|u| zone.map_or_else(|| to_local(u), |z| z.clock(u)), &mut steps, &mut |t| spans.push(span(t, zone)));
        }
        spans.extend(r.more.iter().map(|&(t, zone)| span(t, zone)));
        spans.sort();
        spans.dedup_by_key(|s| s.0);
        let skip: HashSet<i64> = r.skip.iter().copied().collect();
        for (s, end) in spans {
            let gone = skip.contains(&s) || r.recurrence_id.is_none() && moved.contains(&(r.uid.as_str(), s));
            // What was said last about this one and all that follow.
            let (s, end, at) = match later.iter().rfind(|l| l.0 <= s) {
                Some(l) if raws[l.1].cancelled => continue,
                Some(&(_, at, by)) => (s + by, s + by + long(&raws[at]).map_or(end - s, |l| l.1), at),
                None => (s, end, at),
            };
            if !gone && s < hi && (end > lo || s >= lo) {
                if kept.len() == EVENTS {
                    if kept.peek().is_some_and(|k| k.0 <= s) {
                        continue;
                    }
                    kept.pop();
                }
                kept.push((s, at, end));
            }
        }
    }
    let mut out: Vec<Event> = kept
        .into_iter()
        .map(|(start, at, end)| {
            let r = &raws[at];
            Event {
                title: r.title.clone(),
                place: r.place.clone(),
                link: r.link.as_ref().map(|l| l.1.clone()),
                start,
                end,
                all_day: r.start.is_some_and(|x| x.1),
                feed: 0,
                unknown_zone: r.unknown_zone.map(|z| unescape(z).chars().take(TITLE).collect()),
            }
        })
        .collect();
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(body: &str, from: Date, days: i64) -> Vec<(String, String)> {
        let t = format!("BEGIN:VCALENDAR\r\n{}\r\nEND:VCALENDAR", body.replace('\n', "\r\n"));
        events(&t, from, from.add(days), &|u| u + 3600).into_iter().map(|e| (e.title, format!("{} {}", Date::of(e.start).key(), crate::date::clock(crate::date::minutes(e.start), true)))).collect()
    }
    #[test]
    fn a_small_z_is_the_time_of_greenwich_too() {
        let day = Date::new(2026, 12, 28);
        let of =
            |z: &str| events(&format!("BEGIN:VEVENT\nDTSTART:20261228T090000{z}\nDTEND:20261228T100000{z}\nRRULE:FREQ=DAILY;UNTIL=20261229T090000{z}\nEND:VEVENT"), day, day.add(5), &|u| u + 330 * 60);
        for (z, at) in [("Z", 870), ("z", 870), ("", 540)] {
            let all = of(z);
            assert_eq!(all.iter().map(|e| (e.start, e.end)).collect::<Vec<_>>(), [0, 1].map(|d| (day.add(d).at(at), day.add(d).at(at + 60))), "{z:?}");
        }
    }
    #[test]
    fn a_calendar_saved_by_an_editor_of_windows() {
        let says = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:École\r\nBEGIN:VEVENT\r\nSUMMARY:Un long titre 🗓 et sa sui\r\n te\r\nDTSTART:20261224T130000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let wide = |mark: bool, of: fn(u16) -> [u8; 2]| mark.then_some(0xfeff).into_iter().chain(says.encode_utf16()).flat_map(of).collect::<Vec<u8>>();
        let plain = text(says.as_bytes());
        for (what, b) in [
            ("UTF-8 with a mark", [&[0xef, 0xbb, 0xbf], says.as_bytes()].concat()),
            ("little", wide(true, u16::to_le_bytes)),
            ("big", wide(true, u16::to_be_bytes)),
            ("little without a mark", wide(false, u16::to_le_bytes)),
            ("big without a mark", wide(false, u16::to_be_bytes)),
        ] {
            let t = text(&b);
            assert_eq!(t, plain, "{what}");
            assert!(whole(&t) && name(&t).as_deref() == Some("École"), "{what}");
        }
        // Broken in the middle of a letter: the rest is still there, and nothing falls over.
        let mut cut = wide(true, u16::to_le_bytes);
        cut.pop();
        assert!(text(&cut).starts_with("BEGIN:VCALENDAR"));
        assert_eq!((text(&[0xff, 0xfe]), text(&[0xff]).chars().count()), (String::new(), 1));
    }
    #[test]
    fn a_calendar_that_never_ends() {
        let from = Date::new(2026, 12, 1);
        let of = |event: &str, n: usize| events(&format!("BEGIN:VEVENT\nUID:a\n{event}\nEND:VEVENT\n").repeat(n), from, from.add(430), &|u| u);
        let long = "x".repeat(5000);
        let all = of(&format!("SUMMARY:{long}\nLOCATION:{long}\nDTSTART:19000101T100000\nRRULE:FREQ=DAILY"), 5000);
        assert_eq!((all.len(), all[0].title.len(), all[0].place.len()), (EVENTS, TITLE, PLACE));
        assert!(of(&format!("DTSTART:19000101T100000\nRRULE:FREQ=MONTHLY;BYDAY={}1MO;BYSETPOS=9", "MO,".repeat(5000)), 2000).is_empty());
        assert!(of(&format!("DTSTART:20261201T100000\nRRULE:FREQ=DAILY;UNTIL=20261231\nEXDATE:{}", (1..32).map(|d| format!("202612{d:02}T100000,")).collect::<String>().repeat(300)), 20).is_empty());
        // Old and still going on is nothing special.
        assert_eq!(of("DTSTART:19500102T100000\nRRULE:FREQ=DAILY;INTERVAL=2", 1).len(), 215);
        assert_eq!(of("DTSTART:19500102T100000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,MO,TH", 1).len(), 62);
    }
    #[test]
    fn this_one_and_all_that_follow() {
        let series = "BEGIN:VEVENT\nUID:a\nSUMMARY:Standup\nDTSTART:20261201T090000\nDTEND:20261201T093000\nRRULE:FREQ=WEEKLY;COUNT=6\nEXDATE:20261229T090000\nEND:VEVENT\n";
        let of = |more: &str, from: Date, days| {
            let text = format!("{series}{}", more.replace("[", "BEGIN:VEVENT\nUID:a\nRECURRENCE-ID;").replace("]", "\nEND:VEVENT\n"));
            events(&text, from, from.add(days), &|u| u)
                .into_iter()
                .map(|e| format!("{} {} {} {}", e.title, Date::of(e.start).key(), crate::date::clock(crate::date::minutes(e.start), true), (e.end - e.start) / 60))
                .collect::<Vec<_>>()
        };
        let all = |more: &str| of(more, Date::new(2026, 12, 1), 60);
        let thursday = "[RANGE=THISANDFUTURE:20261215T090000\nSUMMARY:Later\nDTSTART:20261217T100000\nDURATION:PT1H]";
        assert_eq!(all(thursday), ["Standup 2026-12-01 9:00 30", "Standup 2026-12-08 9:00 30", "Later 2026-12-17 10:00 60", "Later 2026-12-24 10:00 60", "Later 2027-01-07 10:00 60"]);
        // One of those that follow was moved by itself, and then all of them once more.
        let once = "[VALUE=DATE-TIME:20261222T090000\nSUMMARY:Once\nDTSTART:20261222T200000]";
        let again = "[range=thisandfuture:20270105T090000\nSUMMARY:Back\nDTSTART:20270105T090000]";
        assert_eq!(all(&[again, once, thursday].concat())[2..], ["Later 2026-12-17 10:00 60", "Once 2026-12-22 20:00 0", "Back 2027-01-05 9:00 0"]);
        // Called off from then on.
        assert_eq!(all("[RANGE=THISANDFUTURE:20261215T090000\nSTATUS:CANCELLED]").len(), 2);
        // Only a few days are looked at, and it was moved into them from outside, from either side.
        assert_eq!(of(thursday, Date::new(2027, 1, 7), 1), ["Later 2027-01-07 10:00 60"]);
        assert_eq!(of("[RANGE=THISANDFUTURE:20261215T090000\nSUMMARY:Early\nDTSTART:20261205T090000]", Date::new(2026, 12, 26), 1), ["Early 2026-12-26 9:00 0"]);
    }
    #[test]
    fn a_part_without_its_end_costs_no_event() {
        let event = |n: u8, inside: &str| format!("BEGIN:VEVENT\nUID:{n}\n{inside}\nSUMMARY:{n}\nDTSTART:2026122{n}T100000\nEND:VEVENT\n");
        for broken in ["END:VALARM", "DTSTART:20261221T100000\nBEGIN:VALARM"] {
            let all = list(&(event(1, broken) + &event(2, "") + &event(3, "BEGIN:VALARM\nSUMMARY:no\nEND:VALARM")), Date::new(2026, 12, 20), 10);
            let names: Vec<&str> = all.iter().map(|e| e.0.as_str()).filter(|n| *n != "1" && !n.is_empty()).collect();
            assert_eq!(names, ["2", "3"], "{broken}");
        }
    }
    #[test]
    fn numbers_beyond_all_measure() {
        let from = Date::new(2026, 12, 1);
        let of = |event: &str| events(&format!("BEGIN:VEVENT\nSUMMARY:x\n{event}\nEND:VEVENT\n"), from, from.add(31), &|u| u).len();
        assert_eq!(of("DTSTART:20261201T100000\nDURATION:P106751991167300D"), 1);
        assert_eq!(of("DTSTART:20261201T100000\nRRULE:FREQ=WEEKLY\nDURATION:P106751991167300D"), 5);
        assert_eq!(of("DTSTART:20261201T100000\nRRULE:FREQ=MONTHLY;BYDAY=-9223372036854775808MO,1TU"), 1);
    }
    #[test]
    fn lines_are_broken_between_bytes() {
        // Seventy-five bytes to a line, whatever is there: the "é" has one on each side.
        let whole = "BEGIN:VEVENT\r\nSUMMARY:Réunion 🧈\r\nDTSTART:20261224T100000\r\nEND:VEVENT\r\n";
        for at in 0..whole.len() {
            if whole.as_bytes()[..at].ends_with(b"\r") || whole.as_bytes()[..at].ends_with(b"\n") || at == 0 {
                continue;
            }
            for fold in [&b"\r\n "[..], b"\n\t"] {
                let all = events(&text(&[&whole.as_bytes()[..at], fold, &whole.as_bytes()[at..]].concat()), Date::new(2026, 12, 24), Date::new(2026, 12, 25), &|u| u);
                assert_eq!(all.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Réunion 🧈"], "{at}");
            }
        }
    }
    #[test]
    fn a_full_calendar_keeps_the_first_days() {
        // Sixty events every day are more than fit. What is cut off is at the end, never one of the sixty on the first day.
        let from = Date::new(2026, 12, 1);
        let t: String = (0..60).map(|n| format!("BEGIN:VEVENT\nUID:{n}\nSUMMARY:{n}\nDTSTART:20260101T{:02}0000\nRRULE:FREQ=DAILY\nEND:VEVENT\n", n % 24)).collect();
        let all = events(&t, from, from.add(430), &|u| u);
        assert_eq!(all.len(), EVENTS);
        let first: HashSet<&str> = all.iter().filter(|e| Date::of(e.start) == from).map(|e| e.title.as_str()).collect();
        assert_eq!(first.len(), 60);
        assert!(all.windows(2).all(|w| w[0].start <= w[1].start));
        assert!(Date::of(all[EVENTS - 1].start) < from.add(340));
    }
    #[test]
    fn a_long_past_leaves_room_for_today() {
        let event = |day: &str| format!("BEGIN:VEVENT\nSUMMARY:{day}\nDTSTART:{day}T100000\nEND:VEVENT\n");
        let today = Date::new(2026, 12, 24);
        let of = |many: &str| events(&(event(many).repeat(ENTRIES) + &event("20261224")), today, today.add(1), &|u| u).len();
        assert_eq!((of("20161224"), of("20270101")), (1, 0));
    }
    #[test]
    fn signs_with_a_backslash() {
        for (written, meant) in [
            (r"\\\\srv\\new\\notes", r"\\srv\new\notes"),
            (r"Room 1\, left\; up\nBring tea\NThanks", "Room 1, left; up Bring tea Thanks"),
            (r"a\\, b", r"a\, b"),
            (r"C:\temp", r"C:\temp"),
            ("end\\", "end\\"),
        ] {
            assert_eq!(unescape(written), meant, "{written}");
        }
    }
    #[test]
    fn meetings_and_where_they_are_written() {
        let from = Date::new(2026, 12, 24);
        let link = |fields: &str| events(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261224T130000\n{fields}\nEND:VEVENT"), from, from.add(1), &|u| u).remove(0).link;
        let (meet, zoom) = ("https://meet.google.com/abc-defg-hij", "https://zoom.us/j/1?pwd=a");
        for field in ["X-GOOGLE-CONFERENCE:", "CONFERENCE;VALUE=URI;FEATURE=AUDIO,VIDEO:", "X-MICROSOFT-SKYPETEAMSMEETINGURL:", "URL:", "LOCATION:Room 4\\, ", "DESCRIPTION:Hello\\n\\nJoin: "] {
            assert_eq!(link(&format!("{field}{meet}")).as_deref(), Some(meet), "{field}");
            assert_eq!(link(&format!("DESCRIPTION:{zoom}\n{field}{meet}")).as_deref(), Some(if field.starts_with("DESC") { zoom } else { meet }), "{field}");
        }
        assert_eq!(link("DESCRIPTION:Join\\nhttps://zoom.us/j/\n 1?pwd=a\\nBye").as_deref(), Some(zoom), "folded");
        assert_eq!(link(&format!("X-GOOGLE-CONFERENCE:https://evil.tld/\nLOCATION:{zoom}")).as_deref(), Some(zoom));
        assert_eq!(link(&format!("COMMENT:{zoom}\nBEGIN:VALARM\nDESCRIPTION:{zoom}\nEND:VALARM")), None);
        assert_eq!(link(&format!("DESCRIPTION:{}{zoom}", "é".repeat(WORDS))), None);
    }
    #[test]
    fn an_unbalanced_alarm_does_not_hide_the_next_event() {
        for alarm in ["BEGIN:VALARM", "END:VALARM"] {
            let first = format!("BEGIN:VEVENT\n{alarm}\nEND:VEVENT");
            let next = "BEGIN:VEVENT\nSUMMARY:Lunch\nDTSTART:20261224T120000\nEND:VEVENT";
            let r = list(&format!("{first}\n{next}"), Date::new(2026, 12, 24), 1);
            assert_eq!(r, [("Lunch".to_string(), "2026-12-24 12:00".to_string())]);
        }
    }
    #[test]
    fn parts_in_any_capitals() {
        for write in [str::to_uppercase as fn(&str) -> String, str::to_lowercase] {
            let zone = NEW_YORK.lines().map(|l| if l.starts_with("BEGIN") || l.starts_with("END") { write(l) } else { l.into() }).collect::<Vec<_>>().join("\n");
            let event = "SUMMARY:x\nDTSTART;TZID=America/New_York:20261207T093000";
            let r = list(&format!("{zone}\n{}\n{event}\n{}", write("Begin:VEvent"), write("End:VEvent")), Date::new(2026, 12, 7), 1);
            assert_eq!(r, [("x".to_string(), "2026-12-07 15:30".to_string())]);
        }
    }
    #[test]
    fn single_folded_and_utc() {
        let r = list("BEGIN:VEVENT\nSUMMARY:Design\\, rev\n iew\nDTSTART:20261224T130000Z\nDTEND:20261224T140000Z\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT", Date::new(2026, 12, 24), 1);
        assert_eq!(r, [("Design, review".to_string(), "2026-12-24 14:00".to_string())]);
    }
    /// The way Google writes it.
    const NEW_YORK: &str = "BEGIN:VTIMEZONE\nTZID:America/New_York\nBEGIN:DAYLIGHT\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nDTSTART:19700308T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\nEND:DAYLIGHT\nBEGIN:STANDARD\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nDTSTART:19701101T020000\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\nEND:STANDARD\nEND:VTIMEZONE";
    #[test]
    fn other_time_zones() {
        let at = |event: &str, from: Date, days| list(&format!("{NEW_YORK}\nBEGIN:VEVENT\nUID:a\nSUMMARY:x\n{event}\nEND:VEVENT"), from, days).into_iter().map(|e| e.1).collect::<Vec<_>>();
        let standup = "DTSTART;TZID=America/New_York:20261207T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO";
        assert_eq!(at(standup, Date::new(2026, 12, 21), 7), ["2026-12-21 15:30"]);
        assert_eq!(at(standup, Date::new(2027, 3, 8), 14), ["2027-03-08 15:30", "2027-03-15 14:30"], "they change their clocks, we do not");
        assert_eq!(at("DTSTART;TZID=America/New_York:20261204T200000\nRRULE:FREQ=WEEKLY;BYDAY=FR", Date::new(2026, 12, 12), 7), ["2026-12-12 2:00"], "still Friday over there");
        assert_eq!(
            at(
                "DTSTART;TZID=America/New_York:20261207T093000\nRRULE:FREQ=DAILY;UNTIL=20261211T143000Z\nEXDATE;TZID=America/New_York:20261208T093000\nEXDATE:20261209T143000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID;TZID=America/New_York:20261210T093000\nDTSTART;TZID=America/New_York:20261210T110000",
                Date::new(2026, 12, 7), 7),
            ["2026-12-07 15:30", "2026-12-10 17:00", "2026-12-11 15:30"]
        );
        assert_eq!(at("DTSTART;VALUE=DATE;TZID=America/New_York:20261224", Date::new(2026, 12, 24), 1), ["2026-12-24 0:00"], "a whole day stays one");
        assert_eq!(at("DTSTART;TZID=Nowhere:20261224T093000", Date::new(2026, 12, 24), 1), ["2026-12-24 9:30"]);
    }
    #[test]
    fn zones_that_are_only_named() {
        zones::tests::know();
        // Here it is an hour later than in UTC, all year round.
        let at = |event: &str, from: Date, days| {
            let t = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:x\n{event}\nEND:VEVENT\nEND:VCALENDAR");
            events(&t, from, from.add(days), &|u| u + 3600).into_iter().map(|e| (crate::date::clock(crate::date::minutes(e.start), true), e.unknown_zone)).collect::<Vec<_>>()
        };
        let known = |s: &str| (s.to_string(), None);
        let (winter, summer) = (Date::new(2026, 12, 1), Date::new(2026, 7, 1));
        for zone in ["Europe/Paris", "\"Europe/Paris\"", "Romance Standard Time", "/mozilla.org/20050126_1/Europe/Paris"] {
            assert_eq!(at(&format!("DTSTART;TZID={zone}:20261201T100000"), winter, 1), [known("10:00")], "{zone}");
            assert_eq!(at(&format!("DTSTART;TZID={zone}:20260701T100000"), summer, 1), [known("9:00")], "{zone}");
        }
        // Every week over the end of summer time.
        assert_eq!(at("DTSTART;TZID=Europe/Paris:20261019T100000\nRRULE:FREQ=WEEKLY", Date::new(2026, 10, 19), 14), [known("9:00"), known("10:00")]);
        assert_eq!(at("DTSTART;TZID=Asia/Dubai:20261201T100000", winter, 1), [known("7:00")]);
        assert_eq!(at("DTSTART;TZID=Home:20261201T100000", winter, 1), [("10:00".to_string(), Some("Home".to_string()))]);
        // A whole day is the same everywhere, and UTC is UTC whatever else stands there.
        assert_eq!(at("DTSTART;VALUE=DATE;TZID=Home:20261201", winter, 1), [known("0:00")]);
        assert_eq!(at("DTSTART;TZID=Home:20261201T100000Z", winter, 1), [known("11:00")]);
    }
    #[test]
    fn time_zones_of_outlook() {
        let zone = "BEGIN:VTIMEZONE\nTZID:(UTC-05:00) Eastern Time\\, US\nBEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:16010101T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE";
        let r =
            list(&format!("{zone}\nBEGIN:VEVENT\nSUMMARY:x\nDTSTART;TZID=\"(UTC-05:00) Eastern Time, US\":20260601T093000\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1\nEND:VEVENT"), Date::new(2026, 10, 15), 60);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-11-01 15:30", "2026-12-01 15:30"]);
    }
    #[test]
    fn clocks_that_change() {
        let zones = zones(&format!("\n{NEW_YORK}\n"), Date::new(2030, 1, 1).at(0));
        let ny = &zones[1];
        let utc = |m, d, minutes| crate::date::clock(crate::date::minutes(ny.utc(Date::new(2007, m, d).at(minutes))), true);
        // Both examples are from RFC 5545, 3.3.5.
        assert_eq!(utc(11, 4, 90), "5:30", "twice that night, and the first time is meant");
        assert_eq!(utc(3, 11, 150), "7:30", "never that night, so it is an hour later");
        for (m, d) in [(1, 1), (3, 10), (3, 12), (7, 1), (11, 3), (11, 5)] {
            let t = Date::new(2027, m, d).at(720);
            assert_eq!(ny.clock(ny.utc(t)), t);
        }
    }
    #[test]
    fn utc_does_not_follow_the_clocks_here() {
        let summer = Date::new(2026, 10, 25).at(60);
        let here = |utc| utc + if utc < summer { 7200 } else { 3600 };
        let t = "BEGIN:VEVENT\nDTSTART:20261019T130000Z\nRRULE:FREQ=WEEKLY\nEND:VEVENT";
        let hours: Vec<_> = events(t, Date::new(2026, 10, 19), Date::new(2026, 11, 1), &here).iter().map(|e| crate::date::minutes(e.start) / 60).collect();
        assert_eq!(hours, [15, 14]);
    }
    #[test]
    fn an_event_takes_as_long_on_the_day_the_clocks_change() {
        let ends = |event: &str, day: Date, change: i64, ahead: (i64, i64)| {
            let t = format!("BEGIN:VEVENT\n{event}\nEND:VEVENT");
            let all = events(&t, day.add(-2), day.add(3), &|utc| utc + if utc < change { ahead.0 } else { ahead.1 } * 3600);
            let clock = |t| crate::date::clock(crate::date::minutes(t), true);
            all.iter().map(|e| format!("{} – {}", clock(e.start), clock(e.end))).collect::<Vec<_>>()
        };
        let spring = Date::new(2026, 3, 29);
        for end in ["DTEND:20260328T013000Z", "DURATION:PT1H"] {
            let r = ends(&format!("DTSTART:20260328T003000Z\n{end}\nRRULE:FREQ=DAILY;COUNT=3"), spring, spring.at(60), (1, 2));
            assert_eq!(r, ["1:30 – 2:30", "1:30 – 3:30", "2:30 – 3:30"], "{end}");
        }
        let autumn = Date::new(2026, 10, 25);
        let r = ends("DTSTART:20261024T000000Z\nDTEND:20261024T030000Z\nRDATE:20261025T000000Z,20261026T000000Z", autumn, autumn.at(60), (2, 1));
        assert_eq!(r, ["2:00 – 5:00", "2:00 – 4:00", "1:00 – 4:00"]);
        let r = ends("DTSTART:20260328T100000Z\nDURATION:P1D", spring, spring.at(60), (1, 2));
        assert_eq!(r, ["11:00 – 11:00"], "a day later at the same time");
    }
    #[test]
    fn rules_that_name_months_and_days() {
        let days = |rule: &str, start: &str, n| {
            let r = list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\nEND:VEVENT"), Date::new(2026, 11, 1), n);
            r.into_iter().map(|e| e.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(days("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", "20251127T090000", 400), ["2026-11-26", "2027-11-25"], "Thanksgiving");
        assert_eq!(days("FREQ=YEARLY;BYMONTH=12,11;BYMONTHDAY=24", "20251124T090000", 60), ["2026-11-24", "2026-12-24"]);
        assert_eq!(days("FREQ=MONTHLY;BYMONTHDAY=1,-1", "20251101T090000", 61), ["2026-11-01", "2026-11-30", "2026-12-01", "2026-12-31"]);
        assert_eq!(days("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30", "20260101T090000", 400), [""; 0]);
    }
    #[test]
    fn mixed_case_rules_keep_the_weekdays_and_count() {
        let text = "BEGIN:VEVENT\nSUMMARY:Team Sync\nDTSTART:20261207T090000\nrrule:freq=Weekly;ByDay=mo,We;count=2\nEND:VEVENT";
        let r = list(text, Date::new(2026, 12, 1), 31);
        assert_eq!(r, [("Team Sync".to_string(), "2026-12-07 9:00".to_string()), ("Team Sync".to_string(), "2026-12-09 9:00".to_string())]);
    }
    #[test]
    fn a_calendar_that_was_cut_off() {
        let t = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        assert!(whole(t) && whole(&t.to_lowercase()) && whole(&format!("{t}<!-- cached -->")));
        assert!(!whole(&t[..t.len() - 5]) && !whole("<html>") && !whole("") && !whole(&format!("{t}BEGIN:VCALENDAR\r\n")));
    }
    #[test]
    fn weeks_begin_where_the_rule_says() {
        let days = |rule: &str, start: &str, from: Date, n| {
            let r = list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\nEND:VEVENT"), from, n);
            r.into_iter().map(|e| e.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        // Both examples are from RFC 5545, 3.8.5.3.
        let aug = |start: &str| days(&format!("FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST={start}"), "19970805T090000", Date::new(1997, 8, 1), 31);
        assert_eq!(aug("MO"), ["1997-08-05", "1997-08-10", "1997-08-19", "1997-08-24"]);
        assert_eq!(aug("SU"), ["1997-08-05", "1997-08-17", "1997-08-19", "1997-08-31"]);
        assert_eq!(days("FREQ=WEEKLY;WKST=SU;INTERVAL=2;BYDAY=SU,WE", "20261206T090000", Date::new(2026, 12, 1), 31), ["2026-12-06", "2026-12-09", "2026-12-20", "2026-12-23"]);
    }
    #[test]
    fn weekly_positions_count_only_the_selected_days() {
        let days = |rule: &str, start: &str| {
            let text = format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}T090000\nRRULE:FREQ=WEEKLY;COUNT=2;{rule}\nEND:VEVENT");
            list(&text, Date::new(2026, 12, 1), 31).into_iter().map(|e| e.1).collect::<Vec<_>>()
        };
        assert_eq!(days("BYDAY=FR,MO,WE;BYSETPOS=-1", "20261204"), ["2026-12-04 9:00", "2026-12-11 9:00"]);
        assert_eq!(days("WKST=SU;BYDAY=MO,SU;BYSETPOS=1", "20261206"), ["2026-12-06 9:00", "2026-12-13 9:00"]);
        assert_eq!(days("BYMONTH=12;BYDAY=MO,TU;BYSETPOS=1", "20261201"), ["2026-12-01 9:00", "2026-12-07 9:00"]);
    }
    #[test]
    fn weekly_with_exceptions_and_moves() {
        let r = list(
            "BEGIN:VEVENT\nUID:a\nSUMMARY:Standup\nDTSTART;TZID=Europe/Warsaw:20261130T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\nEXDATE;TZID=Europe/Warsaw:20261225T093000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20261223T093000\nSUMMARY:Standup late\nDTSTART:20261223T110000\nEND:VEVENT",
            Date::new(2026, 12, 21), 7);
        assert_eq!(r.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["2026-12-21 9:30", "2026-12-23 11:00"]);
    }
    #[test]
    fn every_rule_keeps_to_its_months() {
        let days = |rule: &str, start: &str, from: Date, n| {
            let r = list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\nEND:VEVENT"), from, n);
            r.into_iter().map(|e| e.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        let year = |rule: &str, start: &str| days(rule, start, Date::new(2026, 1, 1), 365);
        assert_eq!(year("FREQ=DAILY;BYMONTHDAY=31,-1;COUNT=3", "20260131T090000"), ["2026-01-31", "2026-02-28", "2026-03-31"]);
        assert_eq!(year("FREQ=DAILY;BYMONTHDAY=1;BYDAY=SU;BYMONTH=2,4,11;COUNT=2", "20260201T090000"), ["2026-02-01", "2026-11-01"]);
        assert_eq!(year("FREQ=MONTHLY;BYMONTH=1,4,7,10;BYMONTHDAY=1", "20260101T090000"), ["2026-01-01", "2026-04-01", "2026-07-01", "2026-10-01"], "once a quarter");
        assert_eq!(year("FREQ=WEEKLY;BYDAY=MO;BYMONTH=11", "20261116T090000"), ["2026-11-16", "2026-11-23", "2026-11-30"]);
        assert_eq!(year("FREQ=DAILY;INTERVAL=10;BYMONTH=2,3;COUNT=4", "20260210T090000"), ["2026-02-10", "2026-02-20", "2026-03-02", "2026-03-12"]);
        assert_eq!(days("FREQ=DAILY;BYMONTH=1;COUNT=32", "20260101T090000", Date::new(2027, 1, 1), 31), ["2027-01-01"], "the months between do not count");
    }
    #[test]
    fn rules() {
        let one =
            |rule: &str, start: &str, from: Date, days| list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}\nRRULE:{rule}\nEND:VEVENT"), from, days).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(one("FREQ=DAILY;COUNT=3", "20261224T100000", Date::new(2026, 12, 20), 30).len(), 3);
        assert_eq!(one("FREQ=DAILY;INTERVAL=2;UNTIL=20261230", "20261224T100000", Date::new(2026, 12, 20), 30).len(), 4);
        assert_eq!(one("FREQ=MONTHLY;BYDAY=-1FR", "20261127T100000", Date::new(2026, 12, 1), 31), ["2026-12-25 10:00"]);
        assert_eq!(one("FREQ=MONTHLY;BYDAY=2TU", "20261110T100000", Date::new(2026, 12, 1), 31), ["2026-12-08 10:00"]);
        assert_eq!(one("FREQ=MONTHLY", "20260131T100000", Date::new(2026, 3, 1), 31), ["2026-03-31 10:00"]);
        assert_eq!(one("FREQ=YEARLY", "19900315", Date::new(2027, 3, 1), 31), ["2027-03-15 0:00"]);
        assert_eq!(one("FREQ=SECONDLY", "20261224T100000", Date::new(2026, 12, 24), 1).len(), 1);
    }
    #[test]
    fn dates_that_were_added() {
        let at = |body: &str| list(&format!("{NEW_YORK}\nBEGIN:VEVENT\nUID:a\nSUMMARY:x\n{body}\nEND:VEVENT"), Date::new(2026, 12, 1), 31).into_iter().map(|e| e.1).collect::<Vec<_>>();
        assert_eq!(at("DTSTART:20261201T090000\nRDATE:20261209T100000,20261217T090000\nRDATE:20261203T090000"), ["2026-12-01 9:00", "2026-12-03 9:00", "2026-12-09 10:00", "2026-12-17 9:00"]);
        assert_eq!(at("DTSTART:20261201T090000\nRRULE:FREQ=WEEKLY;COUNT=2\nRDATE:20261208T090000,20261210T090000"), ["2026-12-01 9:00", "2026-12-08 9:00", "2026-12-10 9:00"], "in both is still once");
        assert_eq!(
            at("DTSTART;TZID=America/New_York:20261201T093000\nRDATE;TZID=America/New_York:20261202T093000\nRDATE;VALUE=PERIOD:20261203T143000Z/PT1H"),
            ["2026-12-01 15:30", "2026-12-02 15:30", "2026-12-03 15:30"]
        );
        assert_eq!(at("DTSTART;VALUE=DATE:20261224\nRDATE;VALUE=DATE:20261231"), ["2026-12-24 0:00", "2026-12-31 0:00"]);
        assert_eq!(at("DTSTART:20261201T090000\nRDATE:20261209T090000,20261210T090000\nEXDATE:20261209T090000"), ["2026-12-01 9:00", "2026-12-10 9:00"]);
    }
    #[test]
    fn monthly_plain_weekdays_include_every_match() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261207T090000\nRRULE:FREQ=MONTHLY;BYDAY=MO;COUNT=5\nEND:VEVENT", Date::new(2026, 12, 1), 50);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-12-07 9:00", "2026-12-14 9:00", "2026-12-21 9:00", "2026-12-28 9:00", "2027-01-04 9:00",]);
    }
    #[test]
    fn monthly_weekdays_are_counted_in_date_order() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261207T090000\nRRULE:FREQ=MONTHLY;BYDAY=-1FR,1MO;COUNT=3\nEND:VEVENT", Date::new(2026, 12, 1), 62);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-12-07 9:00", "2026-12-25 9:00", "2027-01-04 9:00"]);
    }
    #[test]
    fn monthly_overlapping_weekdays_count_once() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20260803T090000\nRRULE:FREQ=MONTHLY;BYDAY=1MO,-5MO;COUNT=3\nEXDATE:20260907T090000\nEND:VEVENT", Date::new(2026, 8, 1), 92);
        assert_eq!(r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(), ["2026-08-03 9:00", "2026-10-05 9:00"]);
    }
    #[test]
    fn monthly_weekdays_respect_start_and_until() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261209T090000\nRRULE:FREQ=MONTHLY;BYDAY=WE,MO;UNTIL=20270104T090000\nEND:VEVENT", Date::new(2026, 12, 1), 45);
        assert_eq!(
            r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(),
            ["2026-12-09 9:00", "2026-12-14 9:00", "2026-12-16 9:00", "2026-12-21 9:00", "2026-12-23 9:00", "2026-12-28 9:00", "2026-12-30 9:00", "2027-01-04 9:00",]
        );
    }
    #[test]
    fn monthly_places_among_the_weekdays() {
        let days = |rule: &str| {
            let r = list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261201T090000\nRRULE:FREQ=MONTHLY;{rule}\nEND:VEVENT"), Date::new(2026, 12, 1), 62);
            r.into_iter().map(|e| e.1.split(' ').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(days("BYDAY=TU;BYSETPOS=2"), ["2026-12-08", "2027-01-12"], "the second Tuesday");
        assert_eq!(days("BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1"), ["2026-12-31", "2027-01-29"], "the last working day");
        assert_eq!(days("BYDAY=SA,SU;BYSETPOS=1,-1;COUNT=3"), ["2026-12-05", "2026-12-27", "2027-01-02"]);
    }
    #[test]
    fn daily_keeps_to_its_weekdays() {
        let r = list("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261221T090000\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=7\nEND:VEVENT", Date::new(2026, 12, 21), 14);
        assert_eq!(
            r.iter().map(|e| e.1.as_str()).collect::<Vec<_>>(),
            ["2026-12-21 9:00", "2026-12-22 9:00", "2026-12-23 9:00", "2026-12-24 9:00", "2026-12-25 9:00", "2026-12-28 9:00", "2026-12-29 9:00"]
        );
    }
    #[test]
    fn length_from_duration() {
        let len = |body: &str| {
            let t = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:x\r\n{body}\r\nEND:VEVENT\r\nEND:VCALENDAR");
            events(&t, Date::new(2026, 12, 20), Date::new(2026, 12, 31), &|u| u).into_iter().map(|e| (e.end - e.start) / 60).collect::<Vec<_>>()
        };
        assert_eq!(len("DTSTART:20261222T090000\r\nDURATION:PT1H30M"), [90]);
        assert_eq!(len("DTSTART;VALUE=DATE:20261222\r\nDURATION:P2D"), [2 * 24 * 60]);
        assert_eq!(len("DTSTART:20261222T090000\r\nDURATION:P1W"), [7 * 24 * 60]);
        assert_eq!(len("DTSTART:20261222T090000\r\nDTEND:20261222T100000\r\nDURATION:PT5H"), [60], "DTEND wins");
        for bad in ["P1M", "PT", "P", "-PT1H", "PT1H5", "PTXH"] {
            assert_eq!(len(&format!("DTSTART:20261222T090000\r\nDURATION:{bad}")), [0], "{bad}");
        }
    }
    #[test]
    fn times_that_do_not_exist() {
        let at = |t: &str| list(&format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261222T{t}\nEND:VEVENT"), Date::new(2026, 12, 20), 10).into_iter().map(|e| e.1).collect::<Vec<_>>();
        assert_eq!(at("093000"), ["2026-12-22 9:30"]);
        assert_eq!(at("240000"), ["2026-12-23 0:00"], "midnight, the way some write it");
        for bad in ["250000", "097500", "093099", "-10000", "09-100"] {
            assert!(at(bad).is_empty(), "{bad}");
        }
        // Nor does anything last for all time.
        let forever = format!("BEGIN:VEVENT\nDTSTART:20261222T090000\nDURATION:PT{}S\nEND:VEVENT", i64::MAX);
        let e = events(&forever, Date::new(2026, 12, 20), Date::new(2026, 12, 31), &|u| u);
        assert_eq!(e.iter().map(|e| e.end - e.start).collect::<Vec<_>>(), [LONGEST]);
    }
    #[test]
    fn garbage_is_harmless() {
        assert!(events("BEGIN:VEVENT\nDTSTART:2026\nDTSTART:ąąąąąąąąąąąą\nRRULE:FREQ=WEEKLY;BYDAY=X\nRRULE:FREQ=WEEKLY;BYDAY=€\nEND:VEVENT", Date::new(2026, 1, 1), Date::new(2026, 2, 1), &|x| x)
            .is_empty());
    }
    #[test]
    fn yearly_weekdays_without_a_month_are_counted_across_the_year() {
        let days = |start: &str, rule: &str| {
            let event = format!("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:{start}T090000\nRRULE:FREQ=YEARLY;COUNT=3;{rule}\nEND:VEVENT");
            list(&event, Date::new(2026, 1, 1), 1100).into_iter().map(|e| e.1[..10].to_string()).collect::<Vec<_>>()
        };
        assert_eq!(days("20260105", "BYDAY=1MO"), ["2026-01-05", "2027-01-04", "2028-01-03"]);
        assert_eq!(days("20261225", "BYDAY=-1FR"), ["2026-12-25", "2027-12-31", "2028-12-29"]);
        assert_eq!(days("20260131", "BYMONTHDAY=-1"), ["2026-01-31", "2026-02-28", "2026-03-31"]);
        assert_eq!(days("20260105", "BYDAY=MO;BYSETPOS=1"), ["2026-01-05", "2027-01-04", "2028-01-03"]);
        assert_eq!(days("20260105", "BYMONTH=1,2;BYDAY=1MO"), ["2026-01-05", "2026-02-02", "2027-01-04"]);
        assert_eq!(days("20260518", "BYDAY=20MO"), ["2026-05-18", "2027-05-17", "2028-05-15"], "the 20th Monday");
        assert_eq!(days("20260213", "BYDAY=FR;BYMONTHDAY=13"), ["2026-02-13", "2026-03-13", "2026-11-13"]);
        assert_eq!(days("20260105", ""), ["2026-01-05", "2027-01-05", "2028-01-05"]);
    }
}
