//! Finds one-time codes in notifications and mails. Runs on this PC only.
//!
//! A wrong code is worse than none. So a number is only taken when the text says that it is a code: in the same sentence, or in the
//! line above a line that holds nothing else. Words like "login" or "connexion" alone say nothing about a number.

// The words below are small letters without accents. A trailing space means the whole word, otherwise its beginning.

/// They name a code.
const NAMES: &[&str] =
    &["code ", "otp ", "passcode ", "kod ", "kodu ", "kodem ", "codigo ", "codice ", "pin ", "tan ", "mtan ", "einmalpasswort ", "einmalkennwort ", "jednorazowe ", "monouso ", "smskod "];
/// These do it in pairs: "one-time password", "à usage unique".
const PAIRS: &[(&str, &str)] = &[("time ", "password "), ("usage ", "unique "), ("solo ", "uso "), ("haslo ", "sms ")];
/// "Sicherheitscode" is a code to sign in with, "Gutscheincode" and "Barcode" are not.
const GERMAN: &[&str] = &["bestatigung", "sicherheit", "verifi", "einmal", "anmelde", "login", "zugang", "zugriff", "pruf", "auth", "freischalt"];
/// Around the name, they make it a code for something else.
const NOT_LOGIN: &[&str] = &[
    "promo",
    "postal",
    "postcode",
    "pocztow",
    "zip ",
    "review",
    "route ",
    "barre",
    "bar ",
    "qr ",
    "source",
    "rabat",
    "coupon",
    "reduc",
    "remise",
    "discount",
    "parrain",
    "referral",
    "polecaj",
    "invit",
    "cadeau",
    "gift",
    "gutschein",
    "voucher",
    "client",
    "customer",
    "klient",
    "agence",
    "banque",
    "guichet",
    "bic ",
    "swift",
    "iban",
    "naf ",
    "ape ",
    "insee",
    "article",
    "produ",
    "suivi",
    "track",
    "sledz",
    "retrait",
    "pickup",
    "odbior",
    "erreur",
    "error",
    "blad",
    "bled",
    "status",
    "exit ",
    "country",
    "area ",
    "dress ",
    "conduct",
    "conduite",
    "civil",
    "penal",
    "travail",
    "descuento",
    "sconto",
    "kreskow",
    "avantage",
    "fidelit",
    "loyalty",
    "booking",
    "reserv",
    "rezerw",
    "buchung",
    "couleur",
    "color ",
    "colour",
    "studio ",
    "wifi ",
    "wi ",
    "door ",
    "porte ",
];
/// They speak of signing in.
const LOGIN: &[&str] = &[
    "verif",
    "weryfik",
    "zweryfik",
    "connexion",
    "connect",
    "conecta",
    "login",
    "log ",
    "logging",
    "logowani",
    "zalog",
    "sign ",
    "signing",
    "secur",
    "segur",
    "sicher",
    "sicur",
    "bezpiecz",
    "usage ",
    "time ",
    "jednoraz",
    "auth",
    "autent",
    "autoryz",
    "uwierzyteln",
    "identi",
    "2fa ",
    "mfa ",
    "acces",
    "acced",
    "anmeld",
    "sesion",
    "bestatig",
];
/// May stand between the name and the code without a colon.
const DETAILS: &[&str] = &[
    "de ",
    "d ",
    "du ",
    "la ",
    "a ",
    "of ",
    "di ",
    "do ",
    "confirm",
    "conferma",
    "potwierdz",
    "valida",
    "activ",
    "aktyw",
    "temp",
    "unique ",
    "unico ",
    "uso ",
    "un ",
    "solo ",
    "sms ",
    "pin ",
    "otp ",
    "suivant ",
    "following ",
    "inicio ",
];
const IS: &[&str] = &["is ", "est ", "to ", "es ", "e ", "ist ", "lautet ", "jest ", "wynosi ", "brzmi "];
/// They name other numbers.
const OTHER: &[&str] = &[
    "command", "order", "pedido", "ordine ", "bestell", "zamowien", "numer", "number", "nr ", "no ", "n ", "ref ", "refer", "ticket", "zgloszen", "factur", "invoice", "faktur", "fattura", "rechnung",
    "tel ", "phone", "telef", "appel ", "call ", "infolini", "siret", "siren", "tva ", "vat ", "nip ", "regon", "montant", "amount", "importe", "total", "kwot", "prix", "price", "cena ", "dossier",
    "contrat", "contract", "colis ", "parcel", "paczk", "package", "suivi", "track", "sledz", "adres", "address", "rue ", "street", "ul ", "salle ", "room ", "client", "customer", "klient", "iban",
    "postal",
];
/// "Your code to verify your phone number is…" is about the code all the same.
const CHECKS: &[&str] = &["verif", "confirm", "valider", "weryf", "zweryf", "potwierdz"];
const ENDS: &[&str] = &["expir", "wygas", "scad", "caduc", "ablauf", "ending ", "terminant ", "terminado ", "konczac"];
const LASTS: &[&str] = &["expir", "valid", "valab", "minut", "wazn", "wygas", "gultig", "scad", "caduc"];
/// "Never share this code": the next line is not that code.
const DENIED: &[&str] = &["jamais ", "never ", "not ", "didn ", "don ", "pas ", "personne ", "anyone ", "nie ", "nigdy ", "nunca ", "no ", "non ", "nicht ", "kein", "expir", "wygas"];
/// "A code was sent": it is in another message.
const SENT: &[&str] = &["envoye", "sent ", "wysla", "enviad", "inviat", "gesendet "];
const PROMO: &[&str] =
    &["promo", "coupon", "remise", "reduction", "discount", "rabat", "znizk", "descuento", "sconto", "gutschein", "soldes ", "offert", "voucher", "panier ", "booking", "reserv", "rezerw", "flight"];
