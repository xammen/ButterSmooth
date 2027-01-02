//! "Dentist tomorrow 3pm" / "Dentiste demain à 15h" / "Dentysta jutro 15:30" → a title, a day and maybe a time. The words come from the files of the
//! languages, see `Words`.
use crate::date::Date;
use crate::i18n::{locales, words, Locale, Words};
use crate::store::{Often, Repeat};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub day: Date,
    /// Minutes after midnight. `None` means a thing to do, not an appointment.
    pub minutes: Option<i64>,
    /// The same for its end. More than a day has where it goes on after midnight.
    pub end: Option<i64>,
    pub repeat: Repeat,
    /// The text says the day, or the days.
    pub named: bool,
}

type Say<'a> = &'a [&'static Words];
type Of = fn(&Words) -> &Vec<&'static str>;

fn has(say: Say, of: Of, word: &str) -> bool {
    say.iter().any(|w| of(w).contains(&word))
}
/// How many of the words from `at` on are one of these phrases, the longest one counts.
fn phrase(say: Say, of: Of, low: &[String], at: usize) -> Option<usize> {
    let fits = |p: &str| {
        let n = p.split(' ').count();
        (at + n <= low.len() && p.split(' ').zip(&low[at..]).all(|(p, l)| means(say, l, p))).then_some(n)
    };
    say.iter().flat_map(|w| of(w)).filter_map(|p| fits(p)).max()
}
/// The word itself, or with something short that the language puts behind it.
fn means(say: Say, written: &str, word: &str) -> bool {
    written.strip_prefix(word).is_some_and(|end| end.is_empty() || has(say, |w| &w.particles, end))
}
/// How many of the last words are one of these phrases.
fn ends_with(say: Say, of: Of, low: &[String]) -> usize {
    let fits = |p: &str| {
        let n = p.split(' ').count();
        (n <= low.len() && p.split(' ').eq(low[low.len() - n..].iter().map(String::as_str))).then_some(n)
    };
    say.iter().flat_map(|w| of(w)).filter_map(|p| fits(p)).max().unwrap_or(0)
}

/// Words for the evening of today, from this one on: "tonight", "ce soir", "heute Abend", and how many they are. Not where they only
/// belong to something else, as in "le dîner de ce soir", and not next to tomorrow: "Pack tonight, leave tomorrow at 8:30".
fn evening(say: Say, low: &[String], at: usize) -> Option<usize> {
    let n = phrase(say, |w| &w.tonight, low, at)?;
    let tomorrow = |i: usize| phrase(say, |w| &w.tomorrow, low, i).or_else(|| phrase(say, |w| &w.after_tomorrow, low, i)).is_some();
    (ends_with(say, |w| &w.from, &low[..at]) == 0 && !(0..low.len()).any(tomorrow)).then_some(n)
}
/// Whether a time from `at` to `end` is one of this evening. Said before it always, said behind it not after a word like "for":
/// "Pick up the cake at 10:30 for tonight".
fn of_evening(say: Say, low: &[String], at: usize, end: usize) -> (bool, bool) {
    let apart: [Of; 4] = [|w| &w.aims, |w| &w.joiners, |w| &w.during, |w| &w.to];
    let behind = |i: usize| evening(say, low, i).is_some() && apart.iter().all(|of| ends_with(say, *of, &low[..i]) == 0);
    ((0..at).any(|i| evening(say, low, i).is_some()), (end..low.len()).any(behind))
}

/// `15:30`, `3pm`, `15h30`, `下午3点半`.
#[derive(Clone, Copy)]
struct Time {
    h: i64,
    m: Option<i64>,
    pm: Option<bool>,
    /// Said to be a time by more than its digits.
    sure: bool,
    /// Written like a price.
    dotted: bool,
    /// What follows the hour is a word for it, so minutes may still come.
    open: bool,
}
impl Time {
    fn read(say: Say, tok: &str) -> Option<Time> {
        // Some languages put an ending behind it: 15:30'da.
        let tok = tok.split_once(['\'', '’']).filter(|t| !t.1.is_empty() && t.1.chars().all(char::is_alphabetic)).map_or(tok, |t| t.0);
        let tok = say.iter().flat_map(|w| &w.particles).filter_map(|p| tok.strip_suffix(p)).min_by_key(|t| t.len()).unwrap_or(tok);
        let cut = |of: Of| say.iter().flat_map(|w| of(w)).find_map(|p| tok.strip_suffix(p).or_else(|| tok.strip_prefix(p)));
        let (body, pm) = match (cut(|w| &w.pm), cut(|w| &w.am)) {
            (Some(t), _) => (t.trim(), Some(true)),
            (_, Some(t)) => (t.trim(), Some(false)),
            _ => (tok, None),
        };
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let (h, rest) = body.split_at(digits);
        let mut t = Time { h: h.parse().ok().filter(|_| digits <= 2)?, m: None, pm, sure: pm.is_some(), dotted: false, open: false };
        if rest.is_empty() {
            return Some(t);
        }
        t.sure = true;
        if let Some(m) = rest.strip_prefix([':', '.']) {
            t.m = Some(m.parse().ok().filter(|_| m.len() == 2 && m.bytes().all(|c| c.is_ascii_digit()))?);
            t.dotted = rest.starts_with('.') && pm.is_none();
            return Some(t);
        }
        let m = say.iter().flat_map(|w| &w.clock).filter_map(|c| rest.strip_prefix(c)).min_by_key(|m| m.len())?;
        t.open = m.is_empty();
        t.m = if m.is_empty() { None } else { Some(minutes(say, m)?) };
        Some(t)
    }
    fn minutes(&self) -> Option<i64> {
        let h = match self.pm {
            Some(p) if self.h <= 12 => self.h % 12 + if p { 12 } else { 0 },
            Some(false) => return None,
            _ => self.h,
        };
        let m = self.m.unwrap_or(0);
        (h < 24 && m < 60).then_some(h * 60 + m)
    }
}
/// The part after the hour: `30`, `30分`, or half of it.
fn minutes(say: Say, m: &str) -> Option<i64> {
    if ["半", "반"].contains(&m) {
        return Some(30);
    }
    let n = m.bytes().take_while(u8::is_ascii_digit).count();
    ((1..=2).contains(&n) && (n == 2 && m.len() == 2 || has(say, |w| &w.minutes, &m[n..]))).then(|| m[..n].parse().ok())?
}

/// A time that begins at this word: minutes after midnight, how many words it takes, and whether it could be a price. `ends`: it is
/// the end of something.
fn time_at(say: Say, low: &[String], at: usize, ends: bool) -> Option<(i64, usize, bool)> {
    // "à midi"
    let named: [(Of, i64); 2] = [(|w| &w.noon, 12 * 60), (|w| &w.midnight, 0)];
    if let Some(t) = named.into_iter().find_map(|(of, m)| Some((m, phrase(say, of, low, at)?, false))) {
        return Some(t);
    }
    // The part of the day and how many words it takes: "pm", "de la tarde".
    let half = |i: usize| {
        let pm = phrase(say, |w| &w.pm, low, i).map(|n| (true, n));
        pm.or_else(|| Some((false, phrase(say, |w| &w.am, low, i)?)))
    };
    let mut i = at;
    let before = half(at);
    i += before.map_or(0, |h| h.1);
    let mut t = Time::read(say, low.get(i)?)?;
    i += 1;
    // "5 часов дня" is one phrase for the part of the day.
    if half(i).is_none() && low.get(i).is_some_and(|w| say.iter().flat_map(|s| &s.clock).any(|c| means(say, w, c))) {
        // "15 Uhr", or "15.30 Uhr"
        (t.sure, t.open, t.dotted) = (true, t.m.is_none(), false);
        i += 1;
    }
    if t.open {
        if let Some(m) = low.get(i).and_then(|m| minutes(say, m)) {
            t.m = Some(m);
            i += 1;
        }
    }
    // In front of a mere number "am" is an ordinary word: "Arzt am 3 Mai", "I am 5 minutes late".
    let before = before.filter(|_| t.sure || low[at] != "am");
    let after = half(i).filter(|_| before.is_none() && t.pm.is_none());
    i += after.map_or(0, |h| h.1);
    t.pm = t.pm.or(before.or(after).map(|h| h.0));
    t.dotted &= t.pm.is_none();
    (t.sure || t.pm.is_some()).then_some(())?;
    if t.pm.is_none() {
        let (before, behind) = of_evening(say, low, at, i);
        match t.h {
            5..=11 if before || behind => t.pm = Some(true),
            // "ce soir 21h-12h" ends at midnight.
            12 if before && ends => t.h = 0,
            // Neither noon nor last night can be meant, and the day after is not ours to guess.
            0..=4 | 12 if before && !ends => return None,
            _ => {}
        }
    }
    Some((t.minutes()?, i - at, t.dotted))
}

/// `14h-15h30` and `3-4pm` as three words, the way they are understood. Only where the end is a time beyond doubt.
fn split_range(say: Say, tok: &str) -> Option<[String; 3]> {
    let (a, b) = tok.split_once(['-', '–', '—']).filter(|t| !t.0.is_empty())?;
    let (from, to) = (Time::read(say, a)?, Time::read(say, b)?);
    if from.dotted || to.dotted || !to.sure {
        return None;
    }
    let end = to.minutes()?;
    // "11-1pm" begins in the morning.
    let sure = from.sure;
    let start = [Time { pm: from.pm.or(to.pm), ..from }, from].iter().filter_map(Time::minutes).find(|s| *s < end || sure)?;
    let write = |m: i64| format!("{}:{:02}", m / 60, m % 60);
    Some([write(start), "-".into(), write(end)])
}
/// Where it ends, if that is said from this word on.
fn end_at(say: Say, low: &[String], at: usize) -> Option<(i64, usize)> {
    let n = if matches!(low.get(at)?.as_str(), "-" | "–" | "—") { 1 } else { phrase(say, |w| &w.to, low, at)? };
    let (m, k, _) = time_at(say, low, at + n, true)?;
    Some((m, n + k))
}
/// "pendant 1h30": how long it takes, in minutes.
fn lasts(say: Say, low: &[String], at: usize) -> Option<(i64, usize)> {
    let n = phrase(say, |w| &w.during, low, at)?;
    (1..=4).rev().filter(|k| at + n + k <= low.len()).find_map(|k| {
        let text = low[at + n..at + n + k].join(" ");
        // With a unit: "for 2" is about people.
        let secs = length(say, &text).filter(|_| text.contains(char::is_alphabetic))?;
        Some((secs / 60, n + k)).filter(|l| l.0 > 0)
    })
}
fn unit(w: &Words, i: usize) -> &Vec<&'static str> {
    static NONE: Vec<&str> = Vec::new();
    w.units.get(i).unwrap_or(&NONE)
}
/// "tous les lundis", "every 2 weeks": how often, the day of the week if there is one, and how many words that takes.
fn repeat_at(say: Say, low: &[String], at: usize) -> Option<(Repeat, Option<usize>, usize)> {
    let mut n = phrase(say, |w| &w.every, low, at)?;
    let number = low.get(at + n).and_then(|t| t.parse::<u8>().ok()).filter(|k| (2..=99).contains(k));
    n += number.is_some() as usize;
    let units: [(Of, Often); 5] =
        [(|w| unit(w, 0), Often::Daily), (|w| unit(w, 1), Often::Weekdays), (|w| unit(w, 2), Often::Weekly), (|w| unit(w, 3), Often::Monthly), (|w| unit(w, 4), Often::Yearly)];
    let of = units.into_iter().filter_map(|(of, often)| Some((often, phrase(say, of, low, at + n)?))).max_by_key(|u| u.1);
    if let Some((often, k)) = of {
        return Some((Repeat::new(often, number.unwrap_or(1)), None, n + k));
    }
    let day = low.get(at + n).filter(|_| number.is_none())?;
    let is = |word: &str| (0..7).find(|i| say.iter().any(|w| w.days.get(*i).is_some_and(|d| d.contains(&word))));
    let day = is(day).or_else(|| is(day.strip_suffix('s')?))?;
    Some((Repeat::new(Often::Weekly, 1), Some(day), n + 1))
}
/// `5`, `5th`, `1er`, `1º`
fn day_number(tok: &str) -> Option<u8> {
    let n = tok.bytes().take_while(u8::is_ascii_digit).count();
    let d = tok[..n].parse().ok().filter(|d| (1..=31).contains(d))?;
    ["", "st", "nd", "rd", "th", "er", "º", "°", "."].contains(&&tok[n..]).then_some(d)
}
/// "5 janvier", "5 de enero", "January 5th", and the year if it is said. Without one the next that comes.
fn date_at(say: Say, low: &[String], at: usize, today: Date) -> Option<(Date, usize)> {
    let month = |i: usize| low.get(i).and_then(|t| say.iter().find_map(|w| w.months.iter().position(|m| m.to_lowercase() == *t))).map(|m| m as u8 + 1);
    let day = |i: usize| low.get(i).and_then(|t| day_number(t));
    // The word between them, if there is one.
    let of = |i: usize| phrase(say, |w| &w.from, low, i).unwrap_or(0);
    let (d, m, n) = match day(at).zip(month(at + 1 + of(at + 1))) {
        Some((d, m)) => (d, m, 2 + of(at + 1)),
        None => (day(at + 1)?, month(at)?, 2),
    };
    let real = |y: i32| Some(Date::new(y, m, d)).filter(|x| x.d <= x.month_len());
    let year = at + n + of(at + n);
    if let Some(y) = low.get(year).filter(|t| t.len() == 4).and_then(|t| t.parse().ok()).filter(|y| (2000..2200).contains(y)) {
        return Some((real(y)?, year + 1 - at));
    }
    // The 29th of February may be years away.
    Some(((today.y..today.y + 9).filter_map(real).find(|x| *x >= today)?, n))
}

