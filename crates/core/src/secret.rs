// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Is this a password? Looked at here and nowhere else: nothing of it is sent, counted or written down.
//!
//! It is a guess, and both ways of being wrong cost something. A harmless word behind dots costs a click on the eye. A password in
//! large letters costs more, but a list full of dots is of no use to anybody. So names, addresses, numbers and what programmers copy
//! all day are let through first, and only what is left has to look made up.
use crate::search::fold;
use std::iter::once;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Password,
    /// Made by a service for a program.
    Key,
}

/// What is not to be seen in a text.
#[derive(Clone, Debug, PartialEq)]
pub struct Secret {
    pub kind: Kind,
    /// Where it stands, in bytes, one behind the other.
    pub parts: Vec<Range<usize>>,
}

/// As many dots for a short one as for a long one.
const DOTS: &str = "••••••••";
/// How far into a long text keys are looked for: further than any of it is ever shown.
const FAR: usize = 24_000;
/// Longer than this and in one piece it is data.
const LONG: usize = 256;

/// Look for a password or a key in what was copied.
pub fn find(text: &str) -> Option<Secret> {
    let parts = keys(text);
    if !parts.is_empty() {
        return Some(Secret { kind: Kind::Key, parts });
    }
    let parts = sign_ins(text);
    if !parts.is_empty() {
        return Some(Secret { kind: Kind::Password, parts });
    }
    let from = text.len() - text.trim_start().len();
    let t = text.trim();
    if t.len() > LONG * 4 || t.contains(char::is_whitespace) {
        return None;
    }
    let (skip, word) = value(t);
    // Where it says so itself, a digit is enough.
    let says = skip > 0 && word.len() >= 6 && word.contains(|c: char| c.is_ascii_digit()) && !written(word);
    (says || made_up(word)).then(|| Secret { kind: if word.chars().count() >= 32 { Kind::Key } else { Kind::Password }, parts: once(from + skip..from + skip + word.len()).collect() })
}
/// Somebody says it is one: all of it.
pub fn whole(text: &str) -> Secret {
    let from = text.len() - text.trim_start().len();
    Secret { kind: Kind::Password, parts: once(from..from + text.trim().len()).collect() }
}
/// The text with dots in it. How many there are says nothing about how long it is.
pub fn masked(text: &str, s: &Secret) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for p in &s.parts {
        let (Some(before), Some(it)) = (text.get(at..p.start), text.get(p.clone())) else { return DOTS.into() };
        out += before;
        let signs = match it.chars().count() {
            0..=5 => 0,
            6..=7 => 1,
            8..=11 => 2,
            _ => 3,
        };
        out.extend(it.chars().take(signs).take_while(|c| !c.is_whitespace()));
        out += DOTS;
        at = p.end;
    }
    out + text.get(at..).unwrap_or_default()
}

// What services give out has a beginning by which it can be told.

/// How a key begins, and how many signs follow at least.
const BEGINS: [(&str, usize); 36] = [
    ("sk-", 20),
    ("sk_live_", 16),
    ("sk_test_", 16),
    ("rk_live_", 16),
    ("rk_test_", 16),
    ("whsec_", 20),
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("ghr_", 30),
    ("github_pat_", 30),
    ("glpat-", 18),
    ("AKIA", 16),
    ("ASIA", 16),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("xoxa-", 16),
    ("xoxr-", 16),
    ("xoxs-", 16),
    ("xapp-", 16),
    ("AIza", 30),
    ("ya29.", 20),
    ("GOCSPX-", 20),
    ("npm_", 30),
    ("pypi-", 30),
    ("hf_", 24),
    ("gsk_", 30),
    ("xai-", 30),
    ("r8_", 30),
    ("figd_", 24),
    ("dop_v1_", 30),
    ("shpat_", 24),
    ("SG.", 40),
    ("lin_api_", 24),
    ("AGE-SECRET-KEY-1", 30),
];
fn in_key(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}
fn keys(text: &str) -> Vec<Range<usize>> {
    let b = &text.as_bytes()[..text.len().min(FAR)];
    let (mut out, mut at): (Vec<Range<usize>>, usize) = (vec![], 0);
    while at < b.len() {
        // In the middle of a word nothing begins.
        if at > 0 && in_key(b[at - 1]) || !matches!(b[at], b'-' | b'a'..=b'z' | b'A'..=b'Z') {
            at += 1;
            continue;
        }
        match block(text, at).or_else(|| token(b, at)).or_else(|| known(b, at)) {
            Some(p) => {
                at = p.end;
                out.push(p);
            }
            None => at += 1,
        }
    }
    out
}
fn known(b: &[u8], at: usize) -> Option<Range<usize>> {
    let (begin, least) = BEGINS.iter().find(|(k, _)| b[at..].starts_with(k.as_bytes()))?;
    let from = at + begin.len();
    let dots = begin.ends_with('.');
    let len = b[from..].iter().take_while(|c| in_key(**c) || dots && **c == b'.').count();
    let rest = &b[from..from + len];
    // `sk-learn-…` and `npm_config_…` are words.
    let digits = rest.iter().filter(|c| c.is_ascii_digit()).count();
    let amazon = begin.ends_with("IA") && !(len == *least && rest.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
    (len >= *least && digits >= 2 && !amazon).then(|| at..from + len)
}
/// Three parts with dots between them, of which the first is `{"` in other signs.
fn token(b: &[u8], at: usize) -> Option<Range<usize>> {
    if !b[at..].starts_with(b"eyJ") {
        return None;
    }
    let len = b[at..].iter().take_while(|c| in_key(**c) || **c == b'.').count();
    let all = &b[at..at + len];
    let parts: Vec<usize> = all.split(|c| *c == b'.').map(<[u8]>::len).collect();
    (parts.len() >= 3 && parts[0] >= 10 && parts[1] >= 10).then(|| at..at + len)
}
/// What stands between the two lines of a private key.
fn block(text: &str, at: usize) -> Option<Range<usize>> {
    let rest = text.get(at..)?.strip_prefix("-----BEGIN ")?;
    let name = rest.split("-----").next().filter(|n| n.len() < 40 && n.contains("PRIVATE KEY"))?;
    let from = at + "-----BEGIN -----".len() + name.len();
    let from = from + text[from..].len() - text[from..].trim_start().len();
    let to = text[from..].find("-----END").map_or(text.len(), |n| from + n);
    let to = from + text[from..to].trim_end().len();
    (to > from).then_some(from..to)
}
/// The password in `scheme://user:password@host`.
fn sign_ins(text: &str) -> Vec<Range<usize>> {
    let mut end = text.len().min(FAR);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = vec![];
    for (at, _) in text[..end].match_indices("://") {
        let from = at + 3;
        if !text[..at].ends_with(|c: char| c.is_ascii_alphanumeric()) {
            continue;
        }
        let who = &text[from..];
        let who = &who[..who.find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | '<' | '>')).unwrap_or(who.len())];
        let Some((name, word)) = who.rsplit_once('@').and_then(|(w, _)| w.split_once(':')) else { continue };
        // Only the place where one goes.
        if word.is_empty() || word.starts_with(['$', '{', '*', '[']) {
            continue;
        }
        let from = from + name.len() + 1;
        out.push(from..from + word.len());
    }
    out
}