const TYPE: &[&str] = &["use ", "enter ", "type ", "utilise", "saisi", "entre", "wpisz ", "uzyj ", "podaj ", "usa ", "utiliza ", "introduc", "ingres", "inserisci ", "verwende", "nutze", "gib "];
const THIS: &[&str] = &["this ", "ceci ", "cela ", "to ", "esto ", "questo ", "dies"];
const FOR: &[&str] = &["to ", "pour ", "aby ", "zeby ", "para ", "per ", "um ", "as ", "comme ", "jako ", "como ", "come ", "als "];
const GO_ON: &[&str] = &["continu", "kontynu", "fortfahr", "weiter"];
const MONEY: &[&str] = &["zl ", "eur ", "euro ", "euros ", "usd ", "pln ", "chf ", "gbp "];

/// What stands for a link or an address in the cleaned text.
const LINK: char = '·';

fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'ą' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'ę' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ç' | 'ć' => 'c',
        'ñ' | 'ń' => 'n',
        'ł' => 'l',
        'ś' => 's',
        'ż' | 'ź' => 'z',
        c => c,
    }
}

/// Without what cannot be seen, and without links and addresses: a code inside those is not one to type.
fn clean(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    let mut from = 0;
    for c in text.chars().chain(['\n']) {
        match c {
            // Soft hyphens, accents of their own, and characters without a width.
            '\u{ad}' | '\u{300}'..='\u{36f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' => {}
            '\u{2010}' | '\u{2011}' => out.push('-'),
            c if c.is_whitespace() => {
                let word = &out[from..];
                let link = word.windows(3).position(|w| w == [':', '/', '/']).map(|at| at - word[..at].iter().rev().take_while(|c| c.is_ascii_alphabetic()).count());
                let mail = || (word.starts_with(&['w', 'w', 'w', '.']) || word.windows(3).any(|w| w[1] == '@' && w[0].is_alphanumeric() && w[2].is_alphanumeric())).then_some(0);
                if let Some(at) = link.or_else(mail) {
                    out.truncate(from + at);
                    out.push(LINK);
                }
                out.push(if matches!(c, '\n' | '\u{2028}' | '\u{2029}') { '\n' } else { ' ' });
                from = out.len();
            }
            c => out.push(c),
        }
    }
    out
}

fn has(list: &[&str], word: &str) -> bool {
    list.iter().any(|stem| word.starts_with(stem))
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}
fn letters(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphabetic())
}
fn like_a_year(s: &str) -> bool {
    s.len() == 4 && digits(s) && (s.starts_with("19") || s.starts_with("20"))
}
/// Letters nobody would read as a word: `MXKTQA`, but not `VALIDER`.
fn odd(s: &str) -> bool {
    let s = s.to_ascii_lowercase();
    let vowel = |c: u8| b"aeiouy".contains(&c);
    let b = s.as_bytes();
    !b.iter().any(|&c| vowel(c))
        || b.split(|&c| vowel(c)).any(|run| run.len() >= 5)
        || b.windows(2).any(|w| w[0] == b'q' && w[1] != b'u' || w[1] == b'x' && !vowel(w[0]) && !b"nr".contains(&w[0]) || w[0] == b'x' && b"bdgjknrsvwxz".contains(&w[1]))
}
/// `HIVER26` and `SAVE-20` are made for people to remember, so they are rather for a shop.
fn wordy(code: &str) -> bool {
    let word = code.trim_matches(|c: char| !c.is_ascii_alphabetic());
    let tail = code.rsplit('-').next().unwrap_or("");
    word.len() >= 4 && letters(word) && !odd(word) && (!code.contains('-') || tail.len() <= 2 || like_a_year(tail))
}