/// A short form is a day after a joiner of its own language ("on sat", "w pt", but not "à mon frère"), or when it is not the first word
/// and nothing but a time follows it ("Dentist sat 3pm", "Dentist sat at 3pm"). Never right after "the", or after "with": that is a name.
fn means_day(say: Say, low: &[String], at: usize, n: usize) -> bool {
    if say.iter().any(|w| w.short.contains(&low[at].as_str()) && ends_with(&[*w], |w| &w.joiners, &low[..at]) > 0) {
        return true;
    }
    let rest = at + n;
    let word = phrase(say, |w| &w.at, low, rest).unwrap_or(0);
    // "so um 15 Uhr" is about three o'clock, not on Sunday.
    if at == 0 || ["the", "with", "mit", "con", "com", "avec"].contains(&low[at - 1].as_str()) || word > 0 && low[at] == "so" {
        return false;
    }
    rest == low.len() || time_at(say, low, rest + word, false).is_some_and(|t| rest + word + t.1 == low.len())
}
/// A day that begins at this word, and how many words it takes.
fn day_at(say: Say, low: &[String], at: usize, today: Date) -> Option<(Date, usize)> {
    if let Some(d) = date_at(say, low, at, today) {
        return Some(d);
    }
    let near: [(Of, i64); 3] = [(|w| &w.today, 0), (|w| &w.tomorrow, 1), (|w| &w.after_tomorrow, 2)];
    let near = near.into_iter().filter_map(|(of, days)| Some((today.add(days), phrase(say, of, low, at)?)));
    let near = near.chain(evening(say, low, at).map(|n| (today, n)));
    let days: [Of; 7] = [|w| &w.days[0], |w| &w.days[1], |w| &w.days[2], |w| &w.days[3], |w| &w.days[4], |w| &w.days[5], |w| &w.days[6]];
    let named = days.into_iter().enumerate().filter_map(|(wd, of)| {
        let n = phrase(say, of, low, at)?;
        if has(say, |w| &w.short, &low[at]) && !means_day(say, low, at, n) {
            return None;
        }
        let ahead = (wd as i64 - today.weekday() as i64).rem_euclid(7);
        // "lundi prochain"
        let n = n + phrase(say, |w| &w.next, low, at + n).unwrap_or(0);
        Some((today.add(if ahead == 0 { 7 } else { ahead }), n))
    });
    near.chain(named).max_by_key(|d| d.1)
}

