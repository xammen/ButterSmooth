// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Dictation: what can be decided about it without a microphone. Which languages there are and what has to be fetched for them, how the
//! text comes together out of what the engine says, and when nobody is speaking any more.
pub mod inflate;
pub mod letters;

/// A file of the engine: what it is called there, and what it has to be, packed and unpacked.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub name: &'static str,
    pub size: u64,
    pub sum: &'static str,
    pub whole: u64,
    pub whole_sum: &'static str,
}
impl File {
    /// It lies at an address that can never show anything else: the revision of the engine it belongs to.
    pub fn url(&self) -> String {
        format!("https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/{}.gz", self.name)
    }
}

/// What knows several languages at once.
#[derive(Debug, PartialEq, Eq)]
pub struct Pack {
    pub file: File,
    pub langs: &'static [&'static str],
}

/// It hears whether anybody speaks. All languages need it.
pub const EAR: File = File {
    name: "silero_vad.onnx",
    size: 1_936_861,
    sum: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    whole: 2_204_103,
    whole_sum: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
};
pub const PACKS: [Pack; 5] = [
    Pack {
        file: File {
            name: "en-es-it-pt.tzf",
            size: 32_201_841,
            sum: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
            whole: 36_923_569,
            whole_sum: "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3",
        },
        langs: &["en", "es", "it", "pt"],
    },
    Pack {
        file: File {
            name: "fr-de.tzf",
            size: 32_274_593,
            sum: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
            whole: 37_013_290,
            whole_sum: "18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc",
        },
        langs: &["fr", "de"],
    },
    Pack {
        file: File {
            name: "pl-cs-sk.tzf",
            size: 31_813_790,
            sum: "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849",
            whole: 39_697_123,
            whole_sum: "85fe86f3c4dd21c290d8e564def1b3c0b45c92590a39f17baf3205d16189ca84",
        },
        langs: &["pl", "cs", "sk"],
    },
    Pack {
        file: File {
            name: "en-ru-uk.tzf",
            size: 33_400_935,
            sum: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
            whole: 38_257_705,
            whole_sum: "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        },
        langs: &["ru", "uk", "en"],
    },
    Pack {
        file: File {
            name: "zh.tzf",
            size: 37_248_441,
            sum: "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea",
            whole: 49_852_403,
            whole_sum: "77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd",
        },
        langs: &["zh"],
    },
];

/// The languages that can be dictated, each by its own name.
pub const LANGS: [(&str, &str); 12] = [
    ("en", "English"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("pl", "Polski"),
    ("cs", "Čeština"),
    ("sk", "Slovenčina"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("zh", "中文"),
];
pub fn name(lang: &str) -> &'static str {
    LANGS.iter().find(|l| l.0 == lang).map_or("English", |l| l.1)
}
/// The language that is dictated: the one that was chosen, or that of the program. English if there is no such thing.
pub fn lang(chosen: &str, program: &str) -> &'static str {
    let known = |l: &str| LANGS.iter().find(|k| k.0 == l.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase()).map(|k| k.0);
    known(chosen).or_else(|| known(program)).unwrap_or("en")
}
/// What is needed for it. `here`: English is in two of them, and the one that is there already will do.
pub fn pack(lang: &str, here: impl Fn(&File) -> bool) -> &'static Pack {
    let knows = || PACKS.iter().filter(|p| p.langs.contains(&lang));
    knows().find(|p| here(&p.file)).or_else(|| knows().next()).unwrap_or(&PACKS[0])
}
/// What is still to be fetched, in bytes.
pub fn missing(lang: &str, here: impl Fn(&File) -> bool) -> u64 {
    [&pack(lang, &here).file, &EAR].into_iter().filter(|f| !here(f)).map(|f| f.size).sum()
}