/// What to copy if this is a code, and whether it looks like one by itself. The others need more to be believed.
fn shape(token: &str) -> Option<(String, bool)> {
    if token.len() > 14 || !token.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return None;
    }
    let parts: Vec<&str> = token.split('-').collect();
    let joined = parts.concat();
    let n = joined.len();
    let upper = !joined.bytes().any(|c| c.is_ascii_lowercase());
    let lower = !joined.bytes().any(|c| c.is_ascii_uppercase());
    let number = joined.bytes().any(|c| c.is_ascii_digit());
    let even = parts.iter().all(|p| p.len() == parts[0].len());
    match parts[..] {
        [one] if digits(one) => (4..=8).contains(&n).then_some((joined, true)),
        [one] if number => {
            // "10H30", "100euros"
            let rest = one.trim_start_matches(|c: char| c.is_ascii_digit());
            let measure = rest.len() < n && (letters(rest) && rest.len() > 1 && !odd(rest) || rest.len() < 4 && rest.starts_with(['h', 'H']) && (rest.len() == 1 || digits(&rest[1..])));
            let long = (6..=8).contains(&n);
            (!measure && (long || upper && (4..6).contains(&n))).then_some((joined, long && upper))
        }
        [_] => ((6..=8).contains(&n) && (upper || lower) && odd(&joined)).then_some((joined, false)),
        // "G-123456": the letter only tells who sent it, and their form does not take it.
        [who, code] if letters(who) && who.len() < 3 && digits(code) => (4..=8).contains(&code.len()).then(|| (code.into(), true)),
        [first, _] if digits(&joined) => (even && matches!(first.len(), 3 | 4)).then_some((joined, first.len() == 3)),
        // The hyphen is part of these. Forms that do not want it drop it themselves; those that do refuse the code without it.
        [first, _] if number => ((6..=10).contains(&n) && (upper || lower) && first.len() > 1 && first.len() + 1 < n).then(|| (token.into(), false)),
        [first, ..] if parts.len() < 4 => (even && (3..=4).contains(&first.len()) && upper && !digits(&joined) && (number || odd(&joined))).then(|| (token.into(), false)),
        _ => None,
    }
}

struct Word {
    at: usize,
    end: usize,
    /// Folded, with a space at the end.
    s: String,
    line: usize,
    /// A sentence, a clause or a link ended before this word.
    cut: bool,
    colon: bool,
    capital: bool,
}

struct Candidate {
    code: String,
    first: usize,
    last: usize,
    plain: bool,
}

struct Text {
    chars: Vec<char>,
    words: Vec<Word>,
    /// The first and the last word of each line that has any, and whether it ends with a colon.
    lines: Vec<(usize, usize, bool)>,
    /// Which words name a code, and whether it is one to sign in with.
    names: Vec<Option<bool>>,
}

impl Text {
    fn new(text: &str) -> Self {
        let chars = clean(text);
        let (mut words, mut lines) = (Vec::<Word>::new(), Vec::<(usize, usize, bool)>::new());
        let (mut i, mut before) = (0, 0);
        while i < chars.len() {
            if !chars[i].is_alphanumeric() {
                i += 1;
                continue;
            }
            let at = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            let gap = &chars[before..at];
            let here = words.len();
            let line_end = gap.iter().position(|&c| c == '\n');
            match (lines.last_mut(), line_end) {
                (Some(line), None) => line.1 = here,
                (Some(line), Some(end)) => {
                    line.2 = gap[..end].contains(&':');
                    lines.push((here, here, false));
                }
                (None, _) => lines.push((here, here, false)),
            }
            // The full stop in "acme.com" ends nothing.
            let cut = gap != ['.'] && gap.iter().any(|c| matches!(c, '.' | '!' | '?' | ';' | ',' | '…' | &LINK));
            let s = chars[at..i].iter().map(|&c| fold(c)).chain([' ']).collect();
            words.push(Word { at, end: i, s, line: lines.len() - 1, cut, colon: gap.iter().any(|c| matches!(c, ':' | '：')), capital: chars[at].is_uppercase() });
            before = i;
        }
        if let Some(line) = lines.last_mut() {
            line.2 = chars[before..].iter().take_while(|&&c| c != '\n').any(|&c| c == ':');
        }
        let mut text = Text { chars, words, lines, names: Vec::new() };
        text.names = (0..text.words.len()).map(|i| text.name(i)).collect();
        text
    }
    /// The words after this one in its sentence. A line that begins like a sentence is another one.
    fn after(&self, i: usize, max: usize) -> impl Iterator<Item = &Word> {
        let next = (i + 1).min(self.words.len());
        self.words[next..].iter().enumerate().take(max).map(move |(n, w)| (next + n, w)).take_while(|(j, w)| !w.cut && !(w.capital && self.lines[w.line].0 == *j)).map(|(_, w)| w)
    }
    /// The words before this one in its sentence and on its line, the nearest first.
    fn before(&self, i: usize, max: usize) -> impl Iterator<Item = &Word> {
        let line = self.lines[self.words[i].line].0;
        (line.max(i.saturating_sub(max))..i).rev().take_while(|&j| !self.words[j + 1].cut).map(|j| &self.words[j])
    }
    fn name(&self, i: usize) -> Option<bool> {
        let s = self.words[i].s.as_str();
        let pair = i > 0 && !self.words[i].cut && PAIRS.contains(&(self.words[i - 1].s.as_str(), s));
        let german = s.ends_with("code ") && has(GERMAN, s);
        if !(pair || german || NAMES.contains(&s)) {
            return None;
        }
        let next = self.after(i, 3).take_while(|w| !w.colon && !w.s.starts_with(|c: char| c.is_ascii_digit()));
        if next.chain(self.before(i, 3)).any(|w| has(NOT_LOGIN, &w.s)) {
            return None;
        }
        Some(pair || german || !matches!(s, "code " | "kod " | "kodu " | "kodem " | "codigo " | "codice " | "pin ") || self.after(i, 6).chain(self.before(i, 5)).any(|w| has(LOGIN, &w.s)))
    }
    /// The name is in a sentence like "never share this code".
    fn denied(&self, i: usize) -> bool {
        !self.lines[self.words[i].line].2 && self.after(i, 12).chain(self.before(i, 12)).any(|w| has(DENIED, &w.s) || has(SENT, &w.s))
    }
    /// These words, which follow the name of a code, lead to another number.
    fn astray(&self, words: std::ops::Range<usize>) -> bool {
        let any = |list| self.words[words.clone()].iter().any(|w| has(list, &w.s));
        any(ENDS) || any(OTHER) && !any(CHECKS)
    }
    fn other(&self, line: usize) -> bool {
        let (first, last, _) = self.lines[line];
        self.words[first..=last].iter().any(|w| has(OTHER, &w.s))
    }
    fn alone(&self, c: &Candidate) -> bool {
        self.lines[self.words[c.first].line].0 == c.first && self.lines[self.words[c.last].line].1 == c.last
    }