/// `12月24日` at the beginning as two words, and how much of the text that is.
fn month_day(w: &Words, text: &str) -> Option<(String, usize)> {
    let month = w.months.iter().find(|m| text.starts_with(**m))?;
    let tail = &text[month.len()..];
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    let day = &tail[..digits];
    day_number(day)?;
    let sign = ["日", "号", "號"].iter().find(|s| tail[digits..].starts_with(**s)).map_or(0, |s| s.len());
    Some((format!("{month} {day} "), month.len() + digits + sign))
}
/// `每天`, `每2周` and `每周一` at the beginning as words of their own, and how much of the text that is.
fn repeats(w: &Words, text: &str) -> Option<(String, usize)> {
    let longest = |of: &mut dyn Iterator<Item = &&'static str>, t: &str| of.filter(|p| t.starts_with(**p)).map(|p| p.len()).max();
    let every = longest(&mut w.every.iter(), text)?;
    let digits = text[every..].bytes().take_while(u8::is_ascii_digit).count();
    let of = every + digits;
    let what = longest(&mut w.units.iter().chain(&w.days).flatten(), &text[of..])?;
    let number = if digits > 0 { format!("{} ", &text[every..of]) } else { String::new() };
    Some((format!("{} {number}{} ", &text[..every], &text[of..of + what]), of + what))
}

/// Puts spaces behind a day and a time that some languages write together with the rest: `明日の15時に歯医者`, `明天下午3点看牙医`.
/// Only at the beginning, or it would find some inside of words.
fn apart(w: &'static Words, part: &str) -> String {
    let mut out = String::new();
    let mut rest = part;
    let half = |t: &str| w.am.iter().chain(&w.pm).filter(|h| t.starts_with(**h)).map(|h| h.len()).max();
    // The day of a month and what repeats come first, as in `12月24日下午3点` and `每周一18:30`.
    if let Some((words, end)) = month_day(w, rest).or_else(|| repeats(w, rest)) {
        out += &words;
        rest = &rest[end..];
    }
    // The time that was read last, and how it was written.
    let mut before: Option<(i64, &str)> = None;
    loop {
        // `3点到5点`: the part of the day is only said once.
        if let Some((from, half)) = before.take() {
            let to = w.to.iter().chain(&["-", "–", "—", "~"]).filter(|t| rest.starts_with(**t)).max_by_key(|t| t.len());
            if let Some((sign, tail)) = to.map(|t| (*t, &rest[t.len()..])) {
                let ends = tail.char_indices().map(|(i, c)| &tail[..i + c.len_utf8()]).take(9);
                if let Some(end) = ends.filter(|e| Time::read(&[w], e).is_some_and(|t| t.sure && t.h < 24)).last() {
                    let same = format!("{half}{end}");
                    let later = |t: &str| Time::read(&[w], t).and_then(|t| t.minutes()).is_some_and(|m| m > from);
                    out += if w.to.contains(&sign) { sign } else { "-" };
                    out.push(' ');
                    out += if !later(end) && later(&same) { &same } else { end };
                    out.push(' ');
                    rest = &tail[end.len()..];
                    continue;
                }
            }
        }
        let days = [&w.today, &w.tonight, &w.tomorrow, &w.after_tomorrow].into_iter().chain(&w.days).flatten();
        let day = days.filter(|d| rest.starts_with(**d)).map(|d| d.len()).max();
        let time = || {
            let from = half(rest).unwrap_or(0);
            let ends = rest.char_indices().map(|(i, c)| i + c.len_utf8()).filter(|end| *end > from).take(9);
            let ends = ends.filter(|end| !w.particles.iter().any(|p| rest[..*end].ends_with(p)));
            ends.filter(|end| Time::read(&[w], &rest[..*end]).is_some_and(|t| t.sure && t.h < 24)).last()
        };
        let Some(end) = day.or_else(time) else { break };
        if day.is_none() {
            let said = half(rest).unwrap_or(0);
            before = Time::read(&[w], &rest[..end]).and_then(|t| t.minutes()).map(|m| (m, &rest[..said]));
        }
        let goes_on = |t: &str| t.starts_with(|c: char| c.is_ascii_digit()) || half(t).is_some();
        let mut tail = &rest[end..];
        // `明日の15時` is one time, but `明日の会議の資料` is about the meeting.
        if let Some(t) = w.particles.iter().filter_map(|p| tail.strip_prefix(p).filter(|t| *p != "の" || goes_on(t))).min_by_key(|t| t.len()) {
            tail = t;
        }
        // Where there are such particles, a day without one is the beginning of something else: `今日中に`, or a name.
        if !w.particles.is_empty() && tail.len() + end == rest.len() && !tail.is_empty() && !goes_on(tail) {
            break;
        }
        out += &rest[..end];
        out.push(' ');
        rest = tail;
    }
    out + rest
}

/// `page` is the day that is meant when the text names none.
pub fn parse(text: &str, today: Date, page: Date) -> Option<Entry> {
    read(&words(), text, today, page)
}
fn read(say: Say, text: &str, today: Date, page: Date) -> Option<Entry> {
    let mut text = text.to_string();
    if let Some(w) = say.iter().find(|w| w.no_spaces) {
        text = narrow(&text).split_whitespace().map(|p| apart(w, p) + " ").collect();
    }
    let mut toks: Vec<&str> = text.split_whitespace().collect();
    let mut low: Vec<String> = toks.iter().map(|t| t.trim_matches([',', ';']).to_lowercase().replace('’', "'")).collect();
    if let Some((i, range)) = low.iter().enumerate().find_map(|(i, t)| Some((i, split_range(say, t)?))) {
        toks.splice(i..=i, [toks[i], "", ""]);
        low.splice(i..=i, range);
    }
    let low = low;
    let (mut end, mut long, mut repeat) = (None, None, Repeat::default());
    let mut day = None;
    let mut minutes = None;
    // The places of the words that make the title.
    let mut words: Vec<usize> = Vec::new();
    let drop_joiner = |words: &mut Vec<usize>| {
        let last: Vec<String> = words.iter().map(|i| low[*i].clone()).collect();
        words.truncate(words.len() - ends_with(say, |w| &w.joiners, &last));
    };
    // "12.50" may be a price. It is a time next to a day or after "at", so until then it stays a word: its place, and the time.
    let mut maybe: Option<(usize, i64)> = None;
    let mut after_day = false;
    let mut i = 0;
    while i < toks.len() {
        let beside_day = std::mem::take(&mut after_day);
        if !repeat.on() {
            if let Some((r, weekday, n)) = repeat_at(say, &low, i) {
                repeat = r;
                i += n;
                if let Some(w) = weekday.filter(|_| day.is_none()) {
                    // Today counts: it is one of them.
                    day = Some(today.add((w as i64 - today.weekday() as i64).rem_euclid(7)));
                }
                if r.often == Often::Monthly && day.is_none() {
                    // "tous les mois le 5", or "le 5 de chaque mois"
                    let near = |n: u8| (0..70).map(|k| today.add(k)).find(|d| d.d == n);
                    let gap = (phrase(say, |w| &w.joiners, &low, i).unwrap_or(0), low.get(i).is_some_and(|w| say.iter().any(|s| s.at.contains(&w.as_str()))));
                    let the = |i: usize| low.get(i).is_some_and(|w| w == "the") as usize;
                    let behind = i + gap.0 + the(i + gap.0);
                    let last: Vec<String> = words.iter().map(|i| low[*i].clone()).collect();
                    let of = ends_with(say, |w| &w.from, &last);
                    if let Some(d) = low.get(behind).filter(|_| behind > i && !gap.1).and_then(|t| near(day_number(t)?)) {
                        day = Some(d);
                        i = behind + 1;
                    } else if let Some(d) = last.len().checked_sub(of + 1).filter(|_| of > 0).and_then(|k| near(day_number(&last[k])?)) {
                        day = Some(d);
                        words.truncate(words.len() - of - 1);
                        if words.last().is_some_and(|i| low[*i] == "the") {
                            words.pop();
                        }
                        drop_joiner(&mut words);
                    }
                }
                continue;
            }
        }
        if long.is_none() {
            // Only of something that has a beginning: "Walk the dog for 2 hours" is a thing to do.
            let begins = |from: usize| (from..low.len()).any(|j| time_at(say, &low, j, false).is_some_and(|t| !t.2));
            if let Some((l, n)) = lasts(say, &low, i).filter(|l| minutes.is_some() || begins(i + l.1)) {
                long = Some(l);
                i += n;
                continue;
            }
        }
        if minutes.is_none() {
            if let Some((m, n, dotted)) = time_at(say, &low, i, false) {
                if dotted && !beside_day && ends_with(say, |w| &w.at, &low[..i]) == 0 {
                    maybe = Some((words.len(), m));
                    words.push(i);
                    i += 1;
                    continue;
                }
                minutes = Some(m);
                drop_joiner(&mut words);
                i += n;
                if let Some((to, n)) = end_at(say, &low, i) {
                    // "22h à 2h" ends the next day.
                    let to = if to > m { to } else { to + 1440 };
                    end = Some(to).filter(|to| to - m <= 16 * 60);
                    i += n;
                    // "de 14h à 15h"
                    let last: Vec<String> = words.iter().map(|i| low[*i].clone()).collect();
                    words.truncate(words.len() - ends_with(say, |w| &w.from, &last));
                }
                continue;
            }
        }
        if day.is_none() {
            if let Some((d, n)) = day_at(say, &low, i, today) {
                day = Some(d);
                after_day = true;
                if let Some((_, m)) = maybe.filter(|m| minutes.is_none() && m.0 + 1 == words.len()) {
                    minutes = Some(m);
                    words.pop();
                }
                drop_joiner(&mut words);
                if evening(say, &low, i).is_some() {
                    // "Réserver une table pour ce soir"
                    let last: Vec<String> = words.iter().map(|i| low[*i].clone()).collect();
                    words.truncate(words.len() - ends_with(say, |w| &w.aims, &last));
                }
                i += n;
                continue;
            }
        }
        words.push(i);
        i += 1;
    }
    let title = words.iter().map(|i| toks[*i]).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ").trim_matches([',', ' ']).to_string();
    let end = end.or_else(|| Some(minutes? + long?));
    let named = day.is_some();
    let mut day = day.unwrap_or(page);
    while repeat.often == Often::Weekdays && day.weekday() > 4 {
        day = day.add(1);
    }
    (!title.is_empty()).then_some(Entry { title, day, minutes, end, repeat, named })
}

