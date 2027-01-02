//! English is the source language; the key is the English text itself.
//!
//! A language is one file in `lang/` plus one line in `LOCALES`. The file holds `@meta = value` lines (how the language
//! names its days and months, which plural rule it follows) and `English = translation` lines. Forms of a number
//! are a line with `one|many` as the key and one form per `|` as the value. The number goes in front, or where a form has `{}`.
//!
//! Every language is understood, but only those with all their texts are offered: half of a program in one language and half in
//! another is worse than English. The others keep what has been translated until the rest is there, see `languages!`.
//!
//! The `@add_` lines are what somebody writes in that language when they add an appointment or a timer: words or phrases with
//! commas between them. They are understood next to the English ones.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::OnceLock;

/// What the user's setting says to follow the system.
pub const AUTO: &str = "auto";

/// The one that is always there, and the one every text falls back to.
const SOURCE: usize = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// Always the same.
    One,
    /// `1` against the rest.
    OneOther,
    /// 0 and 1 against the rest.
    French,
    /// 1, 2-4, the rest.
    Czech,
    /// 1, 2-4, the rest, with the teens as the rest.
    Polish,
    /// 1 and 21, 2-4 and 22-24, the rest, with the teens as the rest.
    EastSlavic,
}
impl Rule {
    fn form(self, n: u64) -> usize {
        match (self, n % 10, n % 100) {
            (Rule::One, ..) => 0,
            (Rule::OneOther, ..) => (n != 1) as usize,
            (Rule::French, ..) => (n > 1) as usize,
            (Rule::Czech, ..) => match n {
                1 => 0,
                2..=4 => 1,
                _ => 2,
            },
            (Rule::Polish, ..) if n == 1 => 0,
            (Rule::EastSlavic, 1, t) if t != 11 => 0,
            (Rule::Polish | Rule::EastSlavic, 2..=4, t) if !(12..=14).contains(&t) => 1,
            (Rule::Polish | Rule::EastSlavic, ..) => 2,
        }
    }
    #[cfg(test)]
    fn forms(self) -> usize {
        match self {
            Rule::One => 1,
            Rule::OneOther | Rule::French => 2,
            Rule::Czech | Rule::Polish | Rule::EastSlavic => 3,
        }
    }
}

type Phrases = Vec<&'static str>;
/// What somebody writes to add something, see `quickadd`.
#[derive(Default)]
pub struct Words {
    pub today: Phrases,
    /// Its evening: "tonight".
    pub tonight: Phrases,
    /// Before what something is for, where that is none of the joiners: "for", "pour".
    pub aims: Phrases,
    pub tomorrow: Phrases,
    pub after_tomorrow: Phrases,
    /// From Monday on.
    pub days: Vec<Phrases>,
    /// Those of the days that are also ordinary words.
    pub short: Phrases,
    /// Stand before a day or a time and go with it, such as "on".
    pub joiners: Phrases,
    /// Those of them that only stand before a time.
    pub at: Phrases,
    pub am: Phrases,
    pub pm: Phrases,
    /// Between the hour and the minutes, or after the hour, such as `h` in `15h30`.
    pub clock: Phrases,
    /// Written together with a day or a time in front of them, such as the `に` of `明日に`.
    pub particles: Phrases,
    /// Words are not kept apart.
    pub no_spaces: bool,
    pub hours: Phrases,
    pub minutes: Phrases,
    pub seconds: Phrases,
    pub timer: Phrases,
    /// Twelve o'clock and midnight by name. Both are other things as well, so they only count behind one of the joiners.
    pub noon: Phrases,
    pub midnight: Phrases,
    /// Behind a day, and part of it: `lundi prochain`.
    pub next: Phrases,
    /// Before the end of something, before its beginning if the end follows, and before how long it takes.
    pub to: Phrases,
    pub from: Phrases,
    pub during: Phrases,
    /// What makes a repetition, before a day of the week or one of the units: days, working days, weeks, months, years.
    pub every: Phrases,
    pub units: Vec<Phrases>,
    /// As they stand in a date.
    pub months: Phrases,
}
impl Words {
    fn set(&mut self, name: &str, value: &'static str) {
        let list = |v: &'static str| v.split(',').map(str::trim).filter(|w| !w.is_empty()).collect::<Phrases>();
        let to = match name {
            "today" => &mut self.today,
            "tonight" => &mut self.tonight,
            "for" => &mut self.aims,
            "tomorrow" => &mut self.tomorrow,
            "after_tomorrow" => &mut self.after_tomorrow,
            "units" => return self.units = value.split('|').map(list).collect(),
            "to" => &mut self.to,
            "from" => &mut self.from,
            "during" => &mut self.during,
            "every" => &mut self.every,
            "days" => return self.days = value.split('|').map(list).collect(),
            "short" => &mut self.short,
            "joiners" => &mut self.joiners,
            "at" => &mut self.at,
            "am" => &mut self.am,
            "pm" => &mut self.pm,
            "clock" => &mut self.clock,
            "particles" => &mut self.particles,
            "spaces" => return self.no_spaces = value == "no",
            "hours" => &mut self.hours,
            "minutes" => &mut self.minutes,
            "seconds" => &mut self.seconds,
            "timer" => &mut self.timer,
            "noon" => &mut self.noon,
            "midnight" => &mut self.midnight,
            "next" => &mut self.next,
            _ => return,
        };
        *to = list(value);
    }
}