    fn candidates(&self) -> Vec<Candidate> {
        let words = &self.words;
        let gap = |i: usize| &self.chars[words[i].end..words[i + 1].at];
        let number = |i: usize| digits(words[i].s.trim_end());
        // "800 555 0199" and "800-555-0199" are telephone numbers, and no part of them is a code.
        let mut phone = vec![false; words.len()];
        for i in 2..words.len() {
            if (i - 2..=i).all(number) && gap(i - 2).len() == 1 && gap(i - 2) == gap(i - 1) {
                phone[i - 2..=i].fill(true);
            }
        }
        let mut found = Vec::new();
        // The digits of one code, each in its cell, look like a telephone number too.
        let mut add = |first: usize, last: usize, token: &str, sure: bool, cells: bool| {
            if (cells || !phone[first..=last].contains(&true)) && !self.belongs(words[first].at, words[last].end) {
                found.extend(shape(token).map(|(code, plain)| Candidate { code, first, last, plain: plain && sure }));
            }
        };
        let mut i = 0;
        while i < words.len() {
            // One character in each cell or with spaces between them, maybe with one hyphen in the middle.
            let single = |i: usize| words[i].end - words[i].at == 1;
            if single(i) {
                let first = i;
                let mut token = String::from(self.chars[words[i].at]);
                let mut ends = Vec::new();
                loop {
                    if i + 1 == words.len() || words[i + 1].line != words[i].line {
                        ends.push((i, token.len()));
                    }
                    i += 1;
                    if i == words.len() || !single(i) || !gap(i - 1).iter().all(|&c| c.is_whitespace() || c == '-') {
                        break;
                    }
                    if gap(i - 1).contains(&'-') {
                        token.push('-');
                    }
                    token.push(self.chars[words[i].at]);
                }
                if let Some((last, len)) = ends.pop().filter(|&(_, len)| (4..=9).contains(&len)) {
                    if token[..len].matches('-').count() < 2 {
                        add(first, last, &token[..len], false, true);
                    }
                }
                // "G-123456" begins with a single letter too.
                if i > first + 1 || i == words.len() || gap(first) != ['-'] {
                    continue;
                }
                i = first;
            }
            let first = i;
            while i + 1 < words.len() && gap(i) == ['-'] {
                i += 1;
            }
            if i - first < 4 {
                add(first, i, &self.chars[words[first].at..words[i].end].iter().collect::<String>(), true, false);
            }
            // "482 913" is one code, also when each half has a cell.
            if first == i && i + 1 < words.len() && number(i) && number(i + 1) && gap(i).iter().all(|c| c.is_whitespace()) {
                let (a, b) = (words[i].s.trim_end(), words[i + 1].s.trim_end());
                let more = i + 2 < words.len() && gap(i + 1) == ['-'];
                let one_line = words[i].line == words[i + 1].line;
                let whole = Candidate { code: String::new(), first: i, last: i + 1, plain: false };
                if a.len() == b.len() && matches!(a.len(), 3 | 4) && !more && (one_line || self.alone(&whole)) {
                    add(i, i + 1, &format!("{a}-{b}"), one_line, false);
                }
            }
            i += 1;
        }
        found
    }

