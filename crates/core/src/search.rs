//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.
use serde::{Deserialize, Serialize};

pub fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ł' | 'ľ' | 'ĺ' => 'l',
        'ń' | 'ñ' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ß' | 'ș' | 'ş' => 's',
        'ť' | 'ț' | 'ţ' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' => 'y',
        '’' => '\'',
        c => c,
    }
}
/// Letters as they are compared. "œ" is typed as two, and accents that are letters of their own are not typed at all.
fn letters(s: &str) -> impl Iterator<Item = (char, char)> + '_ {
    s.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).flat_map(|c| {
        let two = match c {
            'œ' | 'Œ' => Some(['o', 'e']),
            'æ' | 'Æ' => Some(['a', 'e']),
            _ => None,
        };
        let [a, b] = two.map_or([Some((c, fold(c))), None], |[a, b]| [Some((if c.is_uppercase() { a.to_ascii_uppercase() } else { a }, a)), Some((b, b))]);
        a.into_iter().chain(b)
    })
}
/// One bit for each letter and figure, to see at once that a word cannot be in a name.
fn bits(s: &[char]) -> u64 {
    s.iter().fold(0, |m, c| {
        m | match c {
            'a'..='z' => 1 << (*c as u32 - 'a' as u32),
            '0'..='9' => 1 << (26 + *c as u32 - '0' as u32),
            _ => 0,
        }
    })
}

/// A name, ready to be compared. Making one takes longer than comparing it, so those of the apps and settings are kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Name {
    low: Text,
    /// Without spaces and signs: "wifi" finds Wi-Fi. Empty if that makes no difference.
    tight: Text,
    bits: u64,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Text {
    c: Vec<char>,
    /// Which word every letter belongs to, from 0.
    word: Vec<u16>,
}
impl Text {
    fn starts(&self, i: usize) -> bool {
        i == 0 || self.word[i] != self.word[i - 1]
    }
}

impl Name {
    pub fn new(name: &str) -> Self {
        let mut low = Text::default();
        let (mut before, mut word) = (None::<char>, 0u16);
        for (c, f) in letters(name) {
            let new = before.is_some_and(|b| c.is_alphanumeric() && (!b.is_alphanumeric() || c.is_uppercase() && b.is_lowercase() || c.is_ascii_digit() && !b.is_ascii_digit()));
            word = word.saturating_add(new as u16);
            low.c.push(f);
            low.word.push(word);
            before = Some(c);
        }
        let mut tight = Text::default();
        if low.c.iter().any(|c| !c.is_alphanumeric()) {
            let keep = || low.c.iter().zip(&low.word).filter(|x| x.0.is_alphanumeric());
            tight = Text { c: keep().map(|x| *x.0).collect(), word: keep().map(|x| *x.1).collect() };
        }
        Self { bits: bits(&low.c), low, tight }
    }
    fn tight(&self) -> &Text {
        if self.tight.c.is_empty() {
            &self.low
        } else {
            &self.tight
        }
    }
}

/// Words nobody would miss: "luminosité de l'écran" means what "luminosité écran" does.
const SMALL: [&str; 37] = [
    "a", "an", "au", "aux", "d", "dans", "de", "des", "do", "du", "en", "et", "for", "in", "l", "la", "le", "les", "ma", "mes", "mon", "my", "na", "of", "on", "pour", "sur", "the", "to", "un", "une",
    "votre", "w", "with", "your", "z", "and",
];

pub fn small(word: &str) -> bool {
    SMALL.iter().any(|s| s.eq_ignore_ascii_case(word))
}

struct Word {
    c: Vec<char>,
    bits: u64,
    /// It may be missing in a name.
    small: bool,
}
/// What was typed, ready to be compared with many names.
pub struct Query {
    words: Vec<Word>,
    /// All of it without spaces and signs.
    whole: Vec<char>,
}
impl Query {
    pub fn new(typed: &str) -> Self {
        let low: String = letters(typed).map(|x| x.1).collect();
        let mut words: Vec<Word> = low
            .split(|c: char| c.is_whitespace() || c == '\'')
            .filter(|w| !w.is_empty())
            .map(|w| {
                let c: Vec<char> = w.chars().collect();
                Word { bits: bits(&c), small: SMALL.contains(&w), c }
            })
            .collect();
        if words.iter().all(|w| w.small) {
            words.iter_mut().for_each(|w| w.small = false);
        }
        Self { words, whole: low.chars().filter(|c| c.is_alphanumeric()).collect() }
    }