// What people and password managers make up.

/// In `DB_PASSWORD=…` only what follows is to be looked at. How far that is, and the rest.
fn value(t: &str) -> (usize, &str) {
    const NAMES: [&str; 9] = ["password", "passwd", "passwort", "motdepasse", "mdp", "pwd", "secret", "token", "apikey"];
    if let Some((name, word)) = t.split_once(['=', ':']) {
        let plain: String = name.chars().filter(|c| c.is_alphanumeric()).map(fold).collect();
        if name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && NAMES.iter().any(|n| plain.ends_with(n)) {
            let bare = word.trim_start_matches(['"', '\'']);
            return (t.len() - bare.len(), bare.trim_end_matches(['"', '\'', ';', ',']));
        }
    }
    (0, t)
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Low,
    High,
    Digit,
    /// Something people only type into a password, or into a program.
    Sign,
    /// What stands between the parts of names and numbers.
    Joint,
    /// A letter of a script that has no large and small ones.
    Other,
}
fn sort(c: char) -> Sort {
    match c {
        '0'..='9' => Sort::Digit,
        '-' | '_' | '.' | '/' | ':' | ',' | '’' => Sort::Joint,
        c if c.is_lowercase() => Sort::Low,
        c if c.is_uppercase() => Sort::High,
        c if c.is_alphabetic() => Sort::Other,
        _ => Sort::Sign,
    }
}

/// What is counted of a word.
struct Shape {
    len: usize,
    low: usize,
    high: usize,
    digits: usize,
    signs: usize,
    joints: usize,
    /// How often one kind of sign follows on another. A capital before small letters is no change.
    changes: usize,
    /// Letters that belong to something that can be pronounced.
    said: usize,
    /// The longest of these parts.
    word: usize,
}
impl Shape {
    fn of(t: &str) -> Shape {
        let mut s = Shape { len: 0, low: 0, high: 0, digits: 0, signs: 0, joints: 0, changes: 0, said: 0, word: 0 };
        let mut last = None;
        let mut part = String::new();
        let speak = |s: &mut Shape, part: &str| {
            let n = said(part);
            (s.said, s.word) = (s.said + n, s.word.max(n));
        };
        for c in t.chars() {
            let k = sort(c);
            s.len += 1;
            match k {
                Sort::Low => s.low += 1,
                Sort::High => s.high += 1,
                Sort::Digit => s.digits += 1,
                Sort::Sign => s.signs += 1,
                Sort::Joint => s.joints += 1,
                Sort::Other => {}
            }
            if last.is_some_and(|l| l != k && k != Sort::Joint && l != Sort::Joint && (l, k) != (Sort::High, Sort::Low)) {
                s.changes += 1;
            }
            // A new part begins with every capital that follows a small letter.
            if !c.is_alphabetic() || k == Sort::High && last == Some(Sort::Low) {
                speak(&mut s, &part);
                part.clear();
            }
            if c.is_alphabetic() {
                // The last of several capitals belongs to what comes after them: `XMLParser`.
                if k == Sort::Low && last == Some(Sort::High) && part.chars().count() > 1 {
                    let first = part.pop();
                    speak(&mut s, &part);
                    part.clear();
                    part.extend(first);
                }
                part.push(c);
            }
            last = Some(k);
        }
        speak(&mut s, &part);
        s
    }
    fn letters(&self) -> usize {
        self.len - self.digits - self.signs - self.joints
    }
    /// Little in it can be read.
    fn babble(&self) -> bool {
        // By chance three or four letters can often be read, five hardly ever.
        self.said * 2 < self.letters() && (self.word < 5 || self.said * 3 < self.letters()) || self.word < 5 && self.restless(4, 0.35)
    }
    fn restless(&self, least: usize, share: f32) -> bool {
        self.changes >= least && self.changes as f32 >= share * (self.len - 1) as f32
    }
}
/// Which letters often come after each of the 26, in the languages around here.
const AFTER: [&str; 26] = [
    "bcdfghiklmnpqrstuvwxyz", // a
    "aeilorsuyb",             // b
    "aehiklorstuyzc",         // c
    "aeioruydszm",            // d
    "abcdefgilmnprstuvwxyz",  // e
    "aeiloruftg",             // f
    "aehilnorug",             // g
    "aeiouyrtnlm",            // h
    "abcdefgklmnopqrstvz",    // i
    "aeou",                   // j
    "aeilonsyru",             // k
    "aeiloudtyspmkfv",        // l
    "aeiopubmys",             // m
    "acdefgiknostuzyj",       // n
    "abcdfgiklmnoprstuvwyz",  // o
    "aehiloprstuy",           // p
    "u",                      // q
    "abcdefgiklmnorstuvyz",   // r
    "acehiklmnopqstuwyz",     // s
    "aehiorstuyzcl",          // t
    "abcdefgilmnprstvxz",     // u
    "aeiory",                 // v
    "aeinosyr",               // w
    "aceipty",                // x
    "aelmnoprstcdkw",         // y
    "aeinowyuzkd",            // z
];
/// How many letters of this can be spoken: all of them or none.
fn said(part: &str) -> usize {
    let n = part.chars().count();
    if n < 3 {
        return 0;
    }
    // Other scripts have vowels of their own.
    if !part.chars().map(fold).all(|c| c.is_ascii()) {
        return n;
    }
    let plain: Vec<char> = part.chars().map(fold).collect();
    // In a long word two others may meet: `setTimeout`, "Fußballplatz".
    let odd = plain.windows(2).filter(|w| w[0].is_ascii_lowercase() && !AFTER[w[0] as usize - 'a' as usize].contains(w[1])).count();
    if odd > n / 7 {
        return 0;
    }
    let (mut run, mut most, mut vowels) = (0, 0, 0);
    for c in plain {
        if matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y') {
            vowels += 1;
            run = 0;
        } else {
            run += 1;
            most = most.max(run);
        }
    }
    if vowels > 0 && most <= if n > 5 { 4 } else { 3 } {
        n
    } else {
        0
    }
}