    /// It is part of a price, a time, an address or a path, or has a number sign.
    fn belongs(&self, at: usize, end: usize) -> bool {
        let get = |i: usize| self.chars.get(i).copied().unwrap_or('\n');
        let digit = |i: usize| get(i).is_ascii_digit();
        let (before, twice) = (if at > 0 { get(at - 1) } else { '\n' }, at > 1 && get(at - 2).is_alphanumeric());
        let near = |c: char| matches!(c, '$' | '€' | '£' | '#' | '°' | '+');
        near(before)
            || matches!(before, '.' | ',' | '/' | '\\' | '@' | '&' | '=')
            || matches!(before, '_' | ':') && twice && (before == '_' || digit(at - 2))
            || before == ' ' && at > 1 && near(get(at - 2))
            || matches!(get(end), '/' | '\\' | '%' | '@' | '&' | '=' | '€' | '$' | '£')
            || matches!(get(end), ':' | '.' | ',') && digit(end + 1)
            || get(end) == '_' && get(end + 1).is_alphanumeric()
            || get(end) == ' ' && {
                let next: String = self.chars[end + 1..].iter().take(5).take_while(|c| !c.is_whitespace()).map(|&c| fold(c)).chain([' ']).collect();
                next.starts_with(['€', '$', '£', '%']) || has(MONEY, &next.replace(['.', ',', ')'], " "))
            }
    }

    /// "Your code is 4829", "code: 4829", "code de vérification 4829".
    fn named(&self, c: &Candidate) -> Option<bool> {
        let last = c.first.checked_sub(1)?;
        let gap = &self.chars[self.words[last].end..self.words[c.first].at];
        if gap.iter().any(|&c| matches!(c, LINK | '©' | '®' | '°' | '…') || c.is_ascii_punctuation() && !"\"'()[]{}*_:=->|`~".contains(c)) {
            return None;
        }
        let colon = gap.iter().any(|c| matches!(c, ':' | '：' | '='));
        let below = gap.contains(&'\n');
        if below && !self.alone(c) && self.chars[self.words[c.last].end..].iter().find(|c| **c != ' ').is_some_and(|c| c.is_alphabetic()) {
            return None;
        }
        for name in (last.saturating_sub(12)..=last).rev() {
            if let Some(login) = self.names[name] {
                let between = name + 1..c.first;
                let linked = colon || name != last && IS.contains(&self.words[last].s.as_str());
                let ok = if linked {
                    !self.astray(between)
                } else {
                    let unknown: Vec<&Word> = self.words[between].iter().filter(|w| !has(DETAILS, &w.s) && !has(LOGIN, &w.s)).collect();
                    // One word may be the name of who sent it: "Votre code Acme 482913".
                    let sender = |w: &Word| w.capital && !w.colon && !has(OTHER, &w.s) && !has(ENDS, &w.s) && c.sturdy();
                    !below && !like_a_year(&c.code) && (unknown.is_empty() || unknown.len() == 1 && sender(unknown[0]))
                };
                return ok.then_some(login);
            }
            let word = &self.words[name];
            // A new line that begins like a sentence is one.
            if word.cut || word.capital && self.lines[word.line].0 == name {
                return None;
            }
        }
        None
    }

    /// Alone on its line, below one that speaks of the code. The second value says that the line only asks to type it.
    fn below(&self, c: &Candidate) -> Option<(bool, bool)> {
        let line = self.words[c.first].line;
        if !self.alone(c) {
            return None;
        }
        for line in (line.saturating_sub(4)..line).rev() {
            let (first, last, colon) = self.lines[line];
            let words = &self.words[first..=last];
            let name = (first..=last).rev().find(|&i| self.names[i].is_some());
            if let Some(name) = name.filter(|&i| !self.denied(i)) {
                return (!self.astray(name + 1..last + 1) && (colon || !like_a_year(&c.code))).then_some((self.names[name] == Some(true), false));
            }
            // "Enter this to continue:"
            let asks = |w: &[Word]| has(TYPE, &w[0].s) && has(THIS, &w[1].s) && has(FOR, &w[2].s);
            if colon && c.sturdy() && words.windows(3).any(asks) && words.iter().any(|w| has(GO_ON, &w.s) || has(LOGIN, &w.s)) && !self.other(line) {
                return Some((false, true));
            }
            let greeting = words.len() < 5 && self.words.get(last + 1).is_some_and(|w| w.cut) && !words.iter().any(|w| w.s.starts_with(|c: char| c.is_ascii_digit()));
            if words.iter().any(|w| has(SENT, &w.s)) || name.is_none() && (self.other(line) || !greeting && !words.iter().any(|w| has(LASTS, &w.s))) {
                return None;
            }
        }
        None
    }

    /// "482913 is your code", "482913 - votre code de connexion".
    fn told_after(&self, c: &Candidate) -> Option<bool> {
        let next = self.words.get(c.last + 1).filter(|w| !w.cut && !w.colon)?;
        if self.before(c.first, 1).any(|w| has(OTHER, &w.s)) {
            return None;
        }
        let gap = &self.chars[self.words[c.last].end..next.at];
        let is = IS.contains(&next.s.as_str());
        let dash = c.plain && gap.iter().any(|c| matches!(c, '-' | '–' | '—' | '|')) && !gap.contains(&'\n') && self.lines[self.words[c.first].line].0 == c.first;
        if !is && !dash {
            return None;
        }
        let near = self.after(c.last, 10).count();
        let name = (c.last + 1..=c.last + near).find(|&i| self.names[i].is_some())?;
        // "2024 is your Acme login code". Further away it is about something else.
        let said = is && name - c.last <= 5;
        (!self.astray(c.last + 1..name) && (said || !like_a_year(&c.code)) && (is || !self.denied(name))).then_some(self.names[name] == Some(true))
    }