/// What the `@` lines at the top of a file say.
struct Head {
    name: &'static str,
    /// What Windows calls it, such as `pl`, or `zh-TW` and `zh-HK`. The code, when the file does not say.
    tags: Vec<&'static str>,
    rule: Rule,
    decimal_comma: bool,
    /// `{}%`, unless the sign stands elsewhere.
    percent: &'static str,
    /// How a name ends when something is said about it, `{}:`. In French with a space before the colon that no line may break at.
    colon: &'static str,
    /// How the first day of a month is written in a date, `1er` in French.
    first_day: &'static str,
    /// How a date is written, with `{weekday}`, `{day}` and `{month}`.
    long_date: &'static str,
    /// The same with `{month}` and `{year}`.
    month_year: &'static str,
    /// With `{weekday}` and `{day}` alone.
    weekday_day: &'static str,
    /// With `{year}`, `{month}` and `{day}`, for a language where the year does not simply follow the day. Empty when it does.
    full_date: &'static str,
    months: Vec<&'static str>,
    months_nominative: Vec<&'static str>,
    days: Vec<&'static str>,
    days_short: Vec<&'static str>,
    /// What stands for days, hours, minutes and seconds.
    units: Vec<&'static str>,
    words: Words,
}
struct Texts {
    one: HashMap<&'static str, &'static str>,
    forms: HashMap<&'static str, Vec<&'static str>>,
}