fn made_up(t: &str) -> bool {
    let n = t.chars().count();
    if !(6..=LONG).contains(&n) {
        return false;
    }
    if usual(t) {
        return true;
    }
    // Words of a sentence may still have its signs on them.
    let bare = t.trim_matches(['"', '\'', '`', '«', '»', '“', '”', '„', ',', ';', '(', ')', '…']).trim_end_matches(['.', ':', '?']);
    if named(bare) || written(bare) {
        return false;
    }
    human(bare) || random(bare)
}

/// Made by a machine: many kinds of signs, and nothing to read in it.
fn random(t: &str) -> bool {
    let s = Shape::of(t);
    // A sentence in Chinese has no spaces.
    if s.letters() == 0 || (s.letters() - s.low - s.high) * 3 > s.len {
        return false;
    }
    let kinds = [s.low, s.high, s.digits, s.signs].iter().filter(|n| **n > 0).count();
    if s.len < 8 {
        return kinds >= 3 && s.letters() >= 2 && s.joints == 0 && s.restless(4, 0.5);
    }
    // The ones of Apple: `dabby3-cehTuj-rakryz`.
    let pieces: Vec<&str> = t.split('-').collect();
    if pieces.len() >= 3 && s.digits == 1 && s.high == 1 && pieces.iter().all(|p| p.len() == 6 && p.bytes().all(|b| b.is_ascii_alphanumeric())) {
        return true;
    }
    // Four words with a number stuck to one of them.
    if pieces.len() >= 4 && (1..=2).contains(&s.digits) && s.high == pieces.len() && s.signs == 0 && pieces.iter().all(|p| p.starts_with(|c: char| c.is_ascii_uppercase()) && p.len() >= 4) {
        return true;
    }
    // Sizes, numbers with units, order numbers.
    if s.digits * 5 > s.len * 3 {
        return false;
    }
    if kinds >= 3 && s.len >= 12 && s.joints == 0 && s.word < 5 && s.said * 2 < s.letters() && s.changes >= 3 {
        return true;
    }
    match kinds {
        4 => s.changes >= 4 || s.babble() && s.changes >= 3,
        3 if s.signs > 0 => s.babble() && s.restless(4, 0.25) || s.signs >= 2 && s.babble() && s.restless(3, 0.3),
        3 => s.babble() && s.restless(3, 0.25),
        2 if s.low > 0 && s.high > 0 => s.len >= 10 && s.babble() && s.restless(4, 0.25),
        // Without capitals names of machines look like this too.
        2 if s.low > 0 && s.digits > 0 => s.joints == 0 && s.babble() && s.restless(4, 0.35) && !lasting(t),
        2 if s.low > 0 && s.signs > 0 => s.len >= 10 && s.babble() && s.restless(5, 0.4),
        _ => false,
    }
}
/// `1h30m20s`
fn lasting(t: &str) -> bool {
    t.split(|c: char| c.is_ascii_digit()).filter(|p| !p.is_empty()).all(|p| matches!(p, "d" | "j" | "h" | "m" | "s" | "ms" | "min" | "sec" | "x"))
}

/// A word, a number and a sign, in the orders people think of when a page asks for all of them.
fn human(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    if c[0] == '#' {
        return false;
    }
    let word = c.iter().take_while(|c| c.is_alphabetic()).count();
    let rest = &c[word..];
    let digits = |r: &[char]| r.iter().take_while(|c| c.is_ascii_digit()).count();
    let end = |r: &[char]| {
        (1..=3).contains(&r.len())
            && r.iter().all(|c| matches!(c, '!' | '@' | '#' | '$' | '*' | '&' | '+' | '=' | '?' | '-' | '_' | '.'))
            && r.iter().any(|c| matches!(c, '!' | '@' | '#' | '$' | '*' | '&'))
    };
    let capital = c[0].is_uppercase() && c[1..word.max(1)].iter().any(|c| c.is_lowercase());
    if word >= 3 {
        let n = digits(rest);
        // "Word2024!"
        if n >= 1 && word + n >= 5 && end(&rest[n..]) && (capital || n >= 2 && c[..word].iter().any(|c| c.is_lowercase())) {
            return true;
        }
        // "Word!2024", and one more sign perhaps.
        if let Some(sign) = rest.first().filter(|c| matches!(c, '!' | '@' | '$' | '&' | '*' | '#')) {
            let n = digits(&rest[1..]);
            let last = &rest[1 + n..];
            let sure = capital && !matches!(sign, '#') || matches!(sign, '!' | '@') || !last.is_empty();
            if n >= 2 && sure && c[..word].iter().any(|c| c.is_lowercase()) && (last.is_empty() || end(last)) {
                return true;
            }
        }
        // "word1987", "Word123"
        if n == rest.len() && word >= 4 && (3..=8).contains(&n) && c[..word].iter().any(|c| c.is_lowercase()) {
            let number: String = rest.iter().collect();
            let born = n == 4 && (1940..=2012).contains(&number.parse::<u32>().unwrap_or(0));
            return born || "0123456789".contains(&number) && number.starts_with(['0', '1']) || number == "321";
        }
    }
    // "75Word!"
    let n = digits(&c);
    if n >= 2 {
        let word = c[n..].iter().take_while(|c| c.is_alphabetic()).count();
        return word >= 3 && c[n].is_uppercase() && c[n + 1..n + word].iter().any(|c| c.is_lowercase()) && end(&c[n + word..]);
    }
    false
}

