// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The time in words, the way one says it. Every language does it differently, so each has rules of its own here and no table
//! to fill in. A language without any is not offered it.

/// All a clock ever says, so that nobody has to put words together while it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Spoken {
    /// For every hour, and then midnight and noon on the dot.
    pub hours: Vec<String>,
    /// For every minute, and then what is said after midnight and noon on the dot.
    pub minutes: Vec<String>,
    pub seconds: Vec<String>,
}
pub const MIDNIGHT: usize = 24;
pub const NOON: usize = 25;
pub const SHARP: usize = 60;

pub fn has(lang: &str) -> bool {
    matches!(lang, "en" | "fr" | "pl")
}
/// `h24`: hours go on after twelve. A language that has no words of its own gets English ones.
pub fn all(lang: &str, h24: bool) -> Spoken {
    type Says = fn(usize) -> String;
    let (hour, minute, second): (Says, Says, Says) = match lang {
        "fr" => (french::hour, french::minute, french::second),
        "pl" => (polish::hour, polish::minute, polish::second),
        _ => (english::hour, english::minute, english::second),
    };
    // Half past midnight is "minuit et demi" on either clock, and never "midi trente".
    let on = |h: usize| if h24 || h == 0 && lang == "fr" { h } else { (h + 11) % 12 + 1 };
    Spoken { hours: (0..24).map(on).chain([MIDNIGHT, NOON]).map(|h| crate::i18n::capital(&hour(h))).collect(), minutes: (0..=SHARP).map(minute).collect(), seconds: (0..60).map(second).collect() }
}
/// Which of the hours and which of the minutes is said then.
pub fn at(h: u32, m: u32) -> (usize, usize) {
    match (h, m) {
        (0, 0) => (MIDNIGHT, SHARP),
        (12, 0) => (NOON, SHARP),
        _ => (h as usize, m as usize),
    }
}

/// "37" and "seconds", to be written side by side. Lists count in the case Polish needs after a verb, and here is none.
pub fn count(lang: &str, seconds: u64) -> (String, String) {
    if lang == "pl" && seconds == 1 {
        return ("1".into(), "sekunda".into());
    }
    let all = crate::i18n::plural(seconds, "second", "seconds");
    let word = all.replacen(&seconds.to_string(), "", 1).trim().to_string();
    (seconds.to_string(), word)
}