    /// "Use 482913 to verify your account".
    fn asked(&self, c: &Candidate) -> bool {
        let next = c.last + 1;
        let near = self.after(c.last, 10).count();
        c.sturdy()
            && self.before(c.first, 1).any(|w| has(TYPE, &w.s))
            && near > 1
            && has(FOR, &self.words[next].s)
            && self.words[next..next + near].iter().any(|w| has(LOGIN, &w.s) || has(CHECKS, &w.s))
            && !self.astray(next..next + near)
    }

    /// Alone on its line, with its name in the line below.
    fn above(&self, c: &Candidate) -> Option<bool> {
        let line = self.words[c.last].line;
        let &(first, last, colon) = self.lines.get(line + 1)?;
        let before = self.words[c.first].line.checked_sub(1);
        if !self.alone(c) || !c.sturdy() || colon || last - first > 6 || before.is_some_and(|line| self.other(line)) {
            return None;
        }
        let name = (first..=last).find(|&i| self.names[i].is_some())?;
        (!self.denied(name) && !self.astray(first..last + 1)).then_some(self.names[name] == Some(true))
    }

    /// Alone on its line, somewhere below "your login code", and not named otherwise.
    fn lonely(&self, c: &Candidate, subject: Option<usize>) -> bool {
        let line = self.words[c.first].line;
        let next = self.words[c.last].line + 1;
        // A long line below is a text of its own, such as the address of the sender.
        let caption = |line: usize| self.lines.get(line).is_some_and(|l| l.1 - l.0 < 6);
        subject.is_some_and(|line_of| line_of < line) && self.alone(c) && c.sturdy() && !self.other(line - 1) && !(caption(next) && self.other(next))
    }

    fn promo(&self, words: std::ops::Range<usize>) -> bool {
        self.words[words].iter().any(|w| {
            // "-20 %", but not "100 %".
            let share = || w.s.len() < 4 && digits(w.s.trim_end()) && self.chars[w.end..].iter().take(2).find(|c| !c.is_whitespace()) == Some(&'%');
            has(PROMO, &w.s) || share()
        })
    }
}

impl Candidate {
    /// Hard to take for something else, unlike four or five digits.
    fn sturdy(&self) -> bool {
        self.plain && (self.code.len() == 6 || !digits(&self.code)) && !wordy(&self.code)
    }
}

/// The languages whose words the rules above do not know. Their mails and texts are short and all alike: the name of the
/// code, a few words at most, and the number, or the number and then the name. Nothing else counts.
fn elsewhere(text: &str) -> Option<String> {
    const NAMES: [&str; 32] = [
        "код",
        "ověřovací kód",
        "ellenőrző kód",
        "doğrulama kod",
        "şifre",
        "mã xác minh",
        "mã xác thực",
        "mã otp",
        "验证码",
        "校验码",
        "动态码",
        "确认码",
        "安全码",
        "登录码",
        "一次性密码",
        "驗證碼",
        "動態碼",
        "確認碼",
        "安全碼",
        "一次性密碼",
        "認証コード",
        "認証番号",
        "確認コード",
        "確認番号",
        "ワンタイムパスワード",
        "パスコード",
        "인증번호",
        "인증 번호",
        "인증코드",
        "인증 코드",
        "확인 코드",
        "번호 인증",
    ];
    const FAR: usize = 24;
    let chars: Vec<char> = text.chars().collect();
    // Small letters may be more than one, so they are compared letter by letter.
    let small = |c: char| c.to_lowercase().next().unwrap_or(c);
    let named = |at: usize| {
        NAMES.iter().map(|n| n.chars().count()).zip(NAMES).filter(|(len, n)| chars[at..].len() >= *len && chars[at..].iter().zip(n.chars()).all(|(a, b)| small(*a) == b)).map(|x| x.0).max()
    };
    // "промокод" is for a shop.
    let whole = |at: usize| at == 0 || !chars[at - 1].is_alphabetic() || chars[at] > '\u{2e80}';
    let names: Vec<(usize, usize)> = (0..chars.len()).filter(|at| whole(*at)).filter_map(|at| Some((at, at + named(at)?))).collect();
    let ends = |c: char| matches!(c, '\n' | '.' | '!' | '?' | '。' | '！' | '？' | '·');
    let mut found: Option<(usize, String)> = None;
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let at = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let before = at.checked_sub(1).map_or(' ', |b| chars[b]);
        let after = chars.get(i).copied().unwrap_or(' ');
        // Part of a price, a date, a time, an address or a longer number.
        let part = matches!(before, '$' | '€' | '£' | '¥' | '￥' | '₽' | '₩' | '#' | '.' | ',' | '/' | '+' | '@' | '-') || before.is_ascii_alphabetic();
        let more = matches!(after, '/' | '%' | '@' | '-' | ':' | '元' | '円' | '원' | '₽')
            || after.is_ascii_alphabetic()
            || matches!(after, '.' | ',') && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit());
        if !(4..=8).contains(&(i - at)) || part || more {
            continue;
        }
        let code: String = chars[at..i].iter().collect();
        for (from, to) in &names {
            let gap = if *to <= at {
                &chars[*to..at]
            } else if *from >= i {
                &chars[i..*from]
            } else {
                continue;
            };
            if gap.len() > FAR || gap.iter().any(|c| ends(*c) || c.is_ascii_digit()) {
                continue;
            }
            // A year needs to be said to be the code.
            let said = *to <= at && gap.iter().collect::<String>().trim_end().ends_with([':', '：', '是', '为', '為', 'は']);
            if (!like_a_year(&code) || said) && found.as_ref().is_none_or(|f| gap.len() < f.0) {
                found = Some((gap.len(), code.clone()));
            }
        }
    }
    found.map(|f| f.1)
}