/// The words everybody takes, with signs in place of letters or something behind them.
fn usual(t: &str) -> bool {
    const WORDS: [&str; 43] = [
        "password",
        "passwort",
        "motdepasse",
        "contrasena",
        "contrasinal",
        "senha",
        "parola",
        "haslo",
        "пароль",
        "azerty",
        "qwerty",
        "qwertz",
        "azertyuiop",
        "qwertyuiop",
        "admin",
        "administrator",
        "welcome",
        "bienvenue",
        "willkommen",
        "bienvenido",
        "benvenuto",
        "letmein",
        "iloveyou",
        "jetaime",
        "tequiero",
        "secret",
        "soleil",
        "doudou",
        "loulou",
        "chouchou",
        "princess",
        "princesse",
        "sunshine",
        "dragon",
        "monkey",
        "football",
        "baseball",
        "superman",
        "batman",
        "pokemon",
        "changeme",
        "shadow",
        "login",
    ];
    let c: Vec<char> = t.chars().collect();
    if c.len() > 24 {
        return false;
    }
    let plain = |c: char| match c {
        '@' | '4' => 'a',
        '3' => 'e',
        '1' | '!' => 'i',
        '0' => 'o',
        '$' | '5' => 's',
        '7' => 't',
        c => fold(c),
    };
    WORDS.iter().any(|w| {
        let n = w.chars().count();
        if c.len() < n || !w.chars().zip(&c).all(|(w, c)| plain(*c) == w) {
            return false;
        }
        let (word, rest) = c.split_at(n);
        let swapped = word.iter().any(|c| !c.is_alphabetic());
        let digits = rest.iter().filter(|c| c.is_ascii_digit()).count();
        let tail = rest.len() <= 8 && rest.iter().all(|c| c.is_ascii_digit() || matches!(c, '!' | '@' | '#' | '$' | '%' | '*' | '&' | '+' | '?' | '.' | '-' | '_'));
        tail && (swapped || digits > 0)
    })
}

/// Names and numbers of all kinds that have signs and digits in them for good reasons.
fn named(t: &str) -> bool {
    let low = t.to_lowercase();
    let b = t.as_bytes();
    let hex = |s: &str| s.bytes().all(|c| c.is_ascii_hexdigit());
    // An address, also one without `https`, a mail address, a path.
    if t.contains("://") || ["www.", "mailto:", "tel:", "data:", "urn:", "sha1-", "sha256", "sha384", "sha512", "md5:", "0x", "&#", "hsl", "rgb"].iter().any(|p| low.starts_with(p)) {
        return true;
    }
    if t.starts_with(['/', '\\', '~', '.']) && t.len() > 1 && (b[1].is_ascii_alphanumeric() || matches!(b[1], b'/' | b'\\' | b'.')) || b.len() > 2 && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        return true;
    }
    // `#summer2024`, `@anna_42`, and with the number of somebody behind it.
    if let Some(tag) = t.strip_prefix(['#', '@']) {
        if t.starts_with('#') && matches!(tag.len(), 3 | 6 | 8) && hex(tag) || tag.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '#')) && !random(tag) {
            return true;
        }
    }
    let host = |h: &str| {
        let h = h.split(['/', '?', '#', ':']).next().unwrap_or(h);
        let end = h.rsplit('.').next().unwrap_or("");
        h.contains('.') && !h.contains("..") && (2..=12).contains(&end.len()) && end.bytes().all(|c| c.is_ascii_lowercase()) && h.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    if host(t) {
        return true;
    }
    if let Some((who, at)) = t.rsplit_once('@') {
        let version = at.trim_start_matches(['v', '^', '~']);
        let numbered = version.contains('.') && version.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-') || c.is_ascii_lowercase());
        // `root@server` too, but not `P@ssword`.
        let plain = who.chars().all(|c| c.is_ascii_lowercase() || matches!(c, '-' | '_' | '.'))
            && at.starts_with(|c: char| c.is_ascii_lowercase())
            && at.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.' | '/'));
        if host(at) || numbered || plain {
            return true;
        }
    }
    // The name of a file.
    const ENDS: [&str; 62] = [
        "7z", "avi", "bat", "bin", "bmp", "c", "cfg", "cpp", "cs", "css", "csv", "db", "dll", "doc", "docx", "eps", "epub", "exe", "flac", "gif", "go", "gz", "h", "heic", "htm", "html", "ico", "ics",
        "ini", "iso", "jar", "java", "jpeg", "jpg", "js", "json", "jsx", "kt", "log", "m4a", "md", "mkv", "mov", "mp3", "mp4", "msi", "odt", "pdf", "png", "pptx", "psd", "py", "rar", "rs", "svg",
        "toml", "ts", "tsx", "txt", "wav", "xlsx", "zip",
    ];
    if low.rsplit_once('.').is_some_and(|(n, e)| !n.is_empty() && ENDS.contains(&e.split([':', '#', '(']).next().unwrap_or(e))) {
        return true;
    }
    // Sums, numbers of commits, UUIDs: digits up to F in groups.
    let groups: Vec<&str> = t.trim_matches(['{', '}']).split(['-', ':']).collect();
    if groups.iter().all(|g| !g.is_empty() && hex(g)) && (low == t || t.to_uppercase() == t) {
        return true;
    }
    // Something with parts of which the last are such sums.
    let last = t.rsplit(['-', '_', '@', ':', '/']).next().unwrap_or(t);
    if last.len() >= 7 && last.len() < t.len() && hex(last) && last == last.to_lowercase() && !t.contains(|c: char| sort(c) == Sort::Sign && c != '@') {
        return true;
    }
    // A version: `v1.2.3-beta.4+build5`.
    let v = t.strip_prefix(['v', 'V']).unwrap_or(t);
    let numbers = v.split(['-', '+']).next().unwrap_or(v);
    if numbers.contains('.') && numbers.split('.').all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) && v.starts_with(|c: char| c.is_ascii_digit()) {
        return true;
    }
    // Capitals and digits only: orders, parcels, accounts at a bank, things in a shop.
    !t.contains(|c: char| c.is_lowercase()) && t.chars().all(|c| matches!(sort(c), Sort::High | Sort::Digit | Sort::Joint) || matches!(c, '°' | '#'))
        // Prices and shares.
        || t.chars().any(|c| matches!(c, '€' | '£' | '¥' | '°')) && t.contains(|c: char| c.is_ascii_digit())
}