    /// Higher is better, 1000 is the name itself; `None` when it is something else. Every word must be somewhere.
    pub fn score(&self, name: &Name) -> Option<i32> {
        let less = (name.low.c.len() as i32 / 4).min(15);
        if self.whole.len() > 1 && self.whole == name.tight().c {
            return Some(1000 - less);
        }
        let (mut total, mut n, mut without) = (0, 0, 0);
        for w in &self.words {
            match word_score(w, name) {
                Some(s) => (total, n) = (total + s, n + 1),
                None if w.small => without += 80,
                None => return self.joined(name).map(|s| s - less),
            }
        }
        let apart = (n > 0).then(|| total / n - without);
        apart.max(self.joined(name)).map(|s| s - less)
    }
    /// "power poi" is on its way to PowerPoint.
    fn joined(&self, name: &Name) -> Option<i32> {
        (self.words.len() > 1 && self.whole.len() > 2 && name.tight().c.starts_with(&self.whole)).then_some(START)
    }
}

/// Higher is better; `None` when `query` does not match. For a few names; for many of them make the `Query` once.
pub fn score(query: &str, name: &str) -> Option<i32> {
    Query::new(query).score(&Name::new(name))
}

const START: i32 = 800;
/// The maker's name comes first in many names, so the beginning of a later word is nearly as good.
const WORD: i32 = 720;
const INSIDE: i32 = 300;
const PARTS: i32 = 620;
const SLIP: i32 = 230;
/// From here on the letters were typed as they are in the name, at the beginning of its words.
pub const SURE: i32 = 400;