pub fn find(text: &str) -> Option<String> {
    let whole = text;
    let text = Text::new(text);
    let shop = text.promo(0..text.words.len());
    let subject = (0..text.words.len()).find(|&i| text.names[i] == Some(true) && !text.denied(i)).map(|i| text.words[i].line);
    let mut best: Option<((u8, bool), String)> = None;
    // Two lonely ones: nobody knows which it is.
    let mut lonely: Option<String> = None;
    let mut unclear = false;
    for c in text.candidates() {
        let (rank, login) = if let Some(login) = text.named(&c) {
            (0, login)
        } else if let Some((login, asked)) = text.below(&c) {
            (if asked { 3 } else { 1 }, login)
        } else if let Some(login) = text.told_after(&c) {
            (2, login)
        } else if text.asked(&c) {
            (3, false)
        } else if let Some(login) = text.above(&c) {
            (4, login)
        } else {
            if text.lonely(&c, subject) {
                unclear |= lonely.as_ref().is_some_and(|code| *code != c.code);
                lonely = Some(c.code);
            }
            continue;
        };
        let near = || text.promo(c.first.saturating_sub(8)..(c.last + 9).min(text.words.len()));
        let for_a_shop = if digits(&c.code) { !login && near() } else { shop && (!login || wordy(&c.code)) || wordy(&c.code) && !login };
        if !for_a_shop && best.as_ref().is_none_or(|(key, _)| (rank, !login) < *key) {
            best = Some(((rank, !login), c.code));
        }
    }
    best.map(|(_, code)| code).or(lonely.filter(|_| !unclear)).or_else(|| elsewhere(whole))
}