/// Written for a machine, or by somebody who talks to one.
fn written(t: &str) -> bool {
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    // `$home`, `%temp%`, `--with=this`, `?page=2&sort=asc`, `!important`
    if let Some(name) = t.strip_prefix('$') {
        let name = name.trim_start_matches(['{', '(']).trim_end_matches(['}', ')', ';']);
        if name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-' | '>' | '[' | ']')) && !random(name) {
            return true;
        }
    }
    if t.len() > 2 && t.starts_with('%') && t.ends_with('%')
        || t.starts_with("--")
        || t.starts_with("&") && t.ends_with(';')
        || t.starts_with('<')
        || t.starts_with('^') && (t.ends_with('$') || t.contains(['[', '(', '\\']))
        || t.starts_with("*.")
        || t.starts_with("${")
    {
        return true;
    }
    if t.starts_with(['?', '&']) && t.contains('=') {
        return true;
    }
    // Keys that are pressed together, and other sums of words.
    let sum: Vec<&str> = t.split('+').collect();
    if sum.len() > 1 && sum.iter().all(|w| word(w) && (Shape::of(w).said > 0 || w.len() <= 4)) {
        return true;
    }
    // Something is called by its name, whatever it is given, and one of several: `Mon|Tue|Wed`.
    if let Some((before, _)) = t.split_once('(') {
        let name = before.trim_end_matches('!').rsplit(['.', ':', '(', '&']).next().unwrap_or(before);
        if word(name) && Shape::of(name).said * 2 > name.len() {
            return true;
        }
    }
    let several: Vec<&str> = t.split('|').collect();
    if several.len() > 2 && several.iter().all(|w| word(w) && w.len() <= 12 && !random(w)) {
        return true;
    }
    // One word is or gets another.
    const SIGNS: [&str; 24] = ["->", "=>", "::", "==", "!=", "<=", ">=", "+=", "-=", "*=", "&&", "||", "();", "()", ");", "</", "/>", "{}", "[]", "{{", "}}", "${", "?.", "<-"];
    let readable = || {
        let s = Shape::of(t);
        !s.babble() || s.letters() <= 6 && s.digits <= 3
    };
    if SIGNS.iter().any(|s| t.contains(s)) && readable() {
        return true;
    }
    if let Some((name, _)) = t.split_once(['=', ':']) {
        let name = name.trim_end_matches(['?', '!']).trim_start_matches(['{', '"']).trim_end_matches('"');
        if word(name) && !name.starts_with(|c: char| c.is_ascii_digit()) && (Shape::of(name).said * 2 > name.len() || name.len() <= 3 && name.bytes().all(|c| c.is_ascii_lowercase())) {
            return true;
        }
    }
    // What is opened after a word is closed again: `list[2]`, `f(x,1)`, `Vec<u8>`, `#[test]`.
    let pair = |open: char, shut: char| {
        let from = t.find(open)?;
        let before = &t[..from];
        let head = before.trim_start_matches(['#', '!', '@', '&', '*', '.']).chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '-' | '>'));
        (head && t[from..].contains(shut) && !random_word(before)).then_some(())
    };
    ([('(', ')'), ('[', ']'), ('<', '>'), ('{', '}')].iter().any(|(a, b)| pair(*a, *b).is_some())) && readable()
        // Text of a page: `caf%C3%A9`, and patterns: `\d+`.
        || t.contains("\\") && (t.contains("\\d") || t.contains("\\w") || t.contains("\\s") || t.contains("\\n") || t.contains("\\.") || readable())
        || t.match_indices('%').filter(|(i, _)| t.get(i + 1..i + 3).is_some_and(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))).count() >= 2
}
fn random_word(t: &str) -> bool {
    let s = Shape::of(t);
    s.len >= 5 && s.babble() && s.changes >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    // Both lists were made up for this test. Nobody has ever used any of these, let us hope.
    // The keys are made up, and cut in two here: whoever looks for lost keys in the code would take them for real ones.
    const SECRETS: &str = concat!(
        r##"
        xK9#mP2$vL qT7!wZ4&nB Gh5^tR8*yU aB3$dE6%fG 7fK!q2Lp@9Xz R#8vNq2!sWd4 pL0*kJ9&hG8^ zX3@cV5#bN7! Yh6%Tg5$Rf4# 9Qw!8Er@7Ty#
        kR7mXq2LpVz9 hT4nWb8JcFs3 Vq9ZtL3xKw7R m4Xp8Rk2Tz6W 3nFhK7vQx9Ld W8sJ2qNz5YbG tB6yHn3McR8k xZ7pQ4vLk9Tm Jd5rGw2Xs8Nf 6cVbN9mKq3Hs
        Zq8vK2mX4pL7nR9t bW3xT6yF1hJ5kM8s 4GtR7nLq9ZxV2bKw Hs2dPf6mYc8XvT3q uN5kWz8rJ4bQ7xLg 9vMf3XtK6pRw2HsD cL7yBn4ZqG8jVx5T rK2hWm9TsF6dNp3X
        a8f3k2m9x7q4 q7w2z9x4c6v1 k3j8h5g2t9r4 z4x7n2v9b6m3w8 p9k4t7r2w6h3 x2q8v5z1n7k4j6 h6t9w3m8q2z5 v7n4k9x3r8p2t5
        kJqWxZrTbN QzXvKtRwLpMn hGfWqXzTkVbR wRtZkPqXvNbM TzKqWxNvRbLp
        dabby3-cehTuj-rakryz hukgyz-9dYtxe-boqrib Wotfe7-pyxnoz-murhys qivsyx-romdeK-7bycta fyzgot-Bexmu4-pawrih
        Halves-Trio7-Shortage-Unlaced Copper-Violet-Tunnel9-Maple River4-Candle-Orbit-Falcon Planet-Muffin-Cobalt3-Ladder
        }k7R;m2Q,x9Z ]Wq4=Tn8~Lb2 s9(Kd4)Xw7_Pz {Vb3}nM6|qR8+ <hJ5>tY7:gF2x 8Lp?Rk4/Xn2.Wq +Zt6-Kv9*Bm3
        nQ2.vX7-kL9_wR4 T5h_K8z-R2x.Q7n aZ4-bY8-cX2-dW6-qK9 Mx9_qR4.zT7
        FqTz!kWp#LxR rB@vN$zKq%Xt gH&jK*lZxQ!v Wq#Zx!Kv$Rt mXq!zRt#kLw pNz@qWx$vTk
        Word2024! Marie75! Soleil13! Printemps2023! Summer2024! Hiver2022* Chocolat12$ Bordeaux33! Thomas2005! Camille94@ Maison123! Voiture2021#
        Welcome1! Bienvenue2024 Password1 Password123 P@ssw0rd P@ssword1 p4ssw0rd Passw0rd! Pa$$w0rd M0tdepasse Motdepasse1! motdepasse123 Azerty123 azerty123! azerty1234 Azertyuiop1
        qwerty123 Qwerty2024! qwertz123 admin123 Admin2024! admin1234! @dmin123 Adm1n2024 changeme1 ChangeMe123! letmein1 letmein123! iloveyou2 Il0veyou jetaime1 Doudou2010 loulou13 chouchou7
        princess1 Dragon123 monkey12 sunshine99 superman1 Batman01! Pokemon25 s3cret s3cr3t! Secret123 Passwort1 passwort123 Willkommen1! Senha123 senha1234 Contrasena1 Haslo123! пароль123 Пароль2024!
        soleil@123 Jean!75 Marie@1987 Paris$2024 Lucas!2010 Chaton&12! Bretagne@29 Julie#92! Voyage*2023 Fraise!42! sophie!1990 tennis@2023
        marie1987 nicolas1992 Sandrine1975 pierre123 chaton123 Kevin1234 bonjour123 toto123 famille1234 julien1980 Vacances1999 laura2001
        75Marie! 13Marseille! 2023Noel! 69Lyon$ 1987Sophie! 44Nantes*
        MonChat&2Chiens Tr0ub4dor&3 L3sP0mmes! J3suisL@ M0nChi3n! C@f3Cr3me9 B0nj0ur!75 Ch@tNoir13 V3loBl3u$ Il0ve$Paris75 F1ls&F1lle Gr@ndMere60
        Myp@ssIsG00d H3lloW0rld! N0tAn0ther1! 2Beurr3&Sel! K1tesurf@56
        DB_PASSWORD=xK9mP2vLq8 password=hunter2024 mdp:Chaton2024 PGPASSWORD=t7Rq2Zk9 API_TOKEN=8fkq2x9vz4m7 "secret=Wq4Tn8Lb2Zx"
        sk"##,
        r##"-abc123DEF456ghi789JKL012mno sk"##,
        r##"-proj-Zx8Kq2mVt7Rw4Ln9Bs3Hd6Yf sk"##,
        r##"-ant-api03-Qw7Er2Ty9Ui4Op6As3Df sk"##,
        r##"_live_4eC39HqLyjWDarjtT1zdp7dc sk"##,
        r##"_test_9aB8cD7eF6gH5iJ4kL3m
        gh"##,
        r##"p_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8 gi"##,
        r##"thub_pat_11ABCDE0Y0aBcDeFgHiJkL_mNoPqRsTuVwXyZ0123456789 gl"##,
        r##"pat-x7Kq2mVt9Rw4Ln8Bs3Hd AK"##,
        r##"IAQ7X2M9K4T6R8W3ZN AS"##,
        r##"IAZ8K3V7N2Q5T9X4LB
        xo"##,
        r##"xb-123456789012-abcdefGHIJKL xo"##,
        r##"xp-9876543210-zyxwvuTSRQ AI"##,
        r##"zaSyB7x9K2mQ4vR6tW8yZ1cF3hJ5lN7pS0uXd np"##,
        r##"m_x7Kq2mVt9Rw4Ln8Bs3Hd6Yf1Gz5Jc0Pa hf"##,
        r##"_QwErTyUiOpAsDfGhJkLz12345 gs"##,
        r##"k_7Hk2Lm9Qx4Rt8Wv3Zb6Nc1Yd5Fg0Js
        eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk SG"##,
        r##".x7Kq2mVt9Rw4Ln8Bs3Hd6Y.f1Gz5Jc0Pa7Xq2Km9Vt4Rw8Ln3Bs6Hd1Yf5Gz0Jc GO"##,
        r##"CSPX-x7Kq2mVt9Rw4Ln8Bs3Hd6Yf1
        postgres://anna:tulipe@db.example.org/shop https://bob:Xk29vq@files.example.com/a mysql://root:toor@localhost:3306 redis://:geheim99@10.0.0.4:6379 mongodb+srv://app:kd83jS@cluster0.example.net
        4mZq8RkT2vXn7LpW5sJd9HbF3cYg6TtK wJalrXUtnFEMI/K7MDENG/bPxRfiCYzEXAMPLEKEY x7Kq2mVt9Rw4Ln8Bs3Hd6Yf1Gz5Jc0Pa7Xq2Km9Vt4Rw8Ln3== Zk3vQ9xT+m7Rw/2LpN8sKd4Hb6Yf1Gj5==
        Qf7zK2 v9X!k2 R4t#Zp mK8wQ3 Zebra7! Lune42! chien!22 Rk9$2vTq Wd4&Zx8n t6Yh!m3Q
    "##
    );
    const HARMLESS: &str = r##"
        bonjour Bonjour, merci! Merci!!! maison Haus Straßenbahn Rechtsschutzversicherungsgesellschaften anticonstitutionnellement aujourd'hui C'est-à-dire peut-être J'arrive! d'accord? Pfff!!! Hmmm... wow!!! naïve Zażółć książka привет Здравствуйте 你好世界 こんにちは 안녕하세요 مرحبا
        Jean-Pierre Müller-Lüdenscheidt O'Brien McDonald MacGregor Dvořák São-Paulo Saint-Étienne-du-Rouvray Aix-en-Provence
        JavaScript TypeScript PowerPoint YouTube GitHub iPhone iPhone15 iPhone15Pro MacBookPro16 Windows11 Windows10 Office365 PlayStation5 Xbox360 GeForceRTX4070Ti RTX4090 Ryzen7 i7-13700K WH-1000XM5 Pixel9Pro GalaxyS24 ThinkPadX1 DDR5-6000CL30 USB-C HDMI2.1 Wi-Fi6E Bluetooth5.3 LaTeX macOS iOS18 Ubuntu24.04 ubuntu2204 windows98 python3 utf8 UTF-8 ISO-8859-1 iso27001 h264 mp3 x86_64 win10x64 k8s i18n covid19 Covid-19 G20 CO2 H2SO4 C6H12O6 vitamineB12 B2B R2-D2 C-3PO S01E05 S02E10-1080p boeing747 error404 Airbus320 room404
        fooBar_2() a->b x+=1 a==b arr[0] items[i+1] foo.bar(baz) foo::bar Vec<u8> HashMap<String,u64> Option<Box<T>> fn() getElementById XMLHttpRequest NSURLConnection snake_case_name SCREAMING_CASE_3 kebab-case-name camelCase2 my_variable_2 user_id_42 std::io::Result<()> #[serde(default)] #include<stdio.h> {{user.name}} ${HOME} $HOME $env:PATH %APPDATA% $userName2 --release --jobs=8 -O2 !important margin:0 color:red; display:flex <div> </span> <br/> &nbsp; () => \d{3} ^[a-z]+$ [A-Za-z0-9]+ *.txt null!=x i<10 a&&b x?.y T[] self.0 e.target.value obj['key'] console.log("hi") print(f"{x}") np.zeros((3,4)) useState(false) @Override @types/node react@18.2.0 lodash@^4.17.21 serde=1.0 torch==2.1.0 numpy>=1.24 gpt-4o-mini claude-opus-4-5 llama-3.1-70b x86_64-pc-windows-msvc sk-learn-pipeline-helper npm_config_registry sk-button-primary-large-hover Ctrl+C Ctrl+Shift+F5 Alt+F4 Win+V C++ C++20 C# F# .NET9 Node.js
        https://example.org/a/b?c=1 http://localhost:3000 www.example.org example.org example.org/Xk3vQ9 bit.ly/3xYzAb9 docs.rs/serde/1.0 files.example.com:8080 https://youtu.be/dQw4w9WgXcQ?t=42 ?page=2&sort=asc utm_source=mail&utm_medium=link id=42 v=dQw4w9WgXcQ caf%C3%A9%20noir
        anna@example.org jean.dupont+shop@mail.example.com A.B99@EXAMPLE.ORG root@server1 git@github.com:anna/shop.git mailto:bob@example.org @anna_42 @Anna.B @user123 #summer2024 #Paris2024 #42 anna_b42 max.power99 darkwolf_77 player-one xX_Sniper_Xx
        C:\Users\anna\Desktop D:/Fotos/2024 \\nas\share /usr/local/bin ~/.config/app ../src/main.rs ./build.sh src/main.rs crates/core/src/lib.rs:42 IMG_20240512_143022.jpg Xk3vQ9.png Rapport2024.pdf facture-2024-03.docx Backup_2024-01-01.zip setup.exe DSC00421.JPG photo(1).png report_v2_final.xlsx index.html Cargo.toml package-lock.json
        +33612345678 06.12.34.56.78 06-12-34-56-78 0612345678 (555)123-4567 +1-202-555-0143 2024-05-12 12/05/2024 12.05.2024 2024-05-12T14:30:00Z 14:30 14h30 1h30m20s 13:00-15:30 12,50€ 1.299,00€ $1,299.00 £45 100% 25%OFF! 3x4=12 1920x1080 3840x2160@120Hz 5GHz 16GB 100Mbit/s 500mAh 2.4GHz -12°C 48°51'24"N 48.8566,2.3522 3.14159 1e-5 1/2 n°42
        FR7630006000011234567890189 DE89370400440532013000 GB29NWBK60161331926819 4111111111111111 482913 1Z999AA10123456784 RB123456789CN LX2938475610DE CMD-2024-00123 FR-20394-X INV-2024-0042 BE0123456789 AB-123-CD 978-3-16-148410-0 75001 SW1A1AA ABCD-1234 A1B2-C3D4-E5F6 ISBN9783161484100 EUR/USD AF1234 TGV6607
        550e8400-e29b-41d4-a716-446655440000 {550E8400-E29B-41D4-A716-446655440000} d670460b4b4aece5915caf5c68d12f560a9fe3e4 db541bd8 270c2fd6f2833978 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 sha256:9f86d081884c7d659a2feaa0c55ad015 00:1A:2B:3C:4D:5E fe80::1ff:fe23:4567:890a 192.168.1.42 192.168.1.42:8080 10.0.0.0/8 0xDEADBEEF 0x7ffe3a2b t3-1bbe2f1a-270c2fd6f2833978 build-4f3a9c1e
        #2f7cf6 #FFF #2f7cf6cc rgb(47,124,246) rgba(0,0,0,.5) hsl(210,50%,40%) v1.2.3 1.2.3 0.1.0-beta.2 v2.0.0-rc.1+build.5 10.0.26300 24H2 KB5034123
        Noël2024 noel2024 Paris2024 Euro2016 Printemps2025 été2024 Master2 Licence3 Terminale2 Chapitre12 Seite42 Page12 page42 Table5 Gate7 Salle204 Bus42 Lot12B AT&T R&B Rock&Roll Q&A Tom&Jerry H&M B&B 50/50 24/7 A/B e-mail E-Mail-Adresse t-shirt ;-) :-) :smile: \o/ <3 (2024) [1] «oui» "test" 'abc' l'été2024 s'il-vous-plaît Peugeot308 Canal+ Disney+ Yahoo! Quoi?! Attention: P.S. z.B. etc. M.Dupont Dr.Martin
    "##;
    fn words(list: &str) -> Vec<&str> {
        list.split_whitespace().collect()
    }
    /// Which ones it is wrong about, and how many of a hundred that is.
    fn wrong(list: &str, secret: bool) -> (Vec<&str>, f32) {
        let all = words(list);
        let bad: Vec<&str> = all.iter().copied().filter(|t| find(t).is_some() != secret).collect();
        let share = bad.len() as f32 * 100.0 / all.len() as f32;
        println!("{} of {}: {share:.1} % {bad:?}", bad.len(), all.len());
        (bad, share)
    }

    #[test]
    fn passwords_are_noticed() {
        assert!(words(SECRETS).len() >= 150);
        assert!(wrong(SECRETS, true).1 <= 4.0);
    }
    #[test]
    fn what_is_harmless_stays_readable() {
        assert!(words(HARMLESS).len() >= 150);
        assert!(wrong(HARMLESS, false).1 <= 1.0);
    }
    /// Password managers know no list. These come from a small wheel of numbers, the same ones every time.
    #[test]
    fn made_up_ones_are_noticed_whatever_is_in_them() {
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % n
        };
        let letters = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let mut worst = vec![];
        for (name, signs, len, most) in [
            ("signs", "0123456789!@#$%^&*", 16, 2.0),
            ("signs", "0123456789!@#$%^&*", 12, 5.0),
            ("digits", "0123456789", 20, 3.5),
            ("digits", "0123456789", 12, 14.0),
            ("all", "0123456789!\"#$%&'()*+,-./:;<=>?@[]^_`{|}~", 16, 8.5),
        ] {
            let from: Vec<char> = letters.chars().chain(signs.chars()).collect();
            let missed: Vec<String> = (0..4000).map(|_| (0..len).map(|_| from[next(from.len())]).collect::<String>()).filter(|t| find(t).is_none()).collect();
            let share = missed.len() as f32 / 40.0;
            println!("{name} {len}: {share:.1} % missed, {:?}", &missed[..missed.len().min(12)]);
            worst.extend((share > most).then_some((name, len, share)));
        }
        assert!(worst.is_empty(), "{worst:?}");
    }
    /// Words nobody chose for this: every one in what this program says in nine languages, and in its own code.
    #[test]
    fn words_of_all_kinds_stay_readable() {
        let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<_> = std::fs::read_dir(own.join("lang")).unwrap().flatten().map(|f| f.path()).collect();
        files.extend(["date.rs", "ics.rs", "theme.rs", "music.rs", "config.rs", "mail.rs", "search.rs"].map(|f| own.join(f)));
        let (mut all, mut bad) = (std::collections::BTreeSet::new(), vec![]);
        for f in files {
            all.extend(std::fs::read_to_string(f).unwrap().split_whitespace().map(str::to_string));
        }
        bad.extend(all.iter().filter(|t| find(t).is_some()));
        println!("{} of {}: {bad:?}", bad.len(), all.len());
        assert!(all.len() > 10_000 && bad.len() * 1000 < all.len());
    }
    #[test]
    fn a_text_is_no_password() {
        for t in ["", " ", "Bonjour, voici le code: 482913", "Rendez-vous à 13:00", "let x = a[0] + b;", "The boat leaves at 9", "x K 9 # m P 2"] {
            assert_eq!(find(t), None, "{t}");
        }
        assert_eq!(find(&"xK9#mP2$".repeat(2000)), None);
    }
    #[test]
    fn only_the_secret_part_is_covered() {
        let seen = |t: &str| find(t).map(|s| masked(t, &s)).unwrap_or_default();
        assert_eq!(seen("postgres://anna:tulipe99@db.example.org/shop"), format!("postgres://anna:tu{DOTS}@db.example.org/shop"));
        assert_eq!(seen("DB_PASSWORD=xK9mP2vLq8"), format!("DB_PASSWORD=xK{DOTS}"));
        assert_eq!(seen("export KEY=ghp_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8 # mine"), format!("export KEY=ghp{DOTS} # mine"));
        assert_eq!(
            seen("-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1r\nZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----\n"),
            format!("-----BEGIN OPENSSH PRIVATE KEY-----\nb3B{DOTS}\n-----END OPENSSH PRIVATE KEY-----\n")
        );
        // Not even the end of it is needed.
        assert!(!seen("-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA").contains("MIIE"));
        assert_eq!(find("postgres://anna@db.example.org/shop"), None);
        assert_eq!(find("https://example.org/a:b@c"), None);
        assert_eq!(find("postgres://anna:$PASSWORD@db"), None);
    }
    #[test]
    fn dots_do_not_tell_how_long_it_is() {
        let seen = |t: &str| masked(t, &whole(t));
        assert_eq!(seen("  xK9#mP2$vL\n"), format!("  xK{DOTS}\n"));
        assert_eq!(seen("xK9#mP2$vLq8Zt"), format!("xK9{DOTS}"));
        assert_eq!(seen(&"xK9#".repeat(30)), format!("xK9{DOTS}"));
        assert_eq!(seen("abc"), DOTS);
        assert_eq!(seen("ab cdefghijk lmn"), format!("ab{DOTS}"));
        assert_eq!(seen("été2024à"), format!("ét{DOTS}"));
    }
    #[test]
    fn nothing_makes_it_stumble() {
        for t in [
            "é://é:é@é",
            "://:@",
            "eyJ",
            "eyJ..",
            "-----BEGIN PRIVATE KEY-----",
            "-----BEGIN PRIVATE KEY-----é",
            "sk-é",
            "%é",
            "%%%",
            "$",
            "${",
            "#",
            "@",
            "a@",
            "@a@",
            "é=",
            "=é",
            "((((((",
            "]]]]]]",
            "😀😀😀😀😀😀",
            "é%C3%é",
            "\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}",
        ] {
            for t in [t.to_string(), t.repeat(3), format!("aB3${t}"), format!("{t}xK9#mP2$vL")] {
                if let Some(s) = find(&t) {
                    masked(&t, &s);
                }
            }
        }
    }
}