mod french {
    use super::{MIDNIGHT, NOON};
    const SMALL: [&str; 20] =
        ["zéro", "une", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf"];
    const TENS: [&str; 6] = ["", "", "vingt", "trente", "quarante", "cinquante"];
    /// Of something feminine, as hours, minutes and seconds are.
    fn number(n: usize) -> String {
        match (n / 10, n % 10) {
            _ if n < 20 => SMALL[n].into(),
            (t, 0) => TENS[t].into(),
            (t, 1) => format!("{} et une", TENS[t]),
            (t, u) => format!("{}-{}", TENS[t], SMALL[u]),
        }
    }
    pub fn hour(h: usize) -> String {
        match h {
            0 | MIDNIGHT => "minuit".into(),
            12 | NOON => "midi".into(),
            1 => "une heure".into(),
            h => format!("{} heures", number(h)),
        }
    }
    pub fn minute(m: usize) -> String {
        if m % 60 == 0 {
            "pile".into()
        } else {
            number(m)
        }
    }
    pub fn second(s: usize) -> String {
        format!("et {} seconde{}", number(s), if s < 2 { "" } else { "s" })
    }
}
mod english {
    use super::{MIDNIGHT, NOON, SHARP};
    const SMALL: [&str; 20] =
        ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const TENS: [&str; 6] = ["", "", "twenty", "thirty", "forty", "fifty"];
    fn number(n: usize) -> String {
        match (n / 10, n % 10) {
            _ if n < 20 => SMALL[n].into(),
            (t, 0) => TENS[t].into(),
            (t, u) => format!("{}-{}", TENS[t], SMALL[u]),
        }
    }
    pub fn hour(h: usize) -> String {
        match h {
            MIDNIGHT => "midnight".into(),
            NOON => "noon".into(),
            h => number(h),
        }
    }
    pub fn minute(m: usize) -> String {
        match m {
            0 => "o’clock".into(),
            SHARP => "exactly".into(),
            1..=9 => format!("oh {}", SMALL[m]),
            m => number(m),
        }
    }
    pub fn second(s: usize) -> String {
        format!("and {} second{}", number(s), if s == 1 { "" } else { "s" })
    }
}
mod polish {
    use super::{MIDNIGHT, NOON};
    const SMALL: [&str; 20] = [
        "zero",
        "jeden",
        "dwa",
        "trzy",
        "cztery",
        "pięć",
        "sześć",
        "siedem",
        "osiem",
        "dziewięć",
        "dziesięć",
        "jedenaście",
        "dwanaście",
        "trzynaście",
        "czternaście",
        "piętnaście",
        "szesnaście",
        "siedemnaście",
        "osiemnaście",
        "dziewiętnaście",
    ];
    const TENS: [&str; 6] = ["", "", "dwadzieścia", "trzydzieści", "czterdzieści", "pięćdziesiąt"];
    /// Which hour it is, not how many.
    const HOURS: [&str; 21] = [
        "zero",
        "pierwsza",
        "druga",
        "trzecia",
        "czwarta",
        "piąta",
        "szósta",
        "siódma",
        "ósma",
        "dziewiąta",
        "dziesiąta",
        "jedenasta",
        "dwunasta",
        "trzynasta",
        "czternasta",
        "piętnasta",
        "szesnasta",
        "siedemnasta",
        "osiemnasta",
        "dziewiętnasta",
        "dwudziesta",
    ];
    fn number(n: usize) -> String {
        match (n / 10, n % 10) {
            _ if n < 20 => SMALL[n].into(),
            (t, 0) => TENS[t].into(),
            (t, u) => format!("{} {}", TENS[t], SMALL[u]),
        }
    }
    pub fn hour(h: usize) -> String {
        match h {
            MIDNIGHT => "północ".into(),
            NOON => "południe".into(),
            21..=23 => format!("dwudziesta {}", HOURS[h - 20]),
            h => HOURS[h].into(),
        }
    }
    pub fn minute(m: usize) -> String {
        match m % 60 {
            0 => "równo".into(),
            m @ 1..=9 => format!("zero {}", SMALL[m]),
            m => number(m),
        }
    }
    pub fn second(s: usize) -> String {
        // One is feminine, two is too, and from five on there are many of them; but 21 is many as well, and 22 are few.
        let (tens, unit) = (s / 10, s % 10);
        match unit {
            _ if s == 1 => "i jedna sekunda".into(),
            2 if s == 2 => "i dwie sekundy".into(),
            2 if tens != 1 => format!("i {} dwie sekundy", TENS[tens]),
            3 | 4 if tens != 1 => format!("i {} sekundy", number(s)),
            _ => format!("i {} sekund", number(s)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn say(lang: &str, h: u32, m: u32, s: usize) -> String {
        let (all, (hour, minute)) = (all(lang, true), at(h, m));
        format!("{} {} {}", all.hours[hour], all.minutes[minute], all.seconds[s])
    }
    #[test]
    fn french() {
        assert_eq!(say("fr", 16, 29, 37), "Seize heures vingt-neuf et trente-sept secondes");
        assert_eq!(say("fr", 1, 1, 1), "Une heure une et une seconde");
        assert_eq!(say("fr", 21, 21, 21), "Vingt et une heures vingt et une et vingt et une secondes");
        assert_eq!(say("fr", 0, 0, 0), "Minuit pile et zéro seconde");
        assert_eq!(say("fr", 12, 30, 2), "Midi trente et deux secondes");
        assert_eq!(say("fr", 9, 0, 59), "Neuf heures pile et cinquante-neuf secondes");
        let twelve = all("fr", false);
        assert_eq!([0, 1, 12, 13].map(|h: usize| twelve.hours[h].as_str()), ["Minuit", "Une heure", "Midi", "Une heure"]);
    }
    #[test]
    fn english() {
        assert_eq!(say("en", 16, 29, 37), "Sixteen twenty-nine and thirty-seven seconds");
        assert_eq!(say("en", 9, 5, 1), "Nine oh five and one second");
        assert_eq!(say("en", 9, 0, 0), "Nine o’clock and zero seconds");
        assert_eq!((say("en", 0, 0, 2), say("en", 12, 0, 2)), ("Midnight exactly and two seconds".into(), "Noon exactly and two seconds".into()));
        let twelve = all("en", false);
        assert_eq!((&*twelve.hours[0], &*twelve.hours[16], &*twelve.hours[12]), ("Twelve", "Four", "Twelve"));
    }
    #[test]
    fn polish() {
        assert_eq!(say("pl", 16, 29, 37), "Szesnasta dwadzieścia dziewięć i trzydzieści siedem sekund");
        assert_eq!(say("pl", 21, 5, 1), "Dwudziesta pierwsza zero pięć i jedna sekunda");
        assert_eq!(say("pl", 0, 0, 2), "Północ równo i dwie sekundy");
        assert_eq!(say("pl", 0, 22, 22), "Zero dwadzieścia dwa i dwadzieścia dwie sekundy");
        assert_eq!(say("pl", 12, 0, 12), "Południe równo i dwanaście sekund");
        let s = |n: usize| all("pl", true).seconds[n].clone();
        assert_eq!(
            [s(4), s(5), s(14), s(21), s(32), s(43)],
            ["i cztery sekundy", "i pięć sekund", "i czternaście sekund", "i dwadzieścia jeden sekund", "i trzydzieści dwie sekundy", "i czterdzieści trzy sekundy"]
        );
    }
    #[test]
    fn there_is_something_for_every_moment() {
        for lang in ["fr", "en", "pl", "de"] {
            let a = all(lang, true);
            assert_eq!((a.hours.len(), a.minutes.len(), a.seconds.len()), (26, 61, 60));
            assert!(a.hours.iter().chain(&a.minutes).chain(&a.seconds).all(|s| !s.is_empty()));
        }
    }
}