fn word_score(w: &Word, name: &Name) -> Option<i32> {
    let q = &w.c[..];
    let missing = (w.bits & !name.bits).count_ones();
    if missing == 0 {
        if let Some(s) = whole(q, &name.low) {
            return Some(s);
        }
        let plain = q.iter().all(|c| c.is_alphanumeric());
        let tight = name.tight();
        if !plain {
            // "wi-fi" for Wifi, but "c++" is not a C.
            let q: Vec<char> = q.iter().copied().filter(|c| c.is_alphanumeric()).collect();
            return if q.len() > 2 { whole(&q, tight).map(|s| s - 20) } else { None };
        }
        if !name.tight.c.is_empty() {
            if let Some(s) = whole(q, tight) {
                return Some(s - 20);
            }
        }
        if let Some(s) = parts(q, tight) {
            return Some(s);
        }
        return in_order(q, &name.low).max(slips(q, tight));
    }
    // Every slip can bring one letter that is not in the name.
    if missing > spare(q.len()) as u32 {
        return None;
    }
    slips(q, name.tight())
}
/// The word as it was typed.
fn whole(q: &[char], t: &Text) -> Option<i32> {
    let n = q.len();
    if n == 0 || n > t.c.len() {
        return None;
    }
    let mut best = None;
    for i in 0..=t.c.len() - n {
        if t.c[i] != q[0] || t.c[i..i + n] != *q {
            continue;
        }
        let ends = i + n == t.c.len() || t.starts(i + n) || !t.c[i + n].is_alphanumeric();
        let s = match () {
            _ if i == 0 && n == t.c.len() => 1000,
            _ if i == 0 => START + ends as i32 * 30,
            _ if t.starts(i) => WORD + ends as i32 * 30,
            // One or two letters are in nearly everything.
            _ if n < 3 => continue,
            _ => INSIDE - i.min(40) as i32,
        };
        best = best.max(Some(s));
    }
    best
}
/// The beginnings of several words: "vsc" and "vscode" are Visual Studio Code, "cs2" is Counter-Strike 2.
fn parts(q: &[char], t: &Text) -> Option<i32> {
    const NO: i32 = i32::MAX / 2;
    const SKIP: i32 = 60;
    if q.len() < 2 || t.word.last().is_none_or(|w| *w == 0) {
        return None;
    }
    // What it costs to have found the letters so far, the last of them at each place of the name.
    let mut cost: Vec<i32> = (0..t.c.len()).map(|i| if t.starts(i) && t.c[i] == q[0] { t.word[i].min(3) as i32 * 30 } else { NO }).collect();
    for c in &q[1..] {
        let (mut next, mut near, mut any) = (vec![NO; t.c.len()], NO, false);
        for i in 1..t.c.len() {
            near = near.min(cost[i - 1].saturating_sub(SKIP * (t.word[i - 1] as i32 + 1)));
            if t.c[i] != *c {
                continue;
            }
            next[i] = if t.starts(i) {
                if near > NO / 2 {
                    NO
                } else {
                    near + SKIP * t.word[i] as i32 + 15
                }
            } else {
                cost[i - 1]
            };
            any |= next[i] < NO;
        }
        if !any {
            return None;
        }
        cost = next;
    }
    let cost = cost.into_iter().min().unwrap_or(NO);
    (cost < NO).then_some(PARTS - cost).filter(|s| *s >= if q.len() == 2 { PARTS - SKIP } else { SURE })
}
/// Letters in order, starting at a word, without big holes.
fn in_order(q: &[char], t: &Text) -> Option<i32> {
    let n = q.len();
    if n < 3 {
        return None;
    }
    (0..t.c.len())
        .filter(|&i| t.c[i] == q[0] && t.starts(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = t.c[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}
/// How many slips of the fingers a word may have. Short ones are taken at their word.
fn spare(n: usize) -> usize {
    match n {
        0..4 => 0,
        4..8 => 1,
        _ => 2,
    }
}
/// The beginning of a word but for a slip or two: a wrong letter, one too many, one left out, or two the wrong way round.
fn slips(q: &[char], t: &Text) -> Option<i32> {
    let (n, most) = (q.len(), spare(q.len()));
    if most == 0 {
        return None;
    }
    let mut best = None;
    for s in (0..t.c.len()).filter(|&s| t.starts(s)) {
        // The first letter is hardly ever wrong, unless it changed places with the next one.
        let rest = &t.c[s..];
        let first = rest[0] == q[0];
        if !first && (n < 5 || !(rest[0] == q[1] || rest.get(1) == Some(&q[1]))) {
            continue;
        }
        let Some((slips, len)) = distance(q, rest, most) else { continue };
        let ends = s + len == t.c.len() || t.starts(s + len);
        best = best.max(Some(SLIP - 60 * (slips as i32 - 1) - if first { 0 } else { 40 } + ends as i32 * 25 - (s > 0) as i32 * 5));
    }
    best
}
/// How many slips turn a beginning of `t` into `q`, if at most `most`, and how long that beginning is.
fn distance(q: &[char], t: &[char], most: usize) -> Option<(usize, usize)> {
    const WIDE: usize = 5;
    // Only `most` places beside the diagonal matter: row[k] is for the letter i + k - most of the name.
    let (mut old, mut row) = ([usize::MAX / 2; WIDE], [usize::MAX / 2; WIDE]);
    (0..=most).for_each(|j| row[most + j] = j);
    for i in 1..=q.len() {
        let mut new = [usize::MAX / 2; WIDE];
        for k in 0..=2 * most {
            let Some(j) = (i + k).checked_sub(most).filter(|j| *j <= t.len()) else { continue };
            let mut d = if k < 2 * most { row[k + 1] + 1 } else { usize::MAX / 2 };
            if j > 0 {
                d = d.min(row[k] + (q[i - 1] != t[j - 1]) as usize);
                if k > 0 {
                    d = d.min(new[k - 1] + 1);
                }
                if i > 1 && j > 1 && q[i - 1] == t[j - 2] && q[i - 2] == t[j - 1] {
                    d = d.min(old[k] + 1);
                }
            }
            new[k] = d;
        }
        if new.iter().all(|d| *d > most) {
            return None;
        }
        (old, row) = (row, new);
    }
    // Of equally good ones the longest, as it may be the end of the word.
    let (k, d) = row.iter().enumerate().take(2 * most + 1).min_by_key(|(k, d)| (**d, usize::MAX - k))?;
    (*d <= most).then_some((*d, q.len() + k - most))
}

/// Something Windows can be set to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub name: String,
    /// What else people call it, with semicolons between.
    pub words: String,
    /// The page it is on, or the `{…}` of a task of the control panel.
    pub page: String,
    /// This is the page, not one thing on it.
    pub whole: bool,
}
/// The list of settings that Windows keeps for its own search (XML). Names and words are still references to its texts.
/// What only the control panel has is left out; it comes with an address nobody else can open.
pub fn settings(xml: &str) -> Vec<Setting> {
    fn tag<'a>(s: &'a str, open: &str) -> Option<&'a str> {
        let s = &s[s.find(open)? + open.len()..];
        Some(s[..s.find('<')?].trim())
    }
    let part = |s: &str| ["<GroupID>", "<SettingID>", "Type=\"Group\"", "Type=\"Setting\""].iter().any(|t| s.contains(t));
    let one = |s: &str| {
        let page = tag(s, "<PageID>").or_else(|| tag(s, "<Node Type=\"Page\">")).filter(|_| !s.contains("<DeepLink>"))?;
        let text = |t| tag(s, t).unwrap_or_default().to_string();
        Some(Setting { name: text("<Description>"), words: text("<HighKeywords>"), page: page.into(), whole: !part(s) })
    };
    xml.split("</SearchableContent>").filter_map(one).collect()
}