/// The wide letters and signs of a Chinese or Japanese keyboard as ordinary ones.
fn narrow(text: &str) -> String {
    let one = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        c => c,
    };
    text.chars().map(one).collect()
}
/// `timer 25`, `minutnik 1h 30m`, `10分タイマー` → seconds. The word may be of any language, nothing else is written like this.
pub fn timer(text: &str) -> Option<i64> {
    let text = narrow(text.trim()).to_lowercase();
    locales().iter().map(Locale::words).find_map(|w| {
        let long = w.timer.iter().find_map(|t| {
            let behind = text.strip_prefix(t).filter(|r| w.no_spaces || r.starts_with(char::is_whitespace));
            behind.or_else(|| text.strip_suffix(t).filter(|_| w.no_spaces))
        })?;
        length(&[words(), vec![w]].concat(), long)
    })
}
/// `25`, `10m`, `1h 30m`, `90s`, `1:30` → seconds.
pub fn duration(text: &str) -> Option<i64> {
    length(&words(), &narrow(text))
}
fn length(say: Say, text: &str) -> Option<i64> {
    let t = text.trim().to_lowercase();
    // Reject negative lengths instead of losing a minus or reading "1:-30" as 30 seconds.
    if t.contains(['-', '−']) {
        return None;
    }
    if let Ok(m) = t.parse::<i64>() {
        return (1..=1440).contains(&m).then(|| m * 60);
    }
    if let Some((m, s)) = t.split_once(':') {
        let v = m.trim().parse::<i64>().ok()?.checked_mul(60)?.checked_add(s.trim().parse().ok()?)?;
        return (v > 0 && v <= DAY_MAX).then_some(v);
    }
    let (mut total, mut num) = (0i64, String::new());
    let mut unit = String::new();
    let mut flush = |num: &mut String, unit: &mut String| -> Option<()> {
        if num.is_empty() && unit.is_empty() {
            return Some(());
        }
        let k = match unit.as_str() {
            u if has(say, |w| &w.hours, u) => 3600,
            u if has(say, |w| &w.minutes, u) => 60,
            u if has(say, |w| &w.seconds, u) => 1,
            _ => return None,
        };
        let secs = (num.replace(',', ".").parse::<f64>().ok()? * k as f64).round();
        if !(0.0..=DAY_MAX as f64).contains(&secs) {
            return None;
        }
        total = total.checked_add(secs as i64)?;
        num.clear();
        unit.clear();
        Some(())
    };
    let mut last = ' ';
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        let before = std::mem::replace(&mut last, c);
        // A fraction can start a number (".5h", "1h .5m"), but the comma in "1h,30m" separates units.
        let fraction = matches!(c, '.' | ',') && before.is_whitespace() && chars.peek().is_some_and(char::is_ascii_digit);
        if c.is_ascii_digit() || fraction {
            if !unit.is_empty() {
                flush(&mut num, &mut unit)?;
            } else if !num.is_empty() && before.is_whitespace() {
                return None;
            }
            num.push(c);
        } else if matches!(c, '.' | ',') && !num.is_empty() && unit.is_empty() {
            // "1.5h", or "2,5 min" the way it is written in Polish.
            num.push(c);
        } else if c.is_alphabetic() {
            unit.push(c);
        } else if !c.is_whitespace() && !num.is_empty() && unit.is_empty() {
            // "5-10 min" is not 510 of them.
            return None;
        }
    }
    // Where the hour stands before the minutes in a time of day, as in `1h30`, those have no name here either.
    if unit.is_empty() && !num.is_empty() && say.iter().any(|w| w.clock.iter().any(|c| w.hours.contains(c) && t.contains(c))) {
        unit.push('m');
    }
    flush(&mut num, &mut unit)?;
    (total > 0 && total <= DAY_MAX).then_some(total)
}
const DAY_MAX: i64 = 86_400;