/// A word as the engine says it. `join`: there is no space before it.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub join: bool,
}
/// What the engine says, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// These will never change.
    Sure(Vec<Word>),
    /// All of them were these, after all.
    Instead(Vec<Word>),
    /// The rest, instead of what was said of it before: what was thought over, and what was only just heard.
    Maybe(Vec<Word>, Vec<Word>),
}

/// The text of one dictation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    done: String,
    open: String,
    /// So many characters of all of it will hardly change.
    sure: usize,
}
impl Talk {
    pub fn hear(&mut self, h: Heard) {
        match h {
            Heard::Sure(w) => {
                add(&mut self.done, &w);
                self.open.clear();
                self.sure = self.done.chars().count();
            }
            Heard::Instead(w) => {
                *self = Talk::default();
                self.hear(Heard::Sure(w));
            }
            Heard::Maybe(open, tail) => {
                let mut all = self.done.clone();
                add(&mut all, &open);
                self.sure = all.chars().count();
                add(&mut all, &tail);
                self.open = all.split_off(self.done.len());
            }
        }
    }
    pub fn text(&self) -> String {
        [&*self.done, &*self.open].concat()
    }
    pub fn sure(&self) -> usize {
        self.sure
    }
    pub fn is_empty(&self) -> bool {
        self.done.is_empty() && self.open.is_empty()
    }
}
fn add(to: &mut String, words: &[Word]) {
    for w in words {
        let text = w.text.trim();
        if text.is_empty() {
            continue;
        }
        if !w.join && !to.is_empty() && !to.ends_with(char::is_whitespace) {
            to.push(' ');
        }
        to.push_str(text);
    }
}

/// Without a word for so long, in seconds, nobody is dictating any more: at the beginning, and after something was said. And nobody
/// speaks for so long without a pause, but a radio does.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub nothing: f64,
    pub silence: f64,
    pub longest: f64,
}
pub const LIMITS: Limits = Limits { nothing: 12.0, silence: 25.0, longest: 15.0 * 60.0 };
impl Limits {
    /// Whether to stop listening. `said`: when the text changed last, if there is any.
    pub fn is_over(&self, now: f64, began: f64, said: Option<f64>) -> bool {
        now - began > self.longest || said.map_or(now - began > self.nothing, |s| now - s > self.silence)
    }
}
/// The model stays that long after the last dictation, so that the next one begins at once. It takes some 40 MB.
pub const RESTS: std::time::Duration = std::time::Duration::from_secs(60);