/// Only the usual space goes: the narrow one of `12 min` belongs to the unit.
fn list(v: &'static str) -> Vec<&'static str> {
    v.split('|').map(|s| s.trim_matches(' ')).collect()
}

/// The `key = value` lines that begin with `@`, or the others.
fn lines(source: &'static str, head: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    let lines = source.lines().skip_while(move |l| !head && l.starts_with('@')).take_while(move |l| !head || l.starts_with('@'));
    lines.filter_map(|l| l.trim_start_matches('@').split_once(" = ")).map(|(k, v)| (k, v.trim_matches(' ')))
}

impl Head {
    fn parse(source: &'static str) -> Head {
        let mut c = Head {
            name: "",
            tags: vec![],
            rule: Rule::OneOther,
            decimal_comma: false,
            percent: "{}%",
            colon: "{}:",
            first_day: "1",
            long_date: "{weekday}, {month} {day}",
            month_year: "{month} {year}",
            weekday_day: "{weekday} {day}",
            full_date: "",
            months: vec![],
            months_nominative: vec![],
            days: vec![],
            days_short: vec![],
            units: vec![],
            words: Words::default(),
        };
        for (key, value) in lines(source, true) {
            match key {
                "name" => c.name = value,
                "tags" => c.tags = list(value),
                "plural" => {
                    c.rule = match value {
                        "one" => Rule::One,
                        "french" => Rule::French,
                        "czech" => Rule::Czech,
                        "polish" => Rule::Polish,
                        "east-slavic" => Rule::EastSlavic,
                        _ => Rule::OneOther,
                    }
                }
                "decimal" => c.decimal_comma = value == ",",
                "percent" => c.percent = value,
                "colon" => c.colon = value,
                "first_day" => c.first_day = value,
                "long_date" => c.long_date = value,
                "month_year" => c.month_year = value,
                "weekday_day" => c.weekday_day = value,
                "full_date" => c.full_date = value,
                "months" => {
                    c.months = list(value);
                    c.words.months = list(value);
                }
                "months_nominative" => c.months_nominative = list(value),
                "days" => c.days = list(value),
                "days_short" => c.days_short = list(value),
                "units" => c.units = list(value),
                k => {
                    if let Some(k) = k.strip_prefix("add_") {
                        c.words.set(k, value);
                    }
                }
            }
        }
        c
    }
}
impl Texts {
    fn parse(source: &'static str) -> Texts {
        let (forms, one): (Vec<_>, Vec<_>) = lines(source, false).partition(|(k, _)| k.contains('|'));
        Texts { one: one.into_iter().collect(), forms: forms.into_iter().map(|(k, v)| (k, list(v))).collect() }
    }
}

pub struct Locale {
    /// What the settings file and `--render` call it, such as `pl`.
    pub code: &'static str,
    source: &'static str,
    /// Has all the texts of the program, so somebody can choose it.
    pub whole: bool,
    /// Read when they are needed: of most languages that is only the head, to find the one Windows is in.
    head: OnceLock<Head>,
    texts: OnceLock<Texts>,
}
impl Locale {
    const fn new(code: &'static str, source: &'static str, whole: bool) -> Locale {
        Locale { code, source, whole, head: OnceLock::new(), texts: OnceLock::new() }
    }
    fn head(&self) -> &Head {
        self.head.get_or_init(|| Head::parse(self.source))
    }
    fn texts(&self) -> &Texts {
        self.texts.get_or_init(|| Texts::parse(self.source))
    }
    pub fn words(&self) -> &Words {
        &self.head().words
    }
    /// In its own language, as the list of languages shows it.
    pub fn name(&self) -> &'static str {
        self.head().name
    }
}

macro_rules! languages {
    ($($code:literal $whole:literal)*) => {
        static LOCALES: [Locale; [$($code),*].len()] = [$(Locale::new($code, include_str!(concat!("lang/", $code, ".txt")), $whole)),*];
    };
}
// English first, then by name, and whether it can be chosen. A new language is added here and gets its file in `lang/`.
languages!(
    "en" true "cs" false "de" true "es" true "fr" true "it" true "hu" false "pl" true "pt" true "vi" false "tr" false "ru" true "ja" false
    "zh-cn" true "zh-tw" false "ko" false
);

pub fn locales() -> &'static [Locale] {
    &LOCALES
}
/// Those the settings offer.
pub fn offered() -> impl Iterator<Item = &'static Locale> {
    LOCALES.iter().filter(|l| l.whole)
}
pub fn find(code: &str) -> Option<&'static Locale> {
    LOCALES.iter().find(|l| l.code == code)
}

#[cfg(not(test))]
static LANGUAGE: AtomicUsize = AtomicUsize::new(SOURCE);
// Tests run side by side; each has a language of its own.
#[cfg(test)]
thread_local!(static LANGUAGE: AtomicUsize = const { AtomicUsize::new(SOURCE) });

fn chosen() -> usize {
    #[cfg(not(test))]
    return LANGUAGE.load(Ordering::Relaxed);
    #[cfg(test)]
    LANGUAGE.with(|l| l.load(Ordering::Relaxed))
}
fn current() -> &'static Locale {
    &LOCALES[chosen()]
}