#[cfg(test)]
mod tests {
    use super::*;
    fn say(codes: &[&str]) -> Vec<&'static Words> {
        codes.iter().map(|c| crate::i18n::find(c).unwrap().words()).collect()
    }
    fn some() -> Vec<&'static Words> {
        say(&["en", "pl", "ru"])
    }
    #[test]
    fn understands() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("Dentist 3pm"), Some(("Dentist".into(), t, Some(900))));
        assert_eq!(p("Dentist at 3 pm tomorrow"), Some(("Dentist".into(), t.add(1), Some(900))));
        assert_eq!(p("Call tomorrow 00:-5"), Some(("Call 00:-5".into(), t.add(1), None)));
        assert_eq!(p("Call tomorrow 10:+5"), Some(("Call 10:+5".into(), t.add(1), None)));
        assert_eq!(p("Call tomorrow 00:05"), Some(("Call".into(), t.add(1), Some(5))));
        assert_eq!(p("Dentist at 3 pm, room 5"), Some(("Dentist room 5".into(), t, Some(900))), "as with \"3pm,\"");
        assert_eq!(p("Dentysta jutro o 15:30"), Some(("Dentysta".into(), t.add(1), Some(930))));
        assert_eq!(p("Call Sam on Friday"), Some(("Call Sam".into(), t.add(1), None)));
        assert_eq!(p("Obiad w czwartek 12.00"), Some(("Obiad".into(), t.add(7), Some(720))));
        assert_eq!(p("Стоматолог завтра в 15:30"), Some(("Стоматолог".into(), t.add(1), Some(930))));
        assert_eq!(p("Обед сегодня в 13:00"), Some(("Обед".into(), t, Some(780))));
        assert_eq!(p("Звонок послезавтра"), Some(("Звонок".into(), t.add(2), None)));
        assert_eq!(p("Обед в четверг 12:00"), Some(("Обед".into(), t.add(7), Some(720))));
        for (name, ahead) in [("понедельник", 4), ("вторник", 5), ("среду", 6), ("пятницу", 1), ("субботу", 2), ("воскресенье", 3)] {
            assert_eq!(p(&format!("Звонок в {name}")), Some(("Звонок".into(), t.add(ahead), None)));
        }
        assert_eq!(p("Buy 2 tickets"), Some(("Buy 2 tickets".into(), t, None)));
        assert_eq!(p("15:00"), None);
        assert_eq!(p("  "), None);
    }
    #[test]
    fn a_price_is_not_a_time() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes)).unwrap();
        assert_eq!(p("Pay 12.50"), ("Pay 12.50".into(), t, None));
        assert_eq!(p("Pay 12.50 on Friday"), ("Pay 12.50".into(), t.add(1), None));
        assert_eq!(p("Pay 12.50 at 15:00"), ("Pay 12.50".into(), t, Some(900)));
        assert_eq!(p("Spend it on 12.50"), ("Spend it on 12.50".into(), t, None));
        assert_eq!(p("Obiad o 12.30"), ("Obiad".into(), t, Some(750)));
        assert_eq!(p("Lunch at 12.30"), ("Lunch".into(), t, Some(750)));
        assert_eq!(p("Lunch tomorrow at 12.30"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch tomorrow 12.30"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch 12.30 tomorrow"), ("Lunch".into(), t.add(1), Some(750)));
        assert_eq!(p("Lunch 3.30pm"), ("Lunch".into(), t, Some(930)));
        assert_eq!(p("Lunch 3.30 pm"), ("Lunch".into(), t, Some(930)));
    }
    #[test]
    fn short_day_names_only_where_a_day_is_meant() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes));
        // After a joiner.
        assert_eq!(p("Call Sam on fri"), Some(("Call Sam".into(), t.add(1), None)));
        assert_eq!(p("Kino w pt"), Some(("Kino".into(), t.add(1), None)));
        // Not the first word, and nothing but a time after it.
        assert_eq!(p("Dentist sat 3pm"), Some(("Dentist".into(), t.add(2), Some(900))));
        assert_eq!(p("Dentist sat 3 pm"), Some(("Dentist".into(), t.add(2), Some(900))));
        assert_eq!(p("Dentysta sob 15:30"), Some(("Dentysta".into(), t.add(2), Some(930))));
        assert_eq!(p("Dentist sat"), Some(("Dentist".into(), t.add(2), None)));
        // Ordinary words.
        assert_eq!(p("Watch the sun rise"), Some(("Watch the sun rise".into(), t, None)));
        assert_eq!(p("Watch the sun"), Some(("Watch the sun".into(), t, None)));
        assert_eq!(p("Get wed in Vegas"), Some(("Get wed in Vegas".into(), t, None)));
        assert_eq!(p("Sat exam"), Some(("Sat exam".into(), t, None)));
        // Full names keep working anywhere.
        assert_eq!(p("Saturday brunch"), Some(("brunch".into(), t.add(2), None)));
        assert_eq!(p("Brunch the saturday"), Some(("Brunch the".into(), t.add(2), None)));
    }
    #[test]
    fn other_languages() {
        let t = Date::new(2026, 12, 24); // Thursday
        let all = [
            ("de", "Zahnarzt morgen um 15 Uhr", "Zahnarzt", 1, Some(900)),
            ("de", "Zahnarzt übermorgen 15 Uhr 30", "Zahnarzt", 2, Some(930)),
            ("de", "Essen am Samstag 12.30 Uhr", "Essen", 2, Some(750)),
            ("de", "Arzt am 3 Mai", "Arzt", 130, None),
            ("de", "Am 3. Mai zum Arzt", "zum Arzt", 130, None),
            ("de", "Am 3 Aufgaben arbeiten morgen", "Am 3 Aufgaben arbeiten", 1, None),
            ("de", "Say I am 5 minutes late", "Say I am 5 minutes late", 0, None),
            ("de", "Zahnarzt morgen 10 am", "Zahnarzt", 1, Some(600)),
            ("ko", "치과 PM 3시", "치과", 0, Some(900)),
            ("ko", "치과 AM 12:00", "치과", 0, Some(0)),
            ("ja", "PM 3:00 歯医者", "歯医者", 0, Some(900)),
            ("de", "Kino Sa 20 Uhr", "Kino", 2, Some(1200)),
            ("de", "Was tun", "Was tun", 0, None),
            ("fr", "Dentiste demain à 15h30", "Dentiste", 1, Some(930)),
            ("fr", "déjeuner 13h", "déjeuner", 0, Some(780)),
            ("fr", "Appeler Luc après-demain", "Appeler Luc", 2, None),
            ("fr", "Dîner samedi 20 h", "Dîner", 2, Some(1200)),
            ("es", "Dentista mañana a las 15:30", "Dentista", 1, Some(930)),
            ("es", "Dentista pasado mañana a las 9", "Dentista a las 9", 2, None),
            ("es", "Comer el sábado 14:00", "Comer", 2, Some(840)),
            ("es", "Cena a las 9 de la noche", "Cena", 0, Some(1260)),
            ("it", "Dentista domani alle ore 15:30", "Dentista", 1, Some(930)),
            ("it", "Cena sabato alle 20:00", "Cena", 2, Some(1200)),
            ("pt", "Dentista amanhã às 15h30", "Dentista", 1, Some(930)),
            ("pt", "Ligar depois de amanhã às 9h", "Ligar", 2, Some(540)),
            ("pt", "Jantar no sábado 20:00", "Jantar", 2, Some(1200)),
            ("pt", "A segunda parte", "A segunda parte", 0, None),
            ("pt", "Depois de amanhã, 9h dentista", "dentista", 2, Some(540)),
            ("pt", "Ligar depois de comer", "Ligar depois de comer", 0, None),
            ("pt", "Dentista 9h amanhã", "Dentista", 1, Some(540)),
            ("es", "Dentista el 5 de enero de 2027 a las 16:00", "Dentista", 12, Some(960)),
            ("es", "Dentista el lunes que viene por la mañana a las 9", "Dentista", 4, Some(540)),
            ("es", "Llamar a Ana mañana al mediodía", "Llamar a Ana", 1, Some(720)),
            ("es", "Ir al mar", "Ir al mar", 0, None),
            ("it", "Dentista 1º gennaio alle 9:30", "Dentista", 8, Some(570)),
            ("it", "Pranzo lunedì prossimo a mezzogiorno", "Pranzo", 4, Some(720)),
            ("it", "Mare e sole", "Mare e sole", 0, None),
            ("pt", "Dentista dia 5 de janeiro às 16h", "Dentista", 12, Some(960)),
            ("pt", "Reunião na próxima segunda 9h", "Reunião", 4, Some(540)),
            ("pt", "Almoço amanhã ao meio-dia", "Almoço", 1, Some(720)),
            ("cs", "Zubař zítra v 15:30", "Zubař", 1, Some(930)),
            ("cs", "Oběd v sobotu 12:00", "Oběd", 2, Some(720)),
            ("hu", "Fogorvos holnap 15 óra", "Fogorvos", 1, Some(900)),
            ("hu", "Ebéd szombaton 12:30", "Ebéd", 2, Some(750)),
            ("hu", "Holnapután hívd Annát", "hívd Annát", 2, None),
            ("tr", "Dişçi yarın 15:30'da", "Dişçi", 1, Some(930)),
            ("tr", "Yemek cumartesi saat 13:00", "Yemek", 2, Some(780)),
            ("tr", "Yemek akşam 8", "Yemek", 0, Some(1200)),
            ("tr", "Annemi ara öbür gün", "Annemi ara", 2, None),
            ("vi", "Nha sĩ ngày mai lúc 15h30", "Nha sĩ", 1, Some(930)),
            ("vi", "Ăn trưa thứ bảy 12 giờ", "Ăn trưa", 2, Some(720)),
            ("vi", "Họp 3 giờ chiều", "Họp", 0, Some(900)),
            ("ko", "내일 오후 3시 치과", "치과", 1, Some(900)),
            ("ko", "토요일 12시 30분 점심", "점심", 2, Some(750)),
            ("ko", "내일 15:30에 치과", "치과", 1, Some(930)),
            ("zh-cn", "明天下午3点看牙医", "看牙医", 1, Some(900)),
            ("zh-cn", "周六12点半午餐", "午餐", 2, Some(750)),
            ("zh-cn", "后天 15：30 开会", "开会", 2, Some(930)),
            ("zh-cn", "买2张票", "买2张票", 0, None),
            ("zh-tw", "明天下午3點30分看牙醫", "看牙醫", 1, Some(930)),
            ("zh-tw", "看牙醫 星期六 15:30", "看牙醫", 2, Some(930)),
            ("ja", "明日の15時に歯医者", "歯医者", 1, Some(900)),
            ("ja", "明後日 15時30分 会議", "会議", 2, Some(930)),
            ("ja", "土曜日に買い物", "買い物", 2, None),
            ("ja", "午後３時に電話", "電話", 0, Some(900)),
            ("ja", "明日の会議の資料", "明日の会議の資料", 0, None),
            ("ja", "今日中に返事", "今日中に返事", 0, None),
        ];
        let wrong = all.iter().filter_map(|(code, text, title, ahead, time)| {
            let e = read(&say(&["en", code]), text, t, t)?;
            let got = (e.title.as_str(), e.day.days() - t.days(), e.minutes);
            (got != (*title, *ahead, *time)).then(|| format!("{code}: {text} -> {got:?}"))
        });
        assert_eq!(wrong.collect::<Vec<_>>(), Vec::<String>::new());
    }
    /// Those of them that are read as something else on a Thursday: language, text, title, days ahead, minutes.
    fn misread(all: &[(&str, &str, &str, i64, Option<i64>)]) -> Vec<String> {
        let t = Date::new(2026, 12, 24);
        let read = |(code, text, title, ahead, time): &(&str, &str, &str, i64, Option<i64>)| {
            let e = read(&say(&["en", code]), text, t, t).unwrap_or_else(|| panic!("{text}"));
            let got = (e.title.as_str(), e.day.days() - t.days(), e.minutes);
            (got != (*title, *ahead, *time)).then(|| format!("{code}: {text} -> {got:?}"))
        };
        all.iter().filter_map(read).collect()
    }
    /// "mon" is Monday in English, which is always understood, and "à" stands before a day in French. Together they are no day.
    #[test]
    fn a_word_of_one_language_is_no_day_of_another() {
        let all = [
            ("fr", "Écrire à mon frère à 15h", "Écrire à mon frère", 0, Some(900)),
            ("fr", "Téléphoner à mon frère", "Téléphoner à mon frère", 0, None),
            ("fr", "Passer à mon bureau demain à 15h", "Passer à mon bureau", 1, Some(900)),
            ("fr", "Demander à mon père vendredi 18h", "Demander à mon père", 1, Some(1080)),
            ("en", "Dentist on mon", "Dentist", 4, None),
            ("en", "Lunch on sat with Ann", "Lunch with Ann", 2, None),
            ("de", "Essen am Sa mit Ann", "Essen mit Ann", 2, None),
            ("it", "Cena per ven con Ada", "Cena con Ada", 1, None),
            ("pt", "Jantar na sexta com Ana", "Jantar com Ana", 1, None),
            ("pl", "Kino w pt z Anną", "Kino z Anną", 1, None),
            ("ru", "Кино в пт с Анной", "Кино с Анной", 1, None),
            ("es", "Cena el vie con Ana", "Cena con Ana", 1, None),
        ];
        assert_eq!(misread(&all), Vec::<String>::new());
    }
    #[test]
    fn this_evening_is_in_the_evening() {
        let all = [
            ("en", "Movie tonight at 8:30", "Movie", 0, Some(1230)),
            ("en", "Tonight at 8:30 movie", "movie", 0, Some(1230)),
            ("en", "Movie at 8:30 tonight", "Movie", 0, Some(1230)),
            ("en", "Movie this evening at 8.30", "Movie", 0, Some(1230)),
            ("en", "Tonight dinner with Ann at 7:15", "dinner with Ann", 0, Some(1155)),
            ("en", "Movie tonight 20:30", "Movie", 0, Some(1230)),
            ("en", "Movie tonight 8pm", "Movie", 0, Some(1200)),
            ("fr", "Film ce soir à 8h30", "Film", 0, Some(1230)),
            ("fr", "Film ce soir 8h30", "Film", 0, Some(1230)),
            ("fr", "Ce soir à 8 h 30 film", "film", 0, Some(1230)),
            ("fr", "Film à 8h30 avec Luc ce soir", "Film avec Luc", 0, Some(1230)),
            ("fr", "Dîner ce soir à 20h", "Dîner", 0, Some(1200)),
            ("fr", "Réserver une table pour ce soir à 8h30", "Réserver une table", 0, Some(1230)),
            ("de", "Film heute Abend um 8:30", "Film", 0, Some(1230)),
            ("de", "Heute Abend um 8 Uhr Film", "Film", 0, Some(1200)),
            ("de", "Tisch für heute Abend 8:30", "Tisch", 0, Some(1230)),
            ("es", "Película esta noche a las 8:30", "Película", 0, Some(1230)),
            ("es", "Cena para esta noche 21:00", "Cena", 0, Some(1260)),
            ("it", "Film stasera alle 8:30", "Film", 0, Some(1230)),
            ("it", "Film questa sera alle ore 8:30", "Film", 0, Some(1230)),
            ("pl", "Film dziś wieczorem o 8:30", "Film", 0, Some(1230)),
            ("pl", "Dzisiaj wieczorem 20:30 film", "film", 0, Some(1230)),
            ("pt", "Filme hoje à noite às 8:30", "Filme", 0, Some(1230)),
            ("pt", "Filme esta noite às 8h30", "Filme", 0, Some(1230)),
            ("ru", "Фильм сегодня вечером в 8:30", "Фильм", 0, Some(1230)),
            ("zh-cn", "今晚8点半看电影", "看电影", 0, Some(1230)),
            ("zh-cn", "今天晚上8点看电影", "看电影", 0, Some(1200)),
        ];
        assert_eq!(misread(&all), Vec::<String>::new());
    }
    #[test]
    fn not_everything_about_this_evening_is_in_the_evening() {
        let all = [
            ("en", "Movie today at 8:30", "Movie", 0, Some(510)),
            ("en", "Finish tonight, not at 8:30 am", "Finish not", 0, Some(510)),
            ("en", "Pick up the cake at 10:30 for tonight", "Pick up the cake", 0, Some(630)),
            ("en", "Pack tonight, leave tomorrow at 8:30", "Pack tonight, leave", 1, Some(510)),
            ("fr", "Film aujourd'hui à 8h30", "Film", 0, Some(510)),
            ("fr", "Film demain à 8h30", "Film", 1, Some(510)),
            ("fr", "Acheter le gâteau à 10h pour ce soir", "Acheter le gâteau", 0, Some(600)),
            ("fr", "Préparer le dîner de ce soir", "Préparer le dîner de ce soir", 0, None),
            ("fr", "Acheter ce livre à 10h", "Acheter ce livre", 0, Some(600)),
            ("fr", "Un soir à 8h30", "Un soir", 0, Some(510)),
            ("de", "Kuchen um 10 Uhr für heute Abend holen", "Kuchen holen", 0, Some(600)),
            ("de", "Zahnarzt heute um 8:30", "Zahnarzt", 0, Some(510)),
            ("es", "Comprar pan a las 9:30 para esta noche", "Comprar pan", 0, Some(570)),
            ("it", "Ritirare la torta alle 10:30 per stasera", "Ritirare la torta", 0, Some(630)),
            ("pt", "Buscar o bolo às 10h para hoje à noite", "Buscar o bolo", 0, Some(600)),
            ("pl", "Odebrać tort o 10:30 na dziś wieczorem", "Odebrać tort", 0, Some(630)),
            ("ru", "Врач сегодня в 8:30", "Врач", 0, Some(510)),
            ("zh-cn", "今天8点半开会", "开会", 0, Some(510)),
            // Midnight is not noon. Better no time than a wrong one.
            ("zh-cn", "今晚12点看球", "12点 看球", 0, None),
        ];
        assert_eq!(misread(&all), Vec::<String>::new());
        assert_eq!(whole(&["en", "fr"], "Film ce soir de 8h30 à 11h"), ("Film".into(), 0, Some(1230), Some(1380), Repeat::default()));
        assert_eq!(whole(&["en", "fr"], "Film ce soir 9h-12h"), ("Film".into(), 0, Some(1260), Some(1440), Repeat::default()));
    }
    #[test]
    fn a_short_day_before_the_word_of_its_time() {
        let all = [
            ("en", "Dentist wed at 3pm", "Dentist", 6, Some(900)),
            ("en", "Dentist fri @ 3:30 pm", "Dentist", 1, Some(930)),
            ("de", "Zahnarzt Mo um 15 Uhr", "Zahnarzt", 4, Some(900)),
            ("es", "Dentista vie a las 15:30", "Dentista", 1, Some(930)),
            ("it", "Dentista ven alle 15:30", "Dentista", 1, Some(930)),
            ("pt", "Reunião segunda às 15h", "Reunião", 4, Some(900)),
            ("pl", "Dentysta pt o 15:30", "Dentysta", 1, Some(930)),
            ("ru", "Врач пт в 15:30", "Врач", 1, Some(930)),
            // Ordinary words.
            ("en", "They sat at 5 tables", "They sat at 5 tables", 0, None),
            ("en", "Watch the sun at 5pm", "Watch the sun", 0, Some(1020)),
            ("de", "Anruf so um 15 Uhr", "Anruf so", 0, Some(900)),
            ("de", "Anruf so gegen 15 Uhr", "Anruf so", 0, Some(900)),
            ("de", "Treffen mit Mo um 15 Uhr", "Treffen mit Mo", 0, Some(900)),
            ("it", "Pranzo con Dom alle 13:00", "Pranzo con Dom", 0, Some(780)),
        ];
        assert_eq!(misread(&all), Vec::<String>::new());
    }
    #[test]
    fn german_russian_and_chinese() {
        let t = Date::new(2026, 12, 24); // Thursday
        let all = [
            ("de", "Sport jeden Montag 18:30", "Sport", 4, Some(1110), None, Often::Weekly),
            ("de", "Miete jeden Monat", "Miete", 0, None, None, Often::Monthly),
            ("de", "Kurs von 14 Uhr bis 15:30 Uhr", "Kurs", 0, Some(840), Some(930), Often::Once),
            ("de", "Essen am nächsten Samstag 8 Uhr abends", "Essen", 2, Some(1200), None, Often::Once),
            ("de", "Zahnarzt 5. Januar 9 Uhr", "Zahnarzt", 12, Some(540), None, Often::Once),
            ("de", "Kino morgen 20 Uhr für 2 Stunden", "Kino", 1, Some(1200), Some(1320), Often::Once),
            ("ru", "Спорт каждый понедельник 18:30", "Спорт", 4, Some(1110), None, Often::Weekly),
            ("ru", "Йога по вторникам в 19:00", "Йога", 5, Some(1140), None, Often::Weekly),
            ("ru", "Врач завтра в 5 часов вечера", "Врач", 1, Some(1020), None, Often::Once),
            ("ru", "Врач завтра в 3 часа дня", "Врач", 1, Some(900), None, Often::Once),
            ("ru", "Кино с 18:00 до 20:30", "Кино", 0, Some(1080), Some(1230), Often::Once),
            ("ru", "Встреча 5 января 10:00 на 2 часа", "Встреча", 12, Some(600), Some(720), Often::Once),
            ("ru", "Отпуск 3 дня", "Отпуск 3 дня", 0, None, None, Often::Once),
            ("zh-cn", "每周一18:30健身", "健身", 4, Some(1110), None, Often::Weekly),
            ("zh-cn", "每2周 打扫", "打扫", 0, None, None, Often::Weekly),
            ("zh-cn", "每天早上8点跑步", "跑步", 0, Some(480), None, Often::Daily),
            ("zh-cn", "1月5日下午3点看牙医", "看牙医", 12, Some(900), None, Often::Once),
            ("zh-cn", "12月26号 聚会", "聚会", 2, None, None, Often::Once),
            ("zh-cn", "明天下午3点到5点开会", "开会", 1, Some(900), Some(1020), Often::Once),
            ("zh-cn", "13:00 午餐，买面包", "午餐,买面包", 0, Some(780), None, Often::Once),
            ("zh-cn", "每日新闻", "每日新闻", 0, None, None, Often::Once),
        ];
        for (code, text, title, ahead, minutes, end, often) in all {
            let e = read(&say(&["en", code]), text, t, t).unwrap();
            assert_eq!((e.title.as_str(), e.day, e.minutes, e.end, e.repeat.often), (title, t.add(ahead), minutes, end, often), "{text}");
        }
    }
    #[test]
    fn today_is_a_day_too() {
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| read(&some(), s, t, t).map(|e| (e.title, e.day, e.minutes));
        assert_eq!(p("Today finish Monday report"), Some(("finish Monday report".into(), t, None)));
        assert_eq!(p("Dzisiaj 15:30 raport na poniedziałek"), Some(("raport na poniedziałek".into(), t, Some(930))));
        assert_eq!(p("Tomorrow finish Monday report"), Some(("finish Monday report".into(), t.add(1), None)));
    }
    #[test]
    fn understands_french() {
        crate::i18n::set_language("fr");
        let t = Date::new(2026, 12, 24); // Thursday
        let p = |s: &str| parse(s, t, t).map(|e| (e.title, e.day, e.minutes));
        let dentist = |days, at| Some(("dentiste".to_string(), t.add(days), at));
        assert_eq!(p("dentiste demain à 15h"), dentist(1, Some(900)));
        assert_eq!(p("dentiste demain 15h30"), dentist(1, Some(930)));
        assert_eq!(p("dentiste demain à 15 h 30"), dentist(1, Some(930)));
        assert_eq!(p("dentiste à 15 h après-demain"), dentist(2, Some(900)));
        assert_eq!(p("dentiste après demain"), dentist(2, None));
        assert_eq!(p("dentiste aujourd’hui à midi"), dentist(0, Some(720)));
        assert_eq!(p("dentiste demain à minuit"), dentist(1, Some(0)));
        assert_eq!(p("dentiste lundi prochain"), dentist(4, None));
        assert_eq!(p("dentiste le vendredi vers 9:15"), dentist(1, Some(555)));
        // "sam" is a name and "mar" a month.
        assert_eq!(p("Appeler Sam"), Some(("Appeler Sam".into(), t, None)));
        assert_eq!(p("Gare du Midi"), Some(("Gare du Midi".into(), t, None)));
        assert_eq!(p("Payer 12.50"), Some(("Payer 12.50".into(), t, None)));
        // The example under the field.
        assert_eq!(p("déjeuner 13h"), Some(("déjeuner".into(), t, Some(780))));
    }
    /// Title, days from today, beginning, end, and how often.
    type Whole = (String, i64, Option<i64>, Option<i64>, Repeat);
    fn whole(codes: &[&str], text: &str) -> Whole {
        let t = Date::new(2026, 12, 23); // Wednesday
        let e = read(&say(codes), text, t, t).unwrap_or_else(|| panic!("{text}"));
        (e.title, e.day.days() - t.days(), e.minutes, e.end, e.repeat)
    }
    #[test]
    fn an_end_and_how_long() {
        let all = [
            ("fr", "Dentiste 16h à 17h", "Dentiste", 0, Some(960), Some(1020)),
            ("fr", "Réunion d'équipe demain de 9h30 à 11h", "Réunion d'équipe", 1, Some(570), Some(660)),
            ("fr", "Réunion 14h-15h30", "Réunion", 0, Some(840), Some(930)),
            ("fr", "Réunion 14h - 15h30 demain", "Réunion", 1, Some(840), Some(930)),
            ("fr", "Piscine samedi 10h pendant 1h30", "Piscine", 3, Some(600), Some(690)),
            ("fr", "Piscine pendant 2 heures demain à 10h", "Piscine", 1, Some(600), Some(720)),
            ("fr", "Soirée 22h jusqu’à 2h", "Soirée", 0, Some(1320), Some(1560)),
            ("fr", "Train 16h à Lyon", "Train à Lyon", 0, Some(960), None),
            ("fr", "Appel de Marie 15h", "Appel de Marie", 0, Some(900), None),
            ("fr", "Rendez-vous 5 janvier 16h", "Rendez-vous", 13, Some(960), None),
            ("fr", "Fête le 1er janvier", "Fête", 9, None, None),
            ("en", "Dentist 3pm to 4pm", "Dentist", 0, Some(900), Some(960)),
            ("en", "Dentist 3-4pm", "Dentist", 0, Some(900), Some(960)),
            ("en", "Lunch 11-1pm tomorrow", "Lunch", 1, Some(660), Some(780)),
            ("en", "Review from 14:00 until 15:30", "Review", 0, Some(840), Some(930)),
            ("en", "Review tomorrow 14:00–15:30", "Review", 1, Some(840), Some(930)),
            ("en", "Yoga at 7pm for 45 minutes", "Yoga", 0, Some(1140), Some(1185)),
            ("en", "Walk the dog for 2 hours", "Walk the dog for 2 hours", 0, None, None),
            ("en", "Table for 2 at 8pm", "Table for 2", 0, Some(1200), None),
            ("en", "Read pages 10-12", "Read pages 10-12", 0, None, None),
            ("en", "Pay 12.50-13.50", "Pay 12.50-13.50", 0, None, None),
            ("en", "Visit on January 5th at 4pm", "Visit", 13, Some(960), None),
            ("en", "Taxes 15 may 2027", "Taxes", 143, None, None),
            ("en", "Buy 5 apples", "Buy 5 apples", 0, None, None),
            ("es", "Reunión mañana de 9:30 a 11:00", "Reunión", 1, Some(570), Some(660)),
            ("es", "Piscina el sábado a las 10:00 durante 2 horas", "Piscina", 3, Some(600), Some(720)),
            ("it", "Riunione domani dalle 9:30 alle 11:00", "Riunione", 1, Some(570), Some(660)),
            ("it", "Piscina sabato alle 10:00 per 2 ore", "Piscina", 3, Some(600), Some(720)),
            ("pt", "Reunião amanhã das 9h30 às 11h", "Reunião", 1, Some(570), Some(660)),
            ("pt", "Piscina sábado às 10h por 2 horas", "Piscina", 3, Some(600), Some(720)),
            ("pl", "Spotkanie jutro od 14:00 do 15:30", "Spotkanie", 1, Some(840), Some(930)),
        ];
        for (code, text, title, ahead, from, to) in all {
            assert_eq!(whole(&["en", code], text), (title.into(), ahead, from, to, Repeat::default()), "{text}");
        }
    }
    #[test]
    fn again_and_again() {
        use Often::*;
        let all = [
            ("fr", "tous les mois 12,99 Films", "12,99 Films", 0, None, Monthly, 1),
            ("fr", "Loyer tous les mois le 5", "Loyer", 13, None, Monthly, 1),
            ("fr", "Loyer le 5 de chaque mois", "Loyer", 13, None, Monthly, 1),
            ("fr", "Point avec l'équipe tous les lundis à 9h30", "Point avec l'équipe", 5, Some(570), Weekly, 1),
            ("fr", "chaque mercredi piscine 18h", "piscine", 0, Some(1080), Weekly, 1),
            ("fr", "Poubelles toutes les 2 semaines", "Poubelles", 0, None, Weekly, 2),
            ("fr", "Médicament tous les jours 8h", "Médicament", 0, Some(480), Daily, 1),
            ("fr", "Point tous les jours ouvrés 9h", "Point", 0, Some(540), Weekdays, 1),
            ("fr", "Anniversaire de Zoé le 3 mars tous les ans", "Anniversaire de Zoé", 70, None, Yearly, 1),
            ("fr", "Dire à tous les voisins", "Dire à tous les voisins", 0, None, Once, 0),
            ("en", "Rent every month on the 5th", "Rent", 13, None, Monthly, 1),
            ("en", "Rent on the 5th of every month", "Rent", 13, None, Monthly, 1),
            ("en", "Stand-up every weekday at 9:15", "Stand-up", 0, Some(555), Weekdays, 1),
            ("en", "Gym every Friday 6pm", "Gym", 2, Some(1080), Weekly, 1),
            ("en", "Call every month at 9 am", "Call", 0, Some(540), Monthly, 1),
            ("en", "Thank every guest", "Thank every guest", 0, None, Once, 0),
            ("en", "Every day counts 10:00", "counts", 0, Some(600), Daily, 1),
            ("es", "Gimnasio cada lunes 18:30", "Gimnasio", 5, Some(1110), Weekly, 1),
            ("es", "Alquiler el 5 de cada mes", "Alquiler", 13, None, Monthly, 1),
            ("es", "Basura cada 2 semanas", "Basura", 0, None, Weekly, 2),
            ("es", "Correr todos los sábados a las 9:00", "Correr", 3, Some(540), Weekly, 1),
            ("it", "Palestra ogni lunedì 18:30", "Palestra", 5, Some(1110), Weekly, 1),
            ("it", "Affitto il 5 di ogni mese", "Affitto", 13, None, Monthly, 1),
            ("it", "Pranzo dai nonni tutte le domeniche alle 13:00", "Pranzo dai nonni", 4, Some(780), Weekly, 1),
            ("pt", "Academia toda segunda 18h30", "Academia", 5, Some(1110), Weekly, 1),
            ("pt", "Aluguel dia 5 de cada mês", "Aluguel", 13, None, Monthly, 1),
            ("pt", "Reunião todas as segundas-feiras às 9h", "Reunião", 5, Some(540), Weekly, 1),
            ("pl", "Basen co tydzień 18:00", "Basen", 0, Some(1080), Weekly, 1),
            ("pl", "Co kupić", "Co kupić", 0, None, Once, 0),
        ];
        for (code, text, title, ahead, from, often, every) in all {
            assert_eq!(whole(&["en", code], text), (title.into(), ahead, from, None, Repeat::new(often, every)), "{text}");
        }
        // The first working day after a weekend that is looked at.
        let saturday = Date::new(2026, 12, 26);
        assert_eq!(read(&say(&["en"]), "Plants every weekday", saturday, saturday).unwrap().day, saturday.add(2));
    }
    #[test]
    fn hours_are_only_times_where_people_write_them_so() {
        let t = Date::new(2026, 12, 24);
        assert_eq!(parse("Walk 2h", t, t).map(|e| e.minutes), Some(None));
    }
    #[test]
    fn french_durations() {
        crate::i18n::set_language("fr");
        for (s, v) in [("10", 600), ("1h30", 5400), ("1 h 30", 5400), ("2 heures", 7200), ("1 minute", 60), ("45 secondes", 45), ("5 mn", 300)] {
            assert_eq!(duration(s), Some(v), "{s}");
        }
    }
    #[test]
    fn a_page_of_another_day() {
        let (t, page) = (Date::new(2026, 12, 24), Date::new(2026, 12, 30));
        let p = |s: &str| read(&some(), s, t, page).map(|e| (e.title, e.day));
        assert_eq!(p("Lunch 13:00"), Some(("Lunch".into(), page)), "no day is named");
        assert_eq!(p("Lunch today 13:00"), Some(("Lunch".into(), t)));
        assert_eq!(p("Obiad dzisiaj"), Some(("Obiad".into(), t)));
        assert_eq!(p("Lunch tomorrow"), Some(("Lunch".into(), t.add(1))));
        // Only the first day counts, also when it is today.
        assert_eq!(p("Today read the Monday report"), Some(("read the Monday report".into(), t)));
    }
    #[test]
    fn negative_durations_are_not_timers() {
        for text in ["-5m", "1h -30m", "1h-30m", "1:-30", "-1:90", "−5m", "－5m"] {
            assert_eq!(duration(text), None, "{text}");
            assert_eq!(timer(&format!("timer {text}")), None, "{text}");
        }
        assert_eq!(duration("1h, 30m"), Some(5400));
        assert_eq!(timer("timer 1.5h"), Some(5400));
        assert_eq!(timer("timer 1:30"), Some(90));
    }

    #[test]
    fn durations() {
        for (s, v) in [
            ("25", 1500),
            ("10m", 600),
            ("1h 30m", 5400),
            ("1ч 30м", 5400),
            ("2 часа 5 минут", 7500),
            ("1,5 ч", 5400),
            ("90 сек", 90),
            ("1 минута 30 секунд", 90),
            ("1h30", 0),
            ("90s", 90),
            ("1:30", 90),
            ("5 min", 300),
            ("0", 0),
            ("abc", 0),
            ("99999999999999999999h", 0),
            ("1.5h", 5400),
            ("2,5 min", 150),
            ("0.5 h 10m", 2400),
            ("1..5h", 0),
            ("1.5", 0),
            ("5-10 min", 0),
            ("1 minute", 60),
            ("30 seconds", 30),
            ("2 hrs 1 second", 7201),
            ("1 godzinę 2 minuty", 3720),
            ("45 sekund", 45),
            ("5/10m", 0),
            ("1 30m", 0),
            ("1h, 30m", 5400),
            ("5m.", 300),
            ("1h,30m", 5400),
            ("1h .5m", 3630),
            (",5 min", 30),
            ("5 m", 300),
            ("5m!", 300),
        ] {
            assert_eq!(length(&some(), s).unwrap_or(0), v, "{s}");
        }
        for (s, v) in [
            ("timer .5h", 1800),
            ("Timer 10 Minuten", 600),
            ("minuteur 1h 30min", 5400),
            ("计时10分钟", 600),
            ("10分タイマー", 600),
            ("タイマー １時間３０分", 5400),
            ("타이머 25", 1500),
            ("zamanlayıcı 90 sn", 90),
            ("hẹn giờ 5 phút", 300),
            ("timer", 0),
            ("timers 10", 0),
        ] {
            assert_eq!(timer(s).unwrap_or(0), v, "{s}");
        }
    }
}