/// More than a thousand settings with ten times as many words. They are looked up like in the index of a book, so that a key
/// costs little more with them than without.
#[derive(Default)]
pub struct Catalog {
    list: Vec<(Setting, Name)>,
    /// Every word, in order, and the settings that have it.
    index: Vec<(Name, Vec<u16>)>,
}
impl Catalog {
    pub fn new(list: Vec<Setting>) -> Self {
        let mut words = std::collections::BTreeMap::<Vec<char>, Vec<u16>>::new();
        let one = |(i, s): (usize, Setting)| {
            for text in [&s.name, &s.words] {
                let low: String = letters(text).map(|x| x.1).collect();
                for w in low.split(|c: char| c.is_whitespace() || ";,/()'".contains(c)).filter(|w| !w.is_empty()) {
                    // "Wi-Fi" is found as "wifi" and as "fi".
                    let tight = w.chars().filter(|c| c.is_alphanumeric()).collect::<Vec<_>>();
                    for w in w.split(|c: char| !c.is_alphanumeric()).map(|w| w.chars().collect()).chain([tight]).filter(|w: &Vec<char>| !w.is_empty()) {
                        let of = words.entry(w).or_default();
                        if of.last() != Some(&(i as u16)) {
                            of.push(i as u16);
                        }
                    }
                }
            }
            let name = Name::new(&s.name);
            // The words are in the index now.
            (Setting { words: String::new(), ..s }, name)
        };
        let list = list.into_iter().take(u16::MAX as usize).enumerate().map(one).collect();
        let index = words.into_iter().map(|(c, of)| (Name { bits: bits(&c), low: Text { word: vec![0; c.len()], c }, tight: Text::default() }, of)).collect();
        Self { list, index }
    }
    /// The best few of them, with how well they fit.
    pub fn find(&self, q: &Query, most: usize) -> Vec<(i32, &Setting)> {
        // One letter is the beginning of hundreds of them.
        if q.whole.len() < 2 || self.list.is_empty() {
            return vec![];
        }
        let (mut fits, mut words) = (vec![0i32; self.list.len()], 0);
        for w in &q.words {
            let from = self.index.partition_point(|x| x.0.low.c[..] < w.c[..]);
            let mut here = vec![0i32; self.list.len()];
            let mut put = |of: &[u16], s: i32| of.iter().for_each(|i| here[*i as usize] = here[*i as usize].max(s));
            let mut any = false;
            for (n, of) in self.index[from..].iter().take_while(|x| x.0.low.c.starts_with(&w.c)) {
                put(of, if n.low.c.len() == w.c.len() { 380 } else { 340 });
                any = true;
            }
            if !any {
                for (n, of) in self.index.iter().filter(|x| (w.bits & !x.0.bits).count_ones() <= spare(w.c.len()) as u32) {
                    if let Some(s) = slips(&w.c, &n.low) {
                        put(of, s - 40);
                        any = true;
                    }
                }
            }
            if !any && w.small {
                continue;
            }
            words += 1;
            for (f, h) in fits.iter_mut().zip(here) {
                *f = if *f < 0 || h == 0 && !w.small { i32::MIN / 2 } else { *f + if h == 0 { 260 } else { h } };
            }
        }
        if words == 0 {
            return vec![];
        }
        let mut out: Vec<(i32, &Setting)> = self
            .list
            .iter()
            .zip(fits)
            .filter(|(_, f)| *f > 0)
            .map(|((s, name), f)| {
                // By its name if it can be: there are too many of them for letters here and there to count.
                let named = q.score(name).filter(|s| *s >= SURE);
                (named.unwrap_or(f / words).max(f / words) - if s.whole { 50 } else { 65 }, s)
            })
            .collect();
        out.sort_by_key(|(s, x)| (-s, x.name.len()));
        out.truncate(most);
        out
    }
    pub fn len(&self) -> usize {
        self.list.len()
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(char::is_whitespace)?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" if crate::i18n::language_code() == "fr" => ("Wikipédia", "https://fr.wikipedia.org/w/index.php?search="),
        "wiki" | "w" => ("Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x`, `localhost:3000` or `192.168.1.1` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    for scheme in ["https://", "http://"] {
        if q.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme)) {
            // A local host can be just one letter. A path or query alone is not a host.
            let authority = q[scheme.len()..].split(['/', '?', '#']).next()?;
            let host = authority.rsplit('@').next()?;
            return (!host.is_empty() && !host.starts_with(':')).then(|| q.to_string());
        }
    }
    let host = q.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').unwrap_or((host, "443"));
    port.parse::<u16>().ok()?;
    // Things on this PC or in the house seldom have a certificate.
    if host.eq_ignore_ascii_case("localhost") {
        return Some(format!("http://{q}"));
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let near = ip.is_loopback() || ip.is_private() || ip.is_link_local();
        return Some(format!("{}://{q}", if near { "http" } else { "https" }));
    }
    let tld = host.rsplit('.').next()?.to_ascii_lowercase();
    let known = ["com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs"];
    // Countries, but none that is an ending of files as well: `py`, `sh`, `md`, `do`, `in`, `ps`, `so`, `st`.
    let countries = [
        "ar", "at", "au", "be", "bg", "bo", "br", "by", "ca", "ch", "cl", "cn", "cr", "cu", "cz", "dk", "ec", "ee", "es", "fi", "fr", "gr", "gt", "hk", "hn", "hr", "hu", "ie", "il", "it", "jp", "kr",
        "kz", "lt", "lu", "lv", "ma", "mx", "ni", "nl", "no", "nz", "pa", "pe", "pt", "ro", "ru", "se", "si", "sk", "sn", "sv", "tn", "tr", "tw", "ua", "us", "uy", "ve", "vn", "za",
    ];
    // `index.html.fr` is a page in French, not a site.
    let file = || host.rsplit('.').nth(1).is_some_and(|n| ["html", "htm", "css", "js", "json", "xml", "svg", "txt"].iter().any(|e| n.eq_ignore_ascii_case(e)));
    let site = known.contains(&tld.as_str()) || countries.contains(&tld.as_str()) && !file() && !host.contains("..");
    (host.contains('.') && !host.starts_with('.') && !host.contains('@') && site).then(|| format!("https://{q}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).min_by_key(|x| (-x.0, x.1.len())).map(|x| x.1)
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn reads_the_settings_of_windows() {
        // Two ways of writing it down, and one entry of the control panel.
        let xml = r#"<PCSettings>
  <SearchableContent><SettingIdentity><SettingPaths><Path><PageID>SettingsPageAbout</PageID></Path></SettingPaths></SettingIdentity>
    <SettingInformation><Description>@{a}</Description><HighKeywords>@{b}</HighKeywords></SettingInformation></SearchableContent>
  <SearchableContent><SettingIdentity><SettingPaths><Path><Node Type="Page">SettingsPageAbout</Node><Node Type="Setting">Rename</Node></Path>
    <Path><Node Type="Page">Other</Node></Path></SettingPaths></SettingIdentity><SettingInformation><Description>@{c}</Description></SettingInformation></SearchableContent>
  <SearchableContent><PageID>{1}</PageID><DeepLink>x.exe</DeepLink><Description>@{d}</Description></SearchableContent>
</PCSettings>"#;
        let s = |name: &str, words: &str, whole| Setting { name: name.into(), words: words.into(), page: "SettingsPageAbout".into(), whole };
        assert_eq!(settings(xml), [s("@{a}", "@{b}", true), s("@{c}", "", false)]);
        assert!(settings("<PageID>").is_empty());
    }
    #[test]
    fn settings_are_found_by_name_and_by_what_people_call_them() {
        let one = |name: &str, words: &str, whole| Setting { name: name.into(), words: words.into(), whole, ..Default::default() };
        let c = Catalog::new(vec![
            one("À propos de votre PC", "infos système; PC info;Nom de l’ordinateur; à propos du PC", true),
            one("Modifier la luminosité", "écran sombre;éclairage", false),
            one("Paramètres Wi-Fi", "réseau sans fil", true),
        ]);
        let first = |q: &str| c.find(&Query::new(q), 4).first().map(|x| x.1.name.clone()).unwrap_or_default();
        for q in ["à propos de votre pc", "a propos", "infos systeme", "pc inf", "nom de l'ordi", "nom ordinateur", "infos du systeme pc", "info", "pc", "ordinatuer"] {
            assert_eq!(first(q), "À propos de votre PC", "{q}");
        }
        for q in ["luminosité de l'écran", "luminosité", "luminostié", "eclairage"] {
            assert_eq!(first(q), "Modifier la luminosité", "{q}");
        }
        assert_eq!((first("wifi"), first("wi-fi")), ("Paramètres Wi-Fi".into(), "Paramètres Wi-Fi".into()));
        for q in ["ropos", "aopvp", "ordinateur bleu", "p", ";", ";;;;", "", "'", "de"] {
            assert_eq!(first(q), if q == "de" { "À propos de votre PC" } else { "" }, "{q}");
        }
        assert!(c.find(&Query::new("à propos de votre pc"), 1)[0].0 > c.find(&Query::new("pc info"), 1)[0].0);
        assert!(Catalog::default().find(&Query::new("pc"), 4).is_empty());
    }
    #[test]
    fn accents_need_not_be_typed() {
        for (typed, name) in
            [("priklad", "Příklad"), ("tazky", "Ťažký"), ("dabel", "Ďábel"), ("lubica", "Ľubica"), ("erzsebet furdo", "Erzsébet Fürdő"), ("stiri tari", "Știri Țări"), ("dorde", "Đorđe")]
        {
            assert!(score(typed, name).is_some(), "{typed}");
            assert_eq!(score(typed, name), score(name, name), "{typed}");
        }
    }
    #[test]
    fn a_slip_of_the_fingers_still_finds_it() {
        let apps = ["Google Chrome", "Discord", "Spotify", "Notepad", "Visual Studio Code"];
        // Two the wrong way round, a wrong one, one too many, one left out.
        for typed in ["chorme", "chrime", "chroome", "chome"] {
            assert_eq!(best(typed, &apps), Some("Google Chrome"), "{typed}");
        }
        assert_eq!(best("sptify", &apps), Some("Spotify"));
        assert_eq!(best("studoi", &apps), Some("Visual Studio Code"));
        assert_eq!((best("hcrome", &apps), best("xhrome", &apps)), (Some("Google Chrome"), Some("Google Chrome")));
        // Typed right always wins, a short word has one slip at most, and the shortest are taken at their word.
        assert!(score("note", "Notepad") > score("nite", "Notepad"));
        assert_eq!((best("chorem", &apps), best("dsi", &apps), best("xota", &apps)), (None, None, None));
        // A long one may have two.
        assert_eq!((best("phtoshpo", &["Photos", "Adobe Photoshop 2025"]), score("phtoshxx", "Photoshop")), (Some("Adobe Photoshop 2025"), None));
        assert_eq!(distance(&['a', 'b'], &[], 1), None);
        assert_eq!(distance(&['a'], &[], 1), Some((1, 0)));
    }
    /// As people type, against what a computer has. The first one is what they meant.
    #[test]
    fn it_finds_what_was_meant() {
        let names = [
            "7-Zip File Manager",
            "Adobe Acrobat",
            "Adobe Photoshop 2025",
            "Adobe Premiere Pro 2025",
            "Audacity",
            "Battle.net",
            "Bloc-notes",
            "Calculatrice",
            "Calendrier",
            "Caméra",
            "Centre de téléchargement",
            "Cœur de pirate",
            "Connexion Bureau à distance",
            "Counter-Strike 2",
            "Discord",
            "DaVinci Resolve",
            "Docker Desktop",
            "Éditeur du Registre",
            "Epic Games Launcher",
            "Excel",
            "Explorateur de fichiers",
            "FileZilla",
            "Firefox",
            "Force Interactive",
            "Gestion de l’ordinateur",
            "Gestionnaire des tâches",
            "GIMP 2.10",
            "Git Bash",
            "Google Chrome",
            "Google Drive",
            "Google Earth Pro",
            "Grand Theft Auto V",
            "Horloge",
            "Intel Graphics Software",
            "Invite de commandes",
            "iTunes",
            "KeePassXC",
            "Lecteur multimédia VLC",
            "LibreOffice Calc",
            "LibreOffice Writer",
            "Microsoft Edge",
            "Microsoft Store",
            "Microsoft Teams",
            "Moniteur de ressources",
            "Nettoyage de disque",
            "Notepad++",
            "Notion",
            "NVIDIA App",
            "OBS Studio (64bit)",
            "Obsidian",
            "Observateur d’événements",
            "OneDrive",
            "OneNote",
            "Outil Capture d’écran",
            "Outlook",
            "Paint",
            "Panneau de configuration",
            "Paramètres",
            "Photos",
            "PowerPoint",
            "PowerToys (Preview)",
            "qBittorrent",
            "Raspberry Pi Imager",
            "Sécurité Windows",
            "Services",
            "Signal",
            "Slack",
            "Spotify",
            "Steam",
            "Sublime Text",
            "Telegram Desktop",
            "The Witcher 3: Wild Hunt",
            "Thunderbird",
            "Visual Studio 2022",
            "Visual Studio Code",
            "WhatsApp",
            "WinSCP",
            "Windows PowerShell",
            "Windows Terminal",
            "WinRAR",
            "Word",
            "Xbox",
            "Zoom Workplace",
        ];
        let mut wrong = vec![];
        for (typed, meant) in [
            // Whole and partial words.
            ("chrome", "Google Chrome"),
            ("chro", "Google Chrome"),
            ("word", "Word"),
            ("power poi", "PowerPoint"),
            ("power point", "PowerPoint"),
            ("photosh", "Adobe Photoshop 2025"),
            ("phot", "Photos"),
            ("bloc note", "Bloc-notes"),
            ("blocnote", "Bloc-notes"),
            ("bureau distance", "Connexion Bureau à distance"),
            ("7zip", "7-Zip File Manager"),
            ("theft auto", "Grand Theft Auto V"),
            ("battlenet", "Battle.net"),
            ("whats app", "WhatsApp"),
            ("the witch", "The Witcher 3: Wild Hunt"),
            // Without accents, or with signs typed in another way.
            ("ecran", "Outil Capture d’écran"),
            ("capture d'écran", "Outil Capture d’écran"),
            ("evenements", "Observateur d’événements"),
            ("securite", "Sécurité Windows"),
            ("gestionnaire taches", "Gestionnaire des tâches"),
            ("coeur", "Cœur de pirate"),
            ("telech", "Centre de téléchargement"),
            ("camera", "Caméra"),
            ("editeur registre", "Éditeur du Registre"),
            ("gestion de l'ordinateur", "Gestion de l’ordinateur"),
            // Beginnings of words.
            ("vsc", "Visual Studio Code"),
            ("vscode", "Visual Studio Code"),
            ("obs", "OBS Studio (64bit)"),
            ("cs2", "Counter-Strike 2"),
            ("gta", "Grand Theft Auto V"),
            ("gdrive", "Google Drive"),
            ("vs2022", "Visual Studio 2022"),
            ("witcher3", "The Witcher 3: Wild Hunt"),
            // Slips.
            ("chorme", "Google Chrome"),
            ("chrmoe", "Google Chrome"),
            ("spotfy", "Spotify"),
            ("sptify", "Spotify"),
            ("discrod", "Discord"),
            ("firefix", "Firefox"),
            ("fierfox", "Firefox"),
            ("calculatirce", "Calculatrice"),
            ("calcualtrice", "Calculatrice"),
            ("parametre", "Paramètres"),
            ("paramtres", "Paramètres"),
            ("gestionaire", "Gestionnaire des tâches"),
            ("gestionaire des taches", "Gestionnaire des tâches"),
            ("photoshpo", "Adobe Photoshop 2025"),
            ("phtoshpo", "Adobe Photoshop 2025"),
            ("exel", "Excel"),
            ("excell", "Excel"),
            ("outlok", "Outlook"),
            ("whatsap", "WhatsApp"),
            ("whatapp", "WhatsApp"),
            ("thunderbrid", "Thunderbird"),
            ("telegarm", "Telegram Desktop"),
            ("explorateru", "Explorateur de fichiers"),
            ("itnues", "iTunes"),
            ("stema", "Steam"),
            ("sream", "Steam"),
            ("visaul studio code", "Visual Studio Code"),
            ("comande", "Invite de commandes"),
            ("dicsord", "Discord"),
            ("premeire", "Adobe Premiere Pro 2025"),
            ("obsidain", "Obsidian"),
            ("notpead", "Notepad++"),
        ] {
            let got = best(typed, &names).unwrap_or_default();
            if got != meant {
                wrong.push(format!("{typed}: {got}, not {meant}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert_eq!((score("ch", "Affichage"), score("a", "Photos")), (None, None));
        for typed in ["impots 2025", "qzxv", "recette de cuisine", "meteo paris"] {
            assert_eq!(best(typed, &names), None, "{typed}");
        }
    }
    #[test]
    fn explicit_urls_need_a_host_instead_of_a_minimum_length() {
        for q in ["http://pi", "HTTPS://nas", "http://x/a", "https://[::1]:8443/"] {
            assert_eq!(as_url(q).as_deref(), Some(q));
        }
        for q in ["http:///folder", "https://?query", "http://#anchor", "http://:8080", "https://user@/path"] {
            assert_eq!(as_url(q), None, "{q}");
        }
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        for q in ["localhost", "LocalHost:3000/app", "127.0.0.1:8080", "192.168.1.1", "10.0.0.2/admin"] {
            assert_eq!(as_url(q), Some(format!("http://{q}")), "{q}");
        }
        assert_eq!(as_url("1.1.1.1").as_deref(), Some("https://1.1.1.1"));
        for q in ["1.2.3", "300.1.1.1", "192.168.1.1:x", "localhost.txt"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(as_url("hello world.com"), None);
        for q in ["GITHUB.COM", "example.com:8443/x", "example.com?q=a.b", "example.com#top"] {
            assert_eq!(as_url(q), Some(format!("https://{q}")));
        }
        assert_eq!(as_url("HTTPS://Example.com").as_deref(), Some("HTTPS://Example.com"));
        for q in ["ola@example.com", "example.com:x", "example.com:", "example.com:99999", "notes.txt?a.com", ".com:80", "https://"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
    #[test]
    fn a_site_of_a_country_is_an_address_and_a_file_is_none() {
        for q in [
            "lemonde.fr",
            "LeMonde.fr/politique",
            "repubblica.it",
            "rae.es",
            "amazon.ca",
            "www.gov.br",
            "sat.gob.mx",
            "bbc.co.uk",
            "yandex.ru",
            "allegro.pl",
            "spiegel.de",
            "baidu.cn",
            "rtbf.be",
            "admin.ch",
            "impots.gouv.fr",
            "publico.pt",
        ] {
            assert_eq!(as_url(q), Some(format!("https://{q}")), "{q}");
        }
        let files = "rapport.pdf photo.jpg main.py run.sh README.md notes.do configure.in setup.exe archive.zip film.mov page.html index.html.fr style.css.br data.json.es a.mxl lib.so font.ps notes.final.txt photo.fr.jpg";
        for q in files.split(' ').chain(["3.14", "12.50", "1.2.3", "3,14", "v1.2", "24.12.2026", "fr", ".fr", "lemonde.", "moi@lemonde.fr", "lemonde .fr", "J.C.", "etc..fr"]) {
            assert_eq!(as_url(q), None, "{q}");
        }
    }
    #[test]
    fn shortcuts_accept_pasted_whitespace_and_full_width_spaces() {
        for q in ["yt\tlo fi", "yt\u{3000}lo fi", "yt\u{a0} lo fi"] {
            assert_eq!(shortcut(q), shortcut("yt lo fi"), "{q}");
        }
        assert_eq!(shortcut("yt\t "), None);
        assert_eq!(shortcut("ytlo fi"), None);
    }
}