/// An unknown code leaves the language English.
pub fn set_language(code: &str) {
    let i = LOCALES.iter().position(|l| l.code == code).unwrap_or(SOURCE);
    #[cfg(not(test))]
    LANGUAGE.store(i, Ordering::Relaxed);
    #[cfg(test)]
    LANGUAGE.with(|l| l.store(i, Ordering::Relaxed));
}
pub fn language_code() -> &'static str {
    current().code
}
/// The tag of the language in use, for what draws the letters: the same sign looks different in Chinese and Japanese.
pub fn tag() -> &'static str {
    current().head().tags.first().copied().unwrap_or(language_code())
}
/// Which of the languages Windows means by a name such as `pl-PL`.
fn place(name: &str) -> Option<usize> {
    let name = name.to_ascii_lowercase().replace('_', "-");
    let fits = |tag: &str| name.strip_prefix(tag.to_ascii_lowercase().as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')).then_some(tag.len());
    // The most precise one: `zh-TW` rather than `zh`.
    let best = |l: &Locale| if l.head().tags.is_empty() { fits(l.code) } else { l.head().tags.iter().filter_map(|t| fits(t)).max() };
    LOCALES.iter().enumerate().filter_map(|(i, l)| Some((best(l)?, i))).max_by_key(|x| x.0).map(|x| x.1)
}
/// The language Windows shows itself in, by its name there. English if it is none of ours.
pub fn detect(name: &str) -> &'static str {
    LOCALES[place(name).unwrap_or(SOURCE)].code
}
/// The languages somebody has a keyboard for, one bit for each.
static TYPED: AtomicU64 = AtomicU64::new(0);

/// Sets the languages the user writes in, by their names in Windows. They need not be the one on the screen.
pub fn set_typed(names: &[String]) {
    TYPED.store(names.iter().filter_map(|n| place(n)).fold(0, |all, i| all | 1 << i), Ordering::Relaxed);
}
/// What the user chose, or the language of the system for `auto` and for what is not known or not offered.
pub fn resolve(setting: &str, system: &str) -> &'static str {
    let whole = |code| find(code).filter(|l| l.whole);
    whole(setting).or_else(|| whole(system)).unwrap_or(&LOCALES[SOURCE]).code
}
pub fn decimal_comma() -> bool {
    current().head().decimal_comma
}

pub fn tr(en: &'static str) -> &'static str {
    current().texts().one.get(en).copied().unwrap_or(en)
}
/// Whether every language that can be chosen has this text.
pub fn known(en: &str) -> bool {
    offered().skip(1).all(|l| l.texts().one.contains_key(en))
}

/// What to understand: English, the language in use, and those the user has a keyboard for.
pub fn words() -> Vec<&'static Words> {
    let (now, typed) = (chosen(), TYPED.load(Ordering::Relaxed));
    LOCALES.iter().enumerate().filter(|(i, _)| *i == SOURCE || *i == now || typed >> i & 1 == 1).map(|(_, l)| l.words()).collect()
}
/// `1 file`, `2 files`: the forms of the language are under `one|many` in its file, English is used without them.
pub fn plural(n: u64, one: &str, many: &str) -> String {
    let c = current();
    let form = c.texts().forms.get(format!("{one}|{many}").as_str()).and_then(|f| f.get(c.head().rule.form(n)).copied());
    match form.unwrap_or(if n == 1 { one } else { many }) {
        f if f.contains("{}") => f.replace("{}", &n.to_string()),
        f => format!("{n} {f}"),
    }
}

/// `50%`, or `%50` in Turkish.
pub fn percent(n: impl std::fmt::Display) -> String {
    current().head().percent.replace("{}", &n.to_string())
}

/// What stands between a name and what is said about it.
pub fn colon() -> String {
    let colon = current().head().colon.replace("{}", "");
    // The wide one of Chinese has its space in itself.
    if colon.ends_with('：') {
        colon
    } else {
        colon + " "
    }
}