/// How loud a piece of sound is for the wave, from 0 to 1. Speech at an ordinary distance is around 0.8, a quiet room near 0.
pub fn loudness(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    let mean = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    // From a whisper to a clear voice, as the ear has it.
    let db = 20.0 * mean.max(1e-6).log10();
    if db.is_finite() {
        ((db + 52.0) / 34.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// English words of computer people, which the engine does not expect in the middle of another language, and how much they are helped.
/// Measured in French: with 2, 16 of 26 such words are right instead of 11, and nothing changes in ordinary speech. With 3 it is 18, but
/// then it hears them where nobody has said them, and they flash up in the middle of a sentence.
pub const HELP: f32 = 2.0;
const WORDS: [&str; 25] = [
    "merge",
    "commit",
    "push",
    "pull request",
    "build",
    "deploy",
    "rollback",
    "release",
    "refactor",
    "review",
    "bug",
    "fix",
    "frontend",
    "backend",
    "API",
    "timeout",
    "Docker",
    "container",
    "GitHub",
    "layout",
    "ticket",
    "pipeline",
    "logs",
    "prod",
    "meeting",
];
pub fn help(lang: &str) -> &'static [&'static str] {
    // In English they are words as all others, and in another writing the engine cannot spell them.
    if matches!(lang, "en" | "ru" | "uk" | "zh") {
        &[]
    } else {
        &WORDS
    }
}

/// What has the keyboard, as far as it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// It is there to be written in: a text field, a page or a terminal, and not a button or a list.
    pub text: bool,
    pub fixed: bool,
    pub password: bool,
}
/// Which field it is: what whoever looks after the fields of a program says of it, and what is written around it.
///
/// The number of a field alone is not enough. A chat may keep its field and only change whom it writes to, and then its name, the title
/// of the window or the address of the page is another one. And a field with another number may stand in another conversation that looks
/// the same, so it is another one, even if a program has only made the same one anew.
#[derive(Clone)]
pub struct Place {
    pub id: Vec<i32>,
    pub name: Told<String>,
    pub title: Told<String>,
    pub page: Told<String>,
    /// A terminal. What runs in it writes its title anew all the time, and it is the same place.
    pub shell: bool,
}
/// What came of a question about a field.
#[derive(Clone, Debug)]
pub enum Told<T> {
    Is(T),
    /// There is no such thing here: a field of Windows is on no page.
    Nothing,
    /// There may be one, but it could not be read. That is like nothing else, not even like the same answer a moment later.
    Unread,
}
impl Told<String> {
    fn same(&self, other: &Self, how: fn(&str) -> &str, blind: bool) -> bool {
        match (self, other) {
            (Told::Is(a), Told::Is(b)) => how(a) == how(b),
            (Told::Nothing, Told::Nothing) => true,
            (Told::Unread, Told::Unread) => blind,
            _ => false,
        }
    }
}
impl Place {
    /// For certain.
    pub fn is(&self, other: &Place) -> bool {
        !self.id.is_empty() && self.like(other, false)
    }
    /// Nothing says that it is another one. That is enough for whoever has just said they mean this one.
    pub fn may_be(&self, other: &Place) -> bool {
        self.like(other, true)
    }
    fn like(&self, other: &Place, blind: bool) -> bool {
        let same = self.id == other.id && self.shell == other.shell;
        same && (self.shell || self.name.same(&other.name, |s| s, blind) && self.page.same(&other.page, |s| s, blind) && self.is_titled(&other.title, blind))
    }
    /// Whether the window is still called that.
    pub fn is_titled(&self, title: &Told<String>, blind: bool) -> bool {
        self.shell || self.title.same(title, plain, blind)
    }
}
/// A title without what comes and goes in front of it: how many messages are unread, or that something is not saved.
fn plain(title: &str) -> &str {
    let mut s = title.trim_start_matches(|c: char| c.is_whitespace() || "*•●".contains(c));
    for (a, b) in [('(', ')'), ('[', ']')] {
        if let Some((n, rest)) = s.strip_prefix(a).and_then(|s| s.split_once(b)) {
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '+') {
                s = rest;
            }
        }
    }
    s.trim()
}
/// The engine makes no paragraphs, and Enter sends a message in most places where somebody writes. So a new line becomes a space.
pub fn one_line(text: &str) -> String {
    // What is left of one that was half written begins with a space sometimes, and needs it.
    if !text.contains(['\r', '\n']) {
        return text.into();
    }
    text.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Why the text stays in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    /// It may be another field than the one the dictation began in. Whoever says so once more means this one.
    Changed,
    /// Ctrl or another such key is still down, and letters would be something else.
    Keys,
    /// Windows took only the beginning of it.
    Halfway,
    /// Another window is in front now, or the one it was meant for is closed.
    Elsewhere,
    /// Nothing there takes text.
    NoField,
    Password,
    /// A program with more rights than ours: Windows lets nobody type there.
    Rights,
    /// The program was told to take it and does not answer: it may still do so, and nothing is written there twice.
    Open,
}
/// Whether text may be typed there. If it does not say what it is, no: it might be a password.
pub fn may_write(same_window: bool, rights: bool, field: Option<Field>, same_field: bool) -> Result<(), Stays> {
    match field {
        _ if !same_window => Err(Stays::Elsewhere),
        _ if !rights => Err(Stays::Rights),
        Some(f) if f.password => Err(Stays::Password),
        Some(f) if !f.text || f.fixed => Err(Stays::NoField),
        None => Err(Stays::NoField),
        _ if !same_field => Err(Stays::Changed),
        _ => Ok(()),
    }
}