/// How much a code in a mail is still worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worth {
    /// Most of them are good for ten minutes or a quarter of an hour.
    Now,
    /// It may still work, but hardly anybody is waiting for it.
    Perhaps,
    Nothing,
}
/// So long after it was sent somebody may still want it, in seconds.
pub const WANTED: i64 = 3600;
/// `at`: when the mail came, by the clock of its server; 0 if nobody knows. `now`: by ours, which may be a little behind.
pub fn worth(at: i64, now: i64) -> Worth {
    match now - at {
        _ if at <= 0 => Worth::Nothing,
        ..900 => Worth::Now,
        900..WANTED => Worth::Perhaps,
        _ => Worth::Nothing,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn old_codes_are_worth_nothing() {
        let now = 1_800_000_000;
        assert_eq!([-120, 0, 899].map(|ago| worth(now - ago, now)), [Worth::Now; 3]);
        assert_eq!([900, 3599].map(|ago| worth(now - ago, now)), [Worth::Perhaps; 2]);
        assert_eq!([3600, 86_400, now].map(|ago| worth(now - ago, now)), [Worth::Nothing; 3]);
    }
    use super::*;
    #[test]
    fn finds() {
        assert_eq!(find("Your login code is 482913").as_deref(), Some("482913"));
        assert_eq!(find("482 913 to Twój kod weryfikacyjny").as_deref(), Some("482913"));
        assert_eq!(find("Verification code: 7KQ2XM").as_deref(), Some("7KQ2XM"));
        assert_eq!(find("Kod: 0042. Ważny 10 minut").as_deref(), Some("0042"));
        assert_eq!(find("G-123456 is your Google verification code").as_deref(), Some("123456"));
        for t in [
            "【银行】您的验证码是482913，5分钟内有效，请勿泄露。",
            "驗證碼：482913，請於10分鐘內輸入",
            "認証コードは482913です。10分以内に入力してください",
            "[Web발신] 인증번호 482913 를 입력해 주세요",
            "Ваш код подтверждения: 482913",
            "Váš ověřovací kód je 482913",
            "Doğrulama kodunuz: 482913",
            "Mã xác minh của bạn là 482913",
        ] {
            assert_eq!(find(t).as_deref(), Some("482913"), "{t}");
        }
    }
    #[test]
    fn other_alphabets_have_no_codes_in_shops() {
        for t in [
            "Ваш промокод 482913 действует до пятницы",
            "Заказ 482913 оплачен. Код товара указан в чеке",
            "验证码已过期。订单482913已发货",
            "인증번호 요청 안내 2026년 12월",
            "Šifre değişti: 25.12.2026",
        ] {
            assert_eq!(find(t), None, "{t}");
        }
        assert_eq!(find("482913 — ваш код для входа").as_deref(), Some("482913"));
    }
    /// Letters that take more than one byte must not move the place of the hint.
    #[test]
    fn the_nearest_number_counts() {
        for t in [
            "Zgłoszenie żółć, źródło, świąteczną łączność: kod 482913, nr 771204",
            "🔐🔐🔐🔐🔐 code 482913, ticket 771204",
            "İİİİİİİİİİİİ code 482913, ticket 771204",
            "Ticket 771204: your code is 482913",
        ] {
            assert_eq!(find(t).as_deref(), Some("482913"), "{t}");
        }
    }
    #[test]
    fn a_code_may_look_like_a_year() {
        for t in ["Your verification code is 2024", "Kod: 2024. Ważny 10 minut", "Twój kod to 2024", "Code:2024", "验证码：2024", "認証コードは2024です"] {
            assert_eq!(find(t).as_deref(), Some("2024"), "{t}");
        }
        for t in ["2024 is your login code", "2024 to Twój kod", "2024 est votre code de connexion", "2024 ist Ihr Bestätigungscode"] {
            assert_eq!(find(t).as_deref(), Some("2024"), "{t}");
        }
        for t in ["2024 is the year when your code was written", "2024 - your login code changes"] {
            assert_eq!(find(t), None, "{t}");
        }
        for t in ["Last login: 2024-12-25", "Login code: 2024-12-25", "New login in 2024", "Verify your account by May 2026", "Your code expires: 2026"] {
            assert_eq!(find(t), None, "{t}");
        }
        assert_eq!(find("Your code is 4821, valid until 2026").as_deref(), Some("4821"));
    }
    #[test]
    fn telephone_numbers_are_no_codes() {
        assert_eq!(find("Your verification code was sent to (202) 555-0199"), None);
        assert_eq!(find("Your code is 48291. Not you? Call (202) 555-0199").as_deref(), Some("48291"));
        assert_eq!(find("Your verification code is 48291. Questions? Call 800 555 0199").as_deref(), Some("48291"));
        assert_eq!(find("Twój kod: 7391. Infolinia 801 302 302").as_deref(), Some("7391"));
        assert_eq!(find("Call +1 800-555-0199 if this login was not you"), None);
        // A date after the code does not make it one.
        assert_eq!(find("Login code 482913 24-12-2026 14:30").as_deref(), Some("482913"));
        assert_eq!(find("Login code 482 913, valid until 24.12.2026").as_deref(), Some("482913"));
    }
    #[test]
    fn understands_french() {
        for (t, code) in [
            ("Votre code de vérification est 482 913.", "482913"),
            ("Mot de passe à usage unique : 918273. Ne le divulguez jamais.", "918273"),
            ("Connexion à votre compte : utilisez le code 7K2QM9.", "7K2QM9"),
            ("Authentification : votre code est 0042. Valable 10 minutes.", "0042"),
            ("🔐🔐🔐 Vérification : votre code est 482913, ticket 771204", "482913"),
            ("PayPal : tentative de connexion détectée. Code de sécurité 35291.", "35291"),
            ("Votre code : 2024. Valable 10 minutes.", "2024"),
        ] {
            assert_eq!(find(t).as_deref(), Some(code), "{t}");
        }
        for t in [
            // Order numbers.
            "Votre commande n° 582914 est prête. Connectez-vous pour la récupérer.",
            "Suivi de votre commande 582914 : le colis est en route.",
            // Telephone numbers.
            "Connexion réussie depuis un nouvel appareil. Une question ? Appelez le 06 12 34 56 78.",
            "Tentative de connexion refusée. Service client : 01-84-22-55-90.",
            // Prices and dates.
            "Votre mot de passe a été modifié le 25.12.2026 à 14h30.",
            "Facture de 199,99 € réglée. Prochaine connexion le 05/01/2027.",
            // Promo codes.
            "Code promo hiver2026 : 30% de remise sur votre commande.",
            "Profitez de -25% avec le coupon HIVER26 sur votre commande 482913.",
            // A year after the hint is not a code.
            "Nouvelle connexion en 2024.",
        ] {
            assert_eq!(find(t), None, "{t}");
        }
    }
    #[test]
    fn ignores() {
        for t in ["Meeting at 14:30 in room 204512", "Your code review is ready, 2026", "Kod rabatowy na zakupy za 199,99 zł", "Login from 192.168.1.10", "Order #123456 login to view"] {
            assert_eq!(find(t), None, "{t}");
        }
    }
}