/// A name from the list of the language, or from English where it has none.
fn name(of: fn(&Head) -> &Vec<&'static str>, i: usize) -> &'static str {
    of(current().head()).get(i).or_else(|| of(LOCALES[SOURCE].head()).get(i)).copied().unwrap_or_default()
}
pub fn weekday(w: usize) -> &'static str {
    name(|c| &c.days, w % 7)
}
pub fn weekday_short(w: usize) -> &'static str {
    name(|c| &c.days_short, w % 7)
}
pub fn month(m: u8) -> &'static str {
    name(|c| &c.months_nominative, (m.max(1) as usize - 1) % 12)
}
/// The same as it stands after a day: `December` / `décembre` / `grudnia`.
pub fn month_after(m: u8) -> &'static str {
    name(|c| &c.months, (m.max(1) as usize - 1) % 12)
}
/// `December 2026`.
pub fn month_year(d: crate::date::Date) -> String {
    current().head().month_year.replace("{month}", month(d.m)).replace("{year}", &d.y.to_string())
}
/// Polish and French names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `jeudi 24 décembre` / `czwartek, 24 grudnia`.
pub fn long_date(d: crate::date::Date) -> String {
    let month = name(|c| &c.months, (d.m.max(1) as usize - 1) % 12);
    let head = current().head();
    let day = if d.d == 1 { head.first_day.to_string() } else { d.d.to_string() };
    head.long_date.replace("{weekday}", weekday(d.weekday())).replace("{day}", &day).replace("{month}", month)
}
/// The same without the weekday: `December 24` / `24 décembre` / `24 grudnia`.
pub fn day_month(d: crate::date::Date) -> String {
    without(&long_date(d), weekday(d.weekday()))
}
/// With the year: `December 24, 2026` / `24 décembre 2026` / `24 de diciembre de 2026` / `2026年12月24日`.
pub fn full_date(d: crate::date::Date) -> String {
    let form = current().head().full_date;
    if !form.is_empty() {
        return form.replace("{year}", &d.y.to_string()).replace("{month}", month_after(d.m)).replace("{day}", &d.d.to_string());
    }
    let s = day_month(d);
    // Where the day is last, the year stands apart from it.
    let apart = if s.ends_with(|c: char| c.is_ascii_digit()) {
        ", "
    } else {
        // After the month it is joined as in the heading of a month: `diciembre de 2026`.
        current().head().month_year.strip_prefix("{month}").and_then(|t| t.strip_suffix("{year}")).unwrap_or(" ")
    };
    format!("{s}{apart}{}", d.y)
}
/// All of it: `Thursday, December 24, 2026` / `jeudi 24 décembre 2026` / `2026年12月24日 星期四`.
pub fn whole_date(d: crate::date::Date) -> String {
    long_date(d).replacen(&day_month(d), &full_date(d), 1)
}
/// The same without the month: `Thursday 24` / `Donnerstag, 24.` / `24日 星期四`. A heading with little room, so Portuguese says
/// `quinta 24` as one does aloud: `quinta-feira 24` runs into the dial of the clock.
pub fn weekday_day(d: crate::date::Date) -> String {
    let (head, name) = (current().head(), weekday(d.weekday()));
    let day = if d.d == 1 { head.first_day.to_string() } else { d.d.to_string() };
    head.weekday_day.replace("{weekday}", name.strip_suffix("-feira").unwrap_or(name)).replace("{day}", &day)
}
fn without(s: &str, word: &str) -> String {
    s.replacen(word, "", 1).trim_matches([',', ' ']).to_string()
}