/// Why nothing is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deaf {
    /// There is no microphone.
    None,
    /// Windows does not let programs have it.
    Refused,
    /// It was there and is gone.
    Unplugged,
    /// Another program has it for itself, or it does not work.
    Busy,
    /// The engine does not work.
    Engine,
    /// Its files are not what they were.
    Files,
    /// The computer thinks more slowly than somebody speaks.
    Slow,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<Word> {
        s.split(' ').filter(|w| !w.is_empty()).map(|w| Word { text: w.trim_start_matches('+').into(), join: w.starts_with('+') }).collect()
    }

    #[test]
    fn a_text_comes_together() {
        let mut t = Talk::default();
        assert!(t.is_empty());
        t.hear(Heard::Maybe(vec![], words("on arrive plutot")));
        assert_eq!((t.text().as_str(), t.sure()), ("on arrive plutot", 0));
        t.hear(Heard::Maybe(words("On arrive"), words("plutôt vers")));
        assert_eq!((t.text().as_str(), t.sure()), ("On arrive plutôt vers", 9));
        t.hear(Heard::Sure(words("On arrive plutôt vers 17 h.")));
        assert_eq!((t.text().as_str(), t.sure()), ("On arrive plutôt vers 17 h.", 27));
        t.hear(Heard::Maybe(words("tu"), words("peux")));
        assert_eq!((t.text().as_str(), t.sure()), ("On arrive plutôt vers 17 h. tu peux", 30));
        t.hear(Heard::Instead(words("你 +好 +。")));
        assert_eq!((t.text().as_str(), t.sure()), ("你好。", 3));
    }
    #[test]
    fn every_language_of_the_program_can_be_dictated() {
        for l in ["en", "fr", "pl", "de", "es", "it", "pt", "ru", "zh-cn"] {
            let d = lang("", l);
            assert!(l.starts_with(d), "{l} {d}");
            assert!(pack(d, |_| false).langs.contains(&d));
        }
        assert_eq!((lang("uk", "fr"), lang("tlh", "fr"), lang("", "")), ("uk", "fr", "en"));
        for (l, _) in LANGS {
            assert!(PACKS.iter().any(|p| p.langs.contains(&l)));
        }
    }
    #[test]
    fn what_is_there_is_not_fetched_again() {
        assert_eq!(pack("en", |_| false).file.name, "en-es-it-pt.tzf");
        assert_eq!(pack("en", |f| f.name == "en-ru-uk.tzf").file.name, "en-ru-uk.tzf");
        assert_eq!(missing("fr", |_| false), 32_274_593 + 1_936_861);
        assert_eq!(missing("fr", |f| *f == EAR), 32_274_593);
        assert_eq!(missing("fr", |_| true), 0);
    }
    #[test]
    fn the_addresses_never_change() {
        for f in PACKS.iter().map(|p| &p.file).chain([&EAR]) {
            assert!(f.url().starts_with("https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models/"));
            assert!(f.sum.len() == 64 && f.whole_sum.len() == 64 && f.sum != f.whole_sum && f.size < f.whole);
        }
    }
    #[test]
    fn it_stops_when_nobody_speaks() {
        assert!(!LIMITS.is_over(10.0, 0.0, None) && LIMITS.is_over(12.5, 0.0, None));
        assert!(!LIMITS.is_over(30.0, 0.0, Some(8.0)) && LIMITS.is_over(34.0, 0.0, Some(8.0)));
        assert!(LIMITS.is_over(901.0, 0.0, Some(900.5)));
    }
    #[test]
    fn it_never_writes_where_it_may_not() {
        let f = Field { text: true, fixed: false, password: false };
        assert_eq!(may_write(true, true, Some(f), true), Ok(()));
        assert_eq!(may_write(false, true, Some(f), true), Err(Stays::Elsewhere));
        assert_eq!(may_write(true, false, Some(f), true), Err(Stays::Rights));
        assert_eq!(may_write(true, true, Some(Field { password: true, ..f }), true), Err(Stays::Password));
        assert_eq!(may_write(true, true, Some(Field { fixed: true, ..f }), true), Err(Stays::NoField));
        assert_eq!(may_write(true, true, Some(Field { text: false, ..f }), true), Err(Stays::NoField));
        assert_eq!(may_write(true, true, None, true), Err(Stays::NoField));
        // Whoever means another field all the same does not mean a password.
        assert_eq!(may_write(true, true, Some(f), false), Err(Stays::Changed));
        assert_eq!(may_write(true, true, Some(Field { password: true, ..f }), false), Err(Stays::Password));
    }
    #[test]
    fn a_field_is_the_same_only_if_nothing_around_it_has_changed() {
        let is = |s: &str| Told::Is(s.to_string());
        let was = Place { id: vec![42, 7], name: is("Message Anna"), title: is("(3) Chat | Anna"), page: is("https://chat/anna"), shell: false };
        assert!(was.is(&was.clone()));
        assert!(was.is(&Place { title: is("Chat | Anna"), ..was.clone() }) && was.is(&Place { title: is("• [12] Chat | Anna"), ..was.clone() }));
        // The same field in the next conversation.
        assert!(!was.is(&Place { name: is("Message Ben"), ..was.clone() }));
        assert!(!was.is(&Place { title: is("(3) Chat | Ben"), ..was.clone() }));
        assert!(!was.is(&Place { page: is("https://chat/ben"), ..was.clone() }));
        // Another one that looks the same, and one that says nothing of itself.
        assert!(!was.is(&Place { id: vec![42, 8], ..was.clone() }));
        let none = Place { id: vec![], ..was.clone() };
        assert!(!none.is(&none.clone()) && none.may_be(&none.clone()));
        assert_ne!(plain("(draft) Letter"), plain("(final) Letter"));
        // A terminal writes into its title what it does.
        let shell = Place { shell: true, ..was.clone() };
        assert!(shell.is(&Place { title: is("⠋ building"), ..shell.clone() }) && !shell.is(&Place { id: vec![1], ..shell.clone() }));
    }
    #[test]
    fn what_could_not_be_read_is_not_the_same_as_nothing() {
        let is = |s: &str| Told::Is(s.to_string());
        // A field of Windows without a name, on no page.
        let was = Place { id: vec![1], name: Told::Nothing, title: is("Letter"), page: Told::Nothing, shell: false };
        assert!(was.is(&was.clone()));
        for other in [
            Place { name: Told::Unread, ..was.clone() },
            Place { page: Told::Unread, ..was.clone() },
            Place { title: Told::Unread, ..was.clone() },
            Place { name: is(""), ..was.clone() },
            Place { page: is(""), ..was.clone() },
        ] {
            assert!(!was.is(&other) && !other.is(&was) && !was.may_be(&other), "{:?} {:?} {:?}", other.name, other.title, other.page);
            // Twice unread is twice unknown. Whoever insists still gets there.
            assert_eq!(other.is(&other.clone()), ![&other.name, &other.page, &other.title].iter().any(|t| matches!(t, Told::Unread)));
            assert!(other.may_be(&other.clone()));
        }
    }
    #[test]
    fn a_new_line_becomes_a_space() {
        assert_eq!(one_line(" two"), " two");
        assert_eq!(one_line(" One.\r\nTwo\n\n three\rfour "), "One. Two three four");
    }
    #[test]
    fn a_voice_is_loud_and_a_room_is_not() {
        let tone = |a: f32| (0..1600).map(|i| (i as f32 * 0.2).sin() * a).collect::<Vec<_>>();
        assert!(loudness(&tone(0.1)) > 0.7 && loudness(&tone(0.002)) < 0.05 && loudness(&[]) == 0.0 && loudness(&[f32::NAN]) == 0.0);
    }
}