pub fn span(secs: i64) -> String {
    duration_units(crate::date::span(secs))
}
pub fn exact(secs: i64) -> String {
    duration_units(crate::date::exact(secs))
}
fn duration_units(s: String) -> String {
    let units = &current().head().units;
    s.chars().map(|c| ["d", "h", "m", "s"].iter().position(|u| u.starts_with(c)).and_then(|i| units.get(i)).map_or(c.to_string(), |u| u.to_string())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn plurals_and_dates() {
        let f = |n| plural(n, "window", "windows");
        set_language("en");
        assert_eq!((f(1), f(2)), ("1 window".into(), "2 windows".into()));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24");
        assert_eq!(full_date(crate::date::Date::new(2026, 12, 24)), "December 24, 2026");
        assert_eq!(whole_date(crate::date::Date::new(2026, 12, 24)), "Thursday, December 24, 2026");
        assert_eq!(tr("Settings"), "Settings");
        assert_eq!((weekday_short(0), weekday_short(7), month(12)), ("Mon", "Mon", "December"));
        assert_eq!(language_code(), "en");
        assert!(!decimal_comma());
        assert_eq!(exact(90), "1m 30s");

        set_language("pl");
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 okno", "3 okna", "5 okien", "12 okien", "22 okna"].map(String::from));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "czwartek, 24 grudnia");
        assert_eq!(full_date(crate::date::Date::new(2026, 12, 24)), "24 grudnia 2026");
        assert_eq!(tr("Settings"), "Ustawienia");
        assert_eq!(language_code(), "pl");
        assert!(decimal_comma());
        assert_eq!(exact(90), "1m 30s");

        set_language("ru");
        assert_eq!(tr("Settings"), "Настройки");
        assert_eq!(tr("A missing translation"), "A missing translation");
        assert_eq!(language_code(), "ru");
        assert!(decimal_comma());
        assert_eq!(capital(weekday(3)), "Четверг");
        assert_eq!((weekday_short(0), weekday_short(6), weekday_short(7)), ("пн", "вс", "пн"));
        assert_eq!((month(1), month(12)), ("Январь", "Декабрь"));
        assert_eq!(long_date(crate::date::Date::new(2026, 12, 24)), "четверг, 24 декабря");
        assert_eq!(long_date(crate::date::Date::new(2026, 1, 1)), "четверг, 1 января");
        assert_eq!(
            [f(0), f(1), f(2), f(5), f(11), f(12), f(14), f(21), f(22), f(101), f(111)],
            ["0 окон", "1 окно", "2 окна", "5 окон", "11 окон", "12 окон", "14 окон", "21 окно", "22 окна", "101 окно", "111 окон"].map(String::from)
        );
        assert_eq!(plural(2, "agent at work", "agents at work"), "2 агента работают");
        assert_eq!(plural(5, "account with limits", "accounts with limits"), "5 аккаунтов с лимитами");
        assert_eq!(plural(3, "a thing", "things"), "3 things");
        assert_eq!((span(4 * 3600 + 13 * 60), exact(90)), ("4\u{202f}ч 13\u{202f}мин".into(), "1\u{202f}мин 30\u{202f}с".into()));

        set_language("klingon");
        assert_eq!(language_code(), "en");
    }
    #[test]
    fn the_system_language_and_the_choice() {
        assert_eq!(["ru-RU", "pl", "PL_pl", "en-US", "plt-MG", ""].map(detect), ["ru", "pl", "pl", "en", "en", "en"]);
        assert_eq!([resolve("auto", "pl"), resolve("fr", "pl"), resolve("klingon", "pl"), resolve("klingon", "klingon"), resolve("en", "pl")], ["pl", "fr", "pl", "en", "en"]);
        // Windows in Turkish, or a file of another version that has it: English as long as half of it would be English anyway.
        assert_eq!([resolve("auto", "tr"), resolve("tr", "fr")], ["en", "fr"]);
        assert_eq!(["de-DE", "ru-RU", "zh-Hans-CN"].map(|name| resolve("auto", detect(name))), ["de", "ru", "zh-cn"]);
        // Nothing but the display language counts. Somebody with English Windows and a French region chose English.
        assert_eq!(["fr-FR", "fr-CA", "en-US", "en-FR"].map(detect), ["fr", "fr", "en", "en"]);
    }
    #[test]
    fn every_name_of_a_language_in_windows() {
        let some = [
            ("zh-CN", "zh-cn"),
            ("zh-Hans-SG", "zh-cn"),
            ("zh-TW", "zh-tw"),
            ("zh-HK", "zh-tw"),
            ("zh-Hant-MO", "zh-tw"),
            ("pt-BR", "pt"),
            ("pt-PT", "pt"),
            ("es-MX", "es"),
            ("de-AT", "de"),
            ("ja-JP", "ja"),
            ("sv-SE", "en"),
        ];
        for (name, code) in some {
            assert_eq!(detect(name), code, "{name}");
        }
    }
    #[test]
    fn numbers_and_dates_of_other_languages() {
        let d = crate::date::Date::new(2026, 12, 24);
        let all = [
            ("cs", "čtvrtek 24. prosince", "Prosinec 2026", "5 oken"),
            ("de", "Donnerstag, 24. Dezember", "Dezember 2026", "5 Fenster"),
            ("es", "jueves, 24 de diciembre", "Diciembre de 2026", "5 ventanas"),
            ("hu", "december 24., csütörtök", "2026. december", "5 ablak"),
            ("vi", "Thứ Năm, 24 tháng 12", "Tháng 12, 2026", "5 cửa sổ"),
            ("ja", "12月24日 木曜日", "2026年12月", "5 個のウィンドウ"),
            ("ko", "12월 24일 목요일", "2026년 12월", "창 5개"),
            ("zh-cn", "12月24日 星期四", "2026年12月", "5 个窗口"),
        ];
        for (code, day, month, windows) in all {
            set_language(code);
            assert_eq!([long_date(d), month_year(d), plural(5, "window", "windows")], [day, month, windows].map(String::from), "{code}");
        }
        let also = [("de", "Donnerstag, 24.", "24. Dezember 2026", ": "), ("ru", "четверг, 24", "24 декабря 2026", ": "), ("zh-cn", "24日 星期四", "2026年12月24日", "：")];
        for (code, day, full, after) in also {
            set_language(code);
            assert_eq!([weekday_day(d), full_date(d), colon()], [day, full, after].map(String::from), "{code}");
        }
        for (code, all) in [
            ("de", "Donnerstag, 24. Dezember 2026"),
            ("es", "jueves, 24 de diciembre de 2026"),
            ("fr", "jeudi 24 décembre 2026"),
            ("it", "giovedì 24 dicembre 2026"),
            ("pl", "czwartek, 24 grudnia 2026"),
            ("pt", "quinta-feira, 24 de dezembro de 2026"),
            ("ru", "четверг, 24 декабря 2026"),
            ("zh-cn", "2026年12月24日 星期四"),
        ] {
            set_language(code);
            assert_eq!(whole_date(d), all);
        }
        for (code, full, short) in [("es", "24 de diciembre de 2026", "jueves 24"), ("pt", "24 de dezembro de 2026", "quinta 24"), ("it", "24 dicembre 2026", "giovedì 24")] {
            set_language(code);
            assert_eq!([full_date(d), weekday_day(d)], [full, short].map(String::from), "{code}");
        }
        set_language("tr");
        assert_eq!((percent(50), exact(90)), ("%50".into(), "1dk 30sn".into()));
        set_language("fr");
        assert_eq!([plural(0, "day", "days"), plural(1, "day", "days"), plural(2, "day", "days")], ["0 jour", "1 jour", "2 jours"].map(String::from));
        assert_eq!([span(45), span(600), span(7500), span(3 * 86400 + 4 * 3600), exact(90)], ["45_s", "10_min", "2_h 5_min", "3_j 4_h", "1_min 30_s"].map(|s| s.replace('_', "\u{202f}")));
        assert_eq!([long_date(d), long_date(crate::date::Date::new(2027, 1, 1))], ["jeudi 24 décembre", "vendredi 1er janvier"].map(String::from));
        assert_eq!((month(8), weekday_short(3), colon().as_str()), ("Août", "jeu.", "\u{a0}: "));
        set_language("en");
    }
    #[test]
    fn catalogs_are_whole() {
        assert_eq!(LOCALES[SOURCE].code, "en");
        assert!(LOCALES[SOURCE].texts().one.is_empty());
        let codes: HashSet<_> = LOCALES.iter().map(|l| l.code).collect();
        assert_eq!(codes.len(), LOCALES.len(), "a code is used twice");
        let mut tags = HashSet::new();
        for l in &LOCALES {
            let c = l.head();
            assert!(!c.name.is_empty(), "{}: no name", l.code);
            assert!(c.tags.iter().all(|t| tags.insert(t)), "{}: a tag is used twice", l.code);
            for (what, n, v) in [("months", 12, &c.months), ("months_nominative", 12, &c.months_nominative), ("days", 7, &c.days), ("days_short", 7, &c.days_short), ("units", 4, &c.units)] {
                assert_eq!(v.len(), n, "{}: {what}", l.code);
                assert!(v.iter().all(|x| !x.is_empty()), "{}: {what} has an empty one", l.code);
            }
            assert_eq!(c.percent.matches("{}").count(), 1, "{}: percent", l.code);
            assert!(["{weekday}", "{day}", "{month}"].iter().all(|p| c.long_date.contains(p)), "{}: long_date", l.code);
            assert!(["{month}", "{year}"].iter().all(|p| c.month_year.contains(p)), "{}: month_year", l.code);
            let w = &c.words;
            assert!(w.days.len() == 7 && w.days.iter().chain([&w.today, &w.tomorrow, &w.hours, &w.minutes, &w.seconds, &w.timer]).all(|p| !p.is_empty()), "{}: @add_", l.code);
            assert!(w.short.iter().all(|s| w.days.iter().any(|d| d.contains(s))) && w.at.iter().all(|a| w.joiners.contains(a)), "{}: @add_short or @add_at", l.code);
        }
        let first = find("pl").unwrap().texts();
        for l in LOCALES.iter().skip(1) {
            let c = l.texts();
            let mut lines = HashSet::new();
            for line in l.source.lines().filter(|l| !l.starts_with('@')) {
                let (key, value) = line.split_once(" = ").expect("invalid translation entry");
                assert!(lines.insert(key), "{}: duplicate key: {key}", l.code);
                assert!(!value.trim().is_empty(), "{}: empty translation: {key}", l.code);
                if key.contains('|') {
                    assert_eq!(c.forms[key].len(), l.head().rule.forms(), "{}: forms of {key}", l.code);
                    assert!(c.forms[key].iter().all(|f| !f.is_empty()), "{}: empty form of {key}", l.code);
                } else {
                    assert_eq!(places(key), places(value), "{}: placeholders: {key}", l.code);
                }
            }
            let (a, b): (HashSet<_>, HashSet<_>) = (c.one.keys().chain(c.forms.keys()).collect(), first.one.keys().chain(first.forms.keys()).collect());
            let unknown: Vec<_> = a.difference(&b).collect();
            assert!(unknown.is_empty(), "{}: nobody asks for {unknown:?}", l.code);
            let missing: Vec<_> = b.difference(&a).collect();
            if l.whole {
                assert!(missing.is_empty(), "{}: is offered without {missing:?}", l.code);
            } else {
                assert!(missing.len() * 20 > b.len(), "{}: only {} texts are missing. Add them, and it can be offered", l.code, missing.len());
            }
        }
    }
    /// What is put into a text, `{}` and `{name}`, in no particular order.
    fn places(s: &str) -> Vec<&str> {
        let mut all: Vec<_> = s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect();
        all.sort_unstable();
        all
    }
    /// A colon or a question mark alone at the start of a line looks like a mistake.
    #[test]
    fn french_punctuation_does_not_break_off() {
        let fr = find("fr").unwrap().texts();
        for (en, fr) in fr.one.iter().map(|(k, v)| (k, *v)).chain(fr.forms.iter().flat_map(|(k, v)| v.iter().map(move |f| (k, *f)))) {
            assert!([" ?", " !", " :", " ;", "« ", " »"].iter().all(|p| !fr.contains(p)), "{en}");
        }
    }
    #[test]
    fn everybody_reads_the_same_name() {
        assert_eq!(crate::NAME, "ButterSmooth");
        for (en, other) in LOCALES.iter().flat_map(|l| &l.texts().one) {
            for s in [en, other] {
                let rest = s.replace("ButterSmooth", "").replace("Smooth as butter.", "");
                // The program it was made from, always with who made it.
                assert!(!rest.contains("Smooth") || rest.contains("fursonek"), "{s}");
                // Nor the name before this one, however it is written.
                assert!(!s.to_lowercase().replace([' ', '-'], "").contains(concat!("better", "smooth")), "{s}");
            }
        }
    }
}
