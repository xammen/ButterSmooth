// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A report about something that went wrong, for the page of GitHub where somebody sends it themselves.
//!
//! Nothing here is a log that is cleaned. What may be in a report is a list, `Facts`, and every word of it that comes from the computer
//! has to be one that is known here: a number, the name of a part, a place in our own code. Whatever is not on the list is left out,
//! also when nobody has thought of it yet.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

/// The form in `.github/ISSUE_TEMPLATE`, and what its fields are called there.
pub const FORM: &str = "bug.yml";
pub const FIELDS: [&str; 3] = ["what", "doing", "details"];
/// No longer than this an address may be. GitHub refuses long ones with "414 URI Too Long" and does not say how long that is; Windows hands on
/// about 2080 characters; and whoever is not signed in is sent round with all of it written into another address.
pub const LONGEST: usize = 2000;
/// As much of a trace says where it was. The rest is how the program got there from `main`.
const FRAMES: usize = 12;
const TITLE: usize = 70;
/// So many crashes are remembered as asked about.
const ASKED: usize = 50;

// Words from outside.

fn number(s: &str) -> Option<&str> {
    (!s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}
fn version(s: &str) -> Option<String> {
    (s.split('.').count() == 3 && s.split('.').all(|p| p.len() < 6 && number(p).is_some())).then(|| s.into())
}
/// `0xC0000005`, and nothing else.
fn code(s: &str) -> Option<String> {
    let hex = s.strip_prefix("0x")?;
    (hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("0x{}", hex.to_uppercase()))
}
/// What processors and graphics cards are called: words that are known, and the numbers of models.
pub fn part(name: &str) -> String {
    const WORDS: &[&str] = &[
        "intel",
        "core",
        "core2",
        "ultra",
        "xeon",
        "pentium",
        "celeron",
        "atom",
        "iris",
        "xe",
        "arc",
        "hd",
        "uhd",
        "plus",
        "pro",
        "max",
        "graphics",
        "family",
        "amd",
        "ryzen",
        "threadripper",
        "athlon",
        "epyc",
        "radeon",
        "rx",
        "vega",
        "ai",
        "nvidia",
        "geforce",
        "gtx",
        "rtx",
        "gt",
        "mx",
        "ti",
        "super",
        "quadro",
        "titan",
        "laptop",
        "gpu",
        "cpu",
        "processor",
        "with",
        "apu",
        "gen",
        "generation",
        "qualcomm",
        "snapdragon",
        "adreno",
        "x",
        "elite",
        "xt",
        "xtx",
        "gre",
        "microsoft",
        "basic",
        "display",
        "adapter",
        "render",
        "driver",
        "compute",
        "engine",
        "eight-core",
        "six-core",
        "quad-core",
        "dual-core",
        "@",
    ];
    let known = |w: &&str| {
        let plain = w.to_lowercase().replace("(r)", "").replace("(tm)", "").replace("(c)", "");
        // `i7-12700K`, `7800X3D`, `8-Core`, `3.60GHz`: at most three letters come before the first digit.
        let model = plain.len() <= 12
            && plain.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
            && plain.find(|c: char| c.is_ascii_digit()).is_some_and(|at| at <= 3 && plain[..at].bytes().all(|b| b.is_ascii_alphabetic()));
        WORDS.contains(&plain.as_str()) || model
    };
    name.split_whitespace().filter(known).take(12).collect::<Vec<_>>().join(" ")
}
/// A file of source, without what stands before it on the computer that built it. `None` if it is no such file.
fn file(path: &str) -> Option<String> {
    let path = path.trim().replace('\\', "/");
    let plain = |s: &str| !s.is_empty() && s.len() < 80 && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b));
    let all: Vec<&str> = path.split('/').collect();
    let from = |at: usize| {
        let tail = &all[at..];
        (tail.last().is_some_and(|f| f.ends_with(".rs")) && tail.iter().all(|s| plain(s))).then(|| tail.join("/"))
    };
    const OURS: [&str; 6] = ["compose", "core", "motion", "platform", "shapes", "shell"];
    let last = |is: &dyn Fn(usize) -> bool| (0..all.len()).rev().find(|i| is(*i));
    if let Some(at) = last(&|i| all[i] == "crates" && all.get(i + 1).is_some_and(|c| OURS.contains(c)) && matches!(all.get(i + 2), Some(&("src" | "tests" | "examples")))) {
        return from(at);
    }
    // Of the library of Rust, and of what others wrote: `registry/src/<where from>/<its name>/src/…`.
    if let Some(at) = last(&|i| all[i] == "library" && matches!(all.get(i + 1), Some(&("core" | "std" | "alloc")))) {
        return from(at);
    }
    last(&|i| all[i] == "registry" && all.get(i + 1) == Some(&"src")).filter(|i| i + 3 < all.len()).and_then(|i| from(i + 3))
}
/// `file.rs:12:5`, or without the column, as `crates/shell/src/file.rs:12`.
pub fn place(at: &str) -> Option<String> {
    let at = at.trim().trim_end_matches(':');
    let (front, n) = at.rsplit_once(':')?;
    number(n)?;
    match front.rsplit_once(':').filter(|(_, line)| number(line).is_some()) {
        Some((path, line)) => Some(format!("{}:{line}", file(path)?)),
        None => Some(format!("{}:{n}", file(front)?)),
    }
}
/// The name of a function of ours, or of the bindings to Windows. Those of the library only say that something was called.
fn function(name: &str) -> Option<String> {
    const OURS: [&str; 7] = ["ButterSmooth", "smooth_shell", "smooth_core", "smooth_platform", "smooth_compose", "smooth_motion", "smooth_shapes"];
    let name = name.trim();
    let first: String = name.trim_start_matches(['<', '&', '(']).chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let known = OURS.contains(&first.as_str()) || matches!(first.as_str(), "windows" | "windows_core");
    let plain = name.contains("::") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_:<>{}#&()[]*, $;=".contains(&b));
    if !known || !plain {
        return None;
    }
    // Without the number at the end, which is another one in every build.
    let name = name.rsplit_once("::h").filter(|(_, h)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit())).map_or(name, |x| x.0);
    Some(name.chars().take(110).collect())
}
/// `ntdll.dll+0x1a2b`: a part of the program or of Windows, and how far in. `fall.rs` gives no name to any other file.
fn spot(s: &str) -> Option<String> {
    let Some((name, at)) = s.split_once("+0x") else { return (s == "nowhere").then(|| s.into()) };
    let plain = (1..60).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let hex = (1..=8).contains(&at.len()) && at.bytes().all(|b| b.is_ascii_hexdigit());
    (plain && hex).then(|| s.into())
}
/// What went wrong, in words that are written here. A message can have anything in it: a path, a title, what somebody typed.
fn kind(message: &str) -> String {
    let said = message.lines().next().unwrap_or("");
    let numbers = || said.split(|c: char| !c.is_ascii_digit()).filter_map(number).take(2).map(String::from).collect::<Vec<_>>();
    let with = |words: &str| match &numbers()[..] {
        [a, b] => format!("{words} ({a}, {b})"),
        _ => words.into(),
    };
    // Those with numbers in them: only if they begin like that.
    for (begins, words) in [
        ("index out of bounds: the len is ", "index out of bounds: length and index"),
        ("range start index ", "range starts outside: start and length"),
        ("range end index ", "range ends outside: end and length"),
        ("slice index starts at ", "range ends before it starts: start and end"),
    ] {
        if said.starts_with(begins) {
            return with(words);
        }
    }
    for (begins, words) in [
        ("called `Option::unwrap()` on a `None` value", "unwrap on nothing"),
        ("attempt to add with overflow", "overflow while adding"),
        ("attempt to subtract with overflow", "overflow while subtracting"),
        ("attempt to multiply with overflow", "overflow while multiplying"),
        ("attempt to divide by zero", "division by zero"),
        ("attempt to calculate the remainder with a divisor of zero", "division by zero"),
        ("already borrowed", "already borrowed"),
        ("already mutably borrowed", "already borrowed"),
        ("RefCell already", "already borrowed"),
        ("internal error: entered unreachable code", "unreachable code"),
        ("assertion", "an assertion failed"),
        ("not implemented", "not implemented"),
        ("not yet implemented", "not implemented"),
        ("capacity overflow", "capacity overflow"),
        ("byte index ", "a text cut inside of a letter"),
        ("start byte index ", "a text cut inside of a letter"),
        ("end byte index ", "a text cut inside of a letter"),
        ("cannot access a Thread Local Storage value", "thread already over"),
    ] {
        if said.starts_with(begins) {
            return words.into();
        }
    }
    if said.contains("on an `Err` value") {
        let hr = said.match_indices("0x").find_map(|(i, _)| code(said.get(i..i + 10)?));
        return hr.map_or("unwrap on an error".into(), |c| format!("unwrap on an error, {c}"));
    }
    "a message that is left out here, as it could say anything".into()
}

// A crash.

/// What the program left behind when it went, already without anything that is somebody's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crash {
    pub version: Option<String>,
    /// `crates/shell/src/file.rs:12`, or the code Windows gave.
    pub place: String,
    pub kind: String,
    /// The innermost first.
    pub frames: Vec<String>,
    /// The program ended with it. Otherwise only a part of it did.
    pub ended: Option<String>,
}
/// Above the places a thread was in when Windows ended the program.
pub const STOPPED: &str = "stopped at";
/// The line that is written last, once the program really ends.
const ENDED: &str = "ended: ";
pub fn ended(how: &str) -> String {
    format!("\n{ENDED}{how}\n")
}
/// What whoever watches over the program notes when Windows ended it. `left`: what is there from a moment ago, if anything is.
pub fn stopped(end: u32, left: Option<&str>) -> String {
    let end = ended(&format!("0x{end:08X}"));
    match left {
        Some(l) if l.lines().any(|l| l.starts_with(ENDED)) => l.into(),
        Some(l) => format!("{l}{end}"),
        None => end,
    }
}

impl Crash {
    /// Out of `crash.txt`.
    pub fn read(text: &str) -> Option<Crash> {
        let ended = text.lines().rev().find_map(|l| l.strip_prefix(ENDED)).and_then(|e| if e == "panic" { Some(e.into()) } else { code(e) });
        let version = text.lines().next().and_then(|l| version(l.rsplit(' ').next()?));
        let panic = text.lines().enumerate().find_map(|(i, l)| Some((i, l.strip_prefix("panicked at ")?)));
        let Some((at, line)) = panic else {
            let place = ended.clone()?;
            // `fall.rs` has written down where it was. What Windows does to tell of a broken heap is always the same.
            let mut frames: Vec<String> = text.lines().skip_while(|l| *l != STOPPED).skip(1).map_while(|l| spot(l.trim().split_once(": ")?.1)).collect();
            let own = frames.iter().take_while(|f| f.starts_with("ntdll.dll+")).count();
            frames.drain(..own.saturating_sub(1));
            frames.truncate(FRAMES);
            return Some(Crash { version, place, kind: "stopped by windows".into(), frames, ended });
        };
        let message = text.lines().nth(at + 1).unwrap_or("");
        let mut frames: Vec<String> = vec![];
        let mut last = false;
        for l in text.lines().skip(at + 1) {
            let l = l.trim();
            if let Some(p) = l.strip_prefix("at ").filter(|_| last) {
                if let (Some(p), Some(f)) = (place(p), frames.last_mut()) {
                    f.push_str(&format!(" ({p})"));
                }
                last = false;
            } else if let Some((_, name)) = l.split_once(": ").filter(|(n, _)| number(n).is_some()) {
                if frames.len() == FRAMES {
                    break;
                }
                let name = function(name);
                last = name.is_some();
                frames.extend(name);
            }
        }
        // The hook that writes this is not where it happened.
        if let Some(own) = frames.iter().position(|f| f.contains("::run::{{closure}}")).filter(|i| *i < 2) {
            frames.drain(..=own);
        }
        Some(Crash { version, place: place(line).unwrap_or("somewhere".into()), kind: kind(message), frames, ended })
    }
    /// As short as it can be and still the same for everybody: `file.rs:12`.
    pub fn short(&self) -> &str {
        self.place.rsplit('/').next().unwrap_or(&self.place)
    }
    pub fn title(&self) -> String {
        format!("crash: {}", self.short())
    }
    fn mark(&self, own: &str) -> String {
        format!("{} {}", self.version.as_deref().unwrap_or(own), self.place)
    }
}

/// `report.json`: what somebody has been asked about already.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub about: VecDeque<String>,
}
impl Asked {
    /// Is it worth a question? Only if the program ended with it, in the version that runs now, and nobody was asked about that place.
    pub fn may(&self, c: &Crash, own: &str) -> bool {
        c.ended.is_some() && c.version.as_deref().is_none_or(|v| v == own) && !self.about.contains(&c.mark(own))
    }
    pub fn done(&mut self, c: &Crash, own: &str) {
        self.about.push_back(c.mark(own));
        while self.about.len() > ASKED {
            self.about.pop_front();
        }
    }
}

// What has gone wrong and was got over.

/// One of our own sentences, and a number. There is no way to put anything else into it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slip {
    what: String,
    code: Option<i32>,
    times: u32,
    /// Minutes after the start.
    at: u64,
}
static SLIPS: Mutex<(Option<Instant>, Vec<Slip>)> = Mutex::new((None, vec![]));
const KEPT: usize = 6;

fn keep(all: &mut Vec<Slip>, s: Slip) {
    let times = all.iter().position(|o| o.what == s.what && o.code == s.code).map_or(0, |i| all.remove(i).times);
    all.push(Slip { times: times + 1, ..s });
    if all.len() > KEPT {
        all.remove(0);
    }
}
fn slipped(what: String, code: Option<i32>) {
    // Also called while a panic is on its way, so it waits for nobody.
    if let Ok(mut s) = SLIPS.try_lock() {
        let at = s.0.get_or_insert_with(Instant::now).elapsed().as_secs() / 60;
        keep(&mut s.1, Slip { what, code, times: 0, at });
    }
}
/// The program runs from now on.
pub fn begin() {
    if let Ok(mut s) = SLIPS.lock() {
        s.0 = Some(Instant::now());
    }
}
pub fn slip(what: &'static str, code: Option<i32>) {
    slipped(what.into(), code);
}
/// A part of the program ended at this place in the code.
pub fn slip_at(path: &str, line: u32) {
    slipped(format!("a thread ended at {}", place(&format!("{path}:{line}")).unwrap_or("a place elsewhere".into())), None);
}
/// All of them, and for how many minutes the program runs.
pub fn slips() -> (Vec<Slip>, u64) {
    SLIPS.lock().map(|s| (s.1.clone(), s.0.map_or(0, |t| t.elapsed().as_secs() / 60))).unwrap_or_default()
}
impl Slip {
    fn line(&self) -> String {
        let code = self.code.map_or(String::new(), |c| format!(", 0x{c:08X}"));
        let times = if self.times > 1 { format!(", {} times", self.times) } else { String::new() };
        format!("- after {} min: {}{code}{times}", self.at, self.what)
    }
}

// The report.

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub size: (i32, i32),
    pub scale: f32,
    pub hz: Option<u32>,
}
/// All there is in a report besides what somebody writes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub version: &'static str,
    /// How it was built.
    pub build: &'static str,
    /// The number of Windows, and what comes after the dot.
    pub windows: (u32, u32),
    pub screens: Vec<Screen>,
    /// One of `theme::ALL`, or something else.
    pub theme: String,
    pub dark: bool,
    /// Words from our own settings, never what somebody typed there.
    pub bar: Vec<String>,
    pub language: &'static str,
    pub processor: String,
    pub graphics: Vec<String>,
    /// In bytes.
    pub memory: u64,
    pub minutes: u64,
    pub slips: Vec<Slip>,
}
impl Facts {
    /// Exactly what is shown and what is sent.
    pub fn text(&self, crash: Option<&Crash>) -> String {
        let mut v = vec![];
        if let Some(c) = crash {
            v.push(format!("crash: {}, {}", c.place, c.kind));
            if let Some(e) = c.ended.as_ref().filter(|e| **e != c.place && *e != "panic") {
                v.push(format!("ended with: {e}"));
            }
            v.extend(c.frames.iter().map(|f| format!("- {f}")));
        }
        v.push(format!("buttersmooth: {} ({})", self.version, self.build));
        v.push(format!("windows: {}.{}", self.windows.0, self.windows.1));
        let screen = |s: &Screen| {
            let hz = s.hz.map_or(String::new(), |h| format!(" {h} Hz"));
            format!("{}x{} at {}%{hz}", s.size.0, s.size.1, (s.scale * 100.0).round())
        };
        v.push(format!("screens: {}", self.screens.iter().map(screen).collect::<Vec<_>>().join(", ")));
        let theme = crate::theme::ALL.iter().find(|t| t.id == self.theme).map_or("other", |t| t.id);
        v.push(format!("theme: {theme}, {}", if self.dark { "dark" } else { "light" }));
        let plain = |w: &&String| w.len() < 24 && w.bytes().all(|b| b.is_ascii_alphanumeric());
        v.push(format!("bar: {}", self.bar.iter().filter(plain).cloned().collect::<Vec<_>>().join(", ")));
        v.push(format!("language: {}", self.language));
        let named = |s: &String| Some(part(s)).filter(|p| !p.is_empty()).unwrap_or("other".into());
        v.push(format!("processor: {}", named(&self.processor)));
        v.push(format!("graphics: {}", self.graphics.iter().map(named).collect::<Vec<_>>().join(", ")));
        v.push(format!("memory used: {} MB, running for {} min", self.memory / 1_000_000, self.minutes));
        if !self.slips.is_empty() {
            v.push("errors:".into());
            v.extend(self.slips.iter().map(Slip::line));
        }
        v.join("\n")
    }
}

/// What goes to the page of GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub address: String,
    /// All of it, to be copied.
    pub whole: String,
    /// There was no room for all of it in the address: whoever opens it needs the copy, too.
    pub cut: bool,
}
const PASTE: &str = "(too long for a link. the whole report is on your clipboard, paste it here with ctrl+v)";

fn escaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.replace("\r\n", "\n").bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' | b'/' | b',' => out.push(b as char),
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
fn title(what: &str) -> String {
    let line = what.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if line.chars().count() <= TITLE {
        return line.into();
    }
    let cut: String = line.chars().take(TITLE).collect();
    let words = cut.rsplit_once(' ').map_or(cut.as_str(), |x| x.0);
    format!("{}…", words.trim_end_matches([',', '.', ' ']))
}
fn address(title: &str, fields: [&str; 3]) -> String {
    let mut a = format!("https://github.com/{}/issues/new?template={FORM}", crate::release::REPO);
    for (name, s) in ["title"].iter().chain(&FIELDS).zip([title].into_iter().chain(fields)).filter(|x| !x.1.is_empty()) {
        a.push_str(&format!("&{name}={}", escaped(s)));
    }
    a
}
/// `details`: the technical part, or nothing if somebody leaves it out.
pub fn letter(what: &str, doing: &str, details: &str, crash: Option<&Crash>) -> Letter {
    filled(&crash.map_or_else(|| title(what.trim()), Crash::title), [what, doing, details])
}
/// Where somebody can write who has no account at GitHub, or who does not want everybody to read it.
pub const CONTACT: &str = "hello@buttersmooth.app";
/// About something an assistant has said. `by`: which one, `said`: its words, or nothing if somebody leaves them out.
pub fn about_answer(what: &str, by: &str, said: &str) -> Letter {
    let said = if said.is_empty() { String::new() } else { format!("{by} said:\n{}", said.trim()) };
    filled(&title(&format!("answer of {by}: {}", what.trim())), [what, "", &said])
}
/// The same to our own address, in the program somebody writes mails with.
pub fn mailed(what: &str, by: &str, said: &str) -> Letter {
    let l = about_answer(what, by, said);
    let to = |body: &str| {
        let safe = |s: &str| escaped(&s.replace("\r\n", "\n").replace('\n', "\u{1}")).replace('+', "%20").replace("%01", "%0D%0A");
        format!("mailto:{CONTACT}?subject={}&body={}", safe(&title(&format!("answer of {by}: {}", what.trim()))), safe(body))
    };
    let all = to(&l.whole);
    let cut = all.len() > LONGEST;
    Letter { address: if cut { to(PASTE) } else { all }, whole: l.whole, cut }
}
fn filled(title: &str, [what, doing, details]: [&str; 3]) -> Letter {
    let (what, doing) = (what.trim(), doing.trim());
    let parts = [("what happened", what), ("what i was doing", doing), ("the technical bit", details)];
    let whole = parts.iter().filter(|p| !p.1.is_empty()).map(|(n, s)| format!("{n}:\n{s}")).collect::<Vec<_>>().join("\n\n");
    let fits = |a: &String| a.len() <= LONGEST;
    let all = address(title, [what, doing, details]);
    if fits(&all) {
        return Letter { address: all, whole, cut: false };
    }
    // What somebody wrote goes before what the computer says about itself.
    let instead = if details.is_empty() { "" } else { PASTE };
    let words = Some(address(title, [what, doing, instead])).filter(|a| fits(a) && !details.is_empty());
    Letter { address: words.unwrap_or_else(|| address(title, [PASTE, "", ""])), whole, cut: true }
}
/// The reports with this title that are there already.
pub fn known(c: &Crash) -> String {
    format!("https://github.com/{}/issues?q={}", crate::release::REPO, escaped(&format!("is:issue in:title \"{}\"", c.short())))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Things that belong to somebody. None of them may ever come out.
    const PRIVATE: [&str; 14] = [
        "Zorglub",
        "zorglub",
        "DESKTOP-Z0RG",
        "zorglub@example.org",
        "Declaration of taxes",
        "taxes.docx",
        "MyHomeWifi",
        "hunter2",
        "sk-live-51H8",
        "Discord",
        "Users",
        "bank.example",
        "correct horse",
        "C:\\",
    ];
    fn clean(s: &str) {
        for p in PRIVATE {
            assert!(!s.contains(p), "{p} came out: {s}");
        }
        assert!(!s.contains('@') || s.contains(" @ "), "{s}");
    }
    fn panic(at: &str, message: &str, trace: &str) -> String {
        format!("ButterSmooth 0.1.0\npanicked at {at}:\n{message}\n{trace}\n{}", ended("panic"))
    }
    const TRACE: &str = r"   0: ButterSmooth::run::{{closure}}
             at C:\Users\Zorglub\code\smooth\crates\shell\src\main.rs:215:9
   1: std::panicking::panic_with_hook
             at /rustc/abc/library/std/src/panicking.rs:833:13
   2: core::option::unwrap_failed
   3: smooth_core::config::Bar::row::h0123456789abcdef
             at C:\Users\Zorglub\code\smooth\crates\core\src\config.rs:88:14
   4: Zorglub::secret::key
             at C:\Users\Zorglub\taxes.docx:1:1
   5: <ButterSmooth::app::App as windows_core::Interface>::call
             at C:\Users\Zorglub\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows-core-0.62.2\src\interface.rs:12:3
   6: zorglub@example.org";

    #[test]
    fn a_trace_says_where_and_not_whose() {
        let c = Crash::read(&panic(r"C:\Users\Zorglub\code\smooth\crates\shell\src\views\bar.rs:123:45", "called `Option::unwrap()` on a `None` value", TRACE)).unwrap();
        assert_eq!((c.place.as_str(), c.title().as_str(), c.kind.as_str()), ("crates/shell/src/views/bar.rs:123", "crash: bar.rs:123", "unwrap on nothing"));
        assert_eq!((c.version.as_deref(), c.ended.as_deref()), (Some("0.1.0"), Some("panic")));
        assert_eq!(c.frames, ["smooth_core::config::Bar::row (crates/core/src/config.rs:88)", "<ButterSmooth::app::App as windows_core::Interface>::call (windows-core-0.62.2/src/interface.rs:12)"]);
        clean(&Facts::default().text(Some(&c)));
        clean(&known(&c));
    }
    #[test]
    fn a_message_never_comes_out() {
        let odd = PRIVATE.join(" ");
        for m in [
            odd.clone(),
            format!("called `Result::unwrap()` on an `Err` value: Os {{ code: 2, message: {odd:?} }}"),
            format!("byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `{odd}`"),
            format!("assertion `left == right` failed: {odd}\n  left: {odd:?}\n right: 1"),
            format!("index out of bounds: {odd}"),
            format!("\n{odd}"),
            format!("panicked at {odd}:1:1"),
        ] {
            for at in [r"crates\core\src\edit.rs:7:1", r"C:\Users\Zorglub\taxes.docx:1:1", r"C:\Users\Zorglub\DESKTOP-Z0RG\x.rs:1:1", r"\\DESKTOP-Z0RG\crates\Zorglub\src\x.rs:4:4", &odd] {
                let c = Crash::read(&panic(at, &m, &format!("  0: {odd}\n   at {odd}\n  1: ButterSmooth::{odd}\n     at {odd}"))).unwrap();
                clean(&format!("{:?} {} {}", c, Facts::default().text(Some(&c)), known(&c)));
            }
        }
        // Whatever is written over the first line and the last.
        let c = Crash::read(&format!("{odd}\npanicked at {odd}\n{odd}\nended: {odd}")).unwrap();
        clean(&format!("{c:?}"));
        assert_eq!((c.version, c.ended, c.place.as_str()), (None, None, "somewhere"));
        assert_eq!(Crash::read(&odd), None);
        assert_eq!(Crash::read(""), None);
    }
    #[test]
    fn what_a_message_may_say() {
        assert_eq!(kind("index out of bounds: the len is 3 but the index is 7"), "index out of bounds: length and index (3, 7)");
        assert_eq!(kind("called `Result::unwrap()` on an `Err` value: Error { code: HRESULT(0x887A0005), message: \"x\" }"), "unwrap on an error, 0x887A0005");
        assert_eq!(kind("called `Result::unwrap()` on an `Err` value: 0xé"), "unwrap on an error");
    }
    #[test]
    fn facts_are_only_what_is_known() {
        let odd = PRIVATE.join(" ");
        let f = Facts {
            version: "0.7.0",
            build: "release",
            windows: (26200, 1234),
            screens: vec![Screen { size: (2560, 1440), scale: 1.5, hz: Some(165) }, Screen { size: (1920, 1080), scale: 1.0, hz: None }],
            theme: odd.clone(),
            dark: true,
            bar: vec!["Bottom".into(), odd.clone(), "Status".into(), "C:\\Users\\Zorglub".into()],
            language: "fr",
            processor: format!("{odd} AMD Ryzen 7 7800X3D 8-Core Processor {odd}"),
            graphics: vec!["NVIDIA GeForce RTX 4070 SUPER".into(), odd.clone(), "Intel(R) UHD Graphics 770".into()],
            memory: 123_000_000,
            minutes: 42,
            slips: vec![],
        };
        let t = f.text(None);
        clean(&t);
        assert_eq!(
            t,
            "buttersmooth: 0.7.0 (release)\nwindows: 26200.1234\nscreens: 2560x1440 at 150% 165 Hz, 1920x1080 at 100%\ntheme: other, dark\nbar: Bottom, Status\nlanguage: fr\nprocessor: AMD Ryzen 7 7800X3D 8-Core Processor\ngraphics: NVIDIA GeForce RTX 4070 SUPER, other, Intel(R) UHD Graphics 770\nmemory used: 123 MB, running for 42 min"
        );
        assert_eq!(part("12th Gen Intel(R) Core(TM) i7-12700K @ 3.60GHz"), "12th Gen Intel(R) Core(TM) i7-12700K @ 3.60GHz");
    }
    #[test]
    fn slips_are_counted_and_few() {
        let mut all = vec![];
        let one = |what: &str, code| Slip { what: what.into(), code, times: 0, at: 3 };
        for _ in 0..3 {
            keep(&mut all, one("the graphics device was lost", Some(0x887A_0005_u32 as i32)));
        }
        assert_eq!((all.len(), all[0].line().as_str()), (1, "- after 3 min: the graphics device was lost, 0x887A0005, 3 times"));
        (0..20).for_each(|n| keep(&mut all, one("x", Some(n))));
        assert_eq!(all.len(), KEPT);
        slip_at(r"C:\Users\Zorglub\taxes.docx", 3);
        slip_at(r"C:\Users\Zorglub\s\crates\platform\src\tray.rs", 3);
        let (all, _) = slips();
        all.iter().for_each(|s| clean(&s.line()));
        assert!(all.iter().any(|s| s.what == "a thread ended at crates/platform/src/tray.rs:3"));
    }
    #[test]
    fn nobody_is_asked_twice() {
        let c = Crash::read(&panic(r"crates\shell\src\app.rs:9:1", "x", "")).unwrap();
        let mut a = Asked::default();
        assert!(a.may(&c, "0.1.0") && !a.may(&c, "0.1.1"), "it may be mended by now");
        assert!(!a.may(&Crash { ended: None, ..c.clone() }, "0.1.0"), "the program went on");
        a.done(&c, "0.1.0");
        assert!(!a.may(&c, "0.1.0") && a.may(&Crash { place: "crates/shell/src/app.rs:10".into(), ..c.clone() }, "0.1.0"));
        (0..200).for_each(|_| a.done(&c, "0.1.0"));
        assert_eq!(a.about.len(), ASKED);
    }
    #[test]
    fn windows_can_end_it_too() {
        let c = Crash::read(&stopped(0xC000_0005, None)).unwrap();
        assert_eq!((c.title().as_str(), c.version.clone()), ("crash: 0xC0000005", None));
        assert!(Asked::default().may(&c, "0.1.0"));
        // A panic that could not get out: the place is still known.
        let left = "ButterSmooth 0.1.0\npanicked at crates\\shell\\src\\win.rs:5:1:\nnot implemented\n";
        let c = Crash::read(&stopped(0xC000_0409, Some(left))).unwrap();
        assert_eq!((c.short(), c.ended.as_deref()), ("win.rs:5", Some("0xC0000409")));
        assert!(Facts::default().text(Some(&c)).contains("ended with: 0xC0000409"));
        let whole = format!("{left}{}", ended("panic"));
        assert_eq!(stopped(0xC000_0005, Some(&whole)), whole);
    }
    #[test]
    fn windows_leaves_the_places_it_was_in() {
        let left = "ButterSmooth 0.3.0\nstopped at\n  00: ntdll.dll+0x1\n  01: ntdll.dll+0x2f\n  02: Windows.Media.MediaControl.dll+0x1b463\n  03: other+0x7\n  04: ButterSmooth.exe+0xabc\n";
        let c = Crash::read(&stopped(0xC000_0374, Some(left))).unwrap();
        assert_eq!(c.frames, ["ntdll.dll+0x2f", "Windows.Media.MediaControl.dll+0x1b463", "other+0x7", "ButterSmooth.exe+0xabc"]);
        assert_eq!((c.title().as_str(), c.version.as_deref()), ("crash: 0xC0000374", Some("0.3.0")));
        let t = Facts::default().text(Some(&c));
        assert!(t.contains("- Windows.Media.MediaControl.dll+0x1b463"), "{t}");
        // Whatever else is there is not ours, and nothing after it is read.
        for odd in [r"C:\Users\Zorglub\a.dll+0x1", "Zorglub's taxes+0x1", "a.dll+0xZorglub", "a.dll", ""] {
            let c = Crash::read(&stopped(0xC000_0005, Some(&format!("ButterSmooth 0.3.0\nstopped at\n  00: {odd}\n  01: b.dll+0x1\n")))).unwrap();
            assert!(c.frames.is_empty(), "{odd}: {:?}", c.frames);
        }
    }
    fn field(address: &str, name: &str) -> Option<String> {
        let v = address.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{name}=")))?;
        let b = v.replace('+', " ").into_bytes();
        let (mut out, mut i) = (vec![], 0);
        while i < b.len() {
            if b[i] == b'%' {
                out.push(u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap(), 16).unwrap());
                i += 3;
            } else {
                out.push(b[i]);
                i += 1;
            }
        }
        Some(String::from_utf8(out).unwrap())
    }
    #[test]
    fn the_address_fills_the_form() {
        let (what, doing) = ("La barre a disparu & l'écran #2 est noir + vide ?\r\nDeux fois.", "je branchais 100% d'un écran");
        let l = letter(what, doing, "windows: 26200.1\nbar: Bottom", None);
        assert!(!l.cut && l.address.is_ascii() && l.address.starts_with("https://github.com/xammen/ButterSmooth/issues/new?template=bug.yml&title="));
        assert_eq!(field(&l.address, "title").unwrap(), "La barre a disparu & l'écran #2 est noir + vide ?");
        assert_eq!(field(&l.address, "what").unwrap(), what.replace("\r\n", "\n"));
        assert_eq!((field(&l.address, "doing").unwrap().as_str(), field(&l.address, "details").unwrap().as_str()), (doing, "windows: 26200.1\nbar: Bottom"));
        // Left out it is nowhere.
        let l = letter(what, "", "", None);
        assert!(field(&l.address, "details").is_none() && field(&l.address, "doing").is_none() && !l.whole.contains("technical"));
        assert_eq!(letter("", "", "", None).address, "https://github.com/xammen/ButterSmooth/issues/new?template=bug.yml");
    }
    #[test]
    fn what_is_too_long_is_copied() {
        let details = "x: é\n".repeat(400);
        let l = letter("It hangs", "Nothing", &details, None);
        assert!(l.cut && l.address.len() <= LONGEST && l.whole.contains(&details));
        assert_eq!((field(&l.address, "what").as_deref(), field(&l.address, "details").as_deref()), (Some("It hangs"), Some(PASTE)));
        for (what, details) in [("é".repeat(5000), details.as_str()), ("é ".repeat(5000), "")] {
            let l = letter(&what, &what, details, None);
            assert!(l.cut && l.address.len() <= LONGEST && l.whole.contains(what.trim()));
            assert_eq!(field(&l.address, "what").as_deref(), Some(PASTE));
        }
        assert!(title(&"word ".repeat(40)).chars().count() <= TITLE + 1);
    }
    #[test]
    fn an_answer_can_be_reported() {
        let (what, said) = ("C'est dangereux & faux", "Mix it with 100% bleach.\r\nThen + wait?");
        let l = about_answer(what, "ChatGPT, GPT-5.6", said);
        assert_eq!(field(&l.address, "title").unwrap(), "answer of ChatGPT, GPT-5.6: C'est dangereux & faux");
        assert_eq!(field(&l.address, "details").unwrap(), "ChatGPT, GPT-5.6 said:\nMix it with 100% bleach.\nThen + wait?");
        assert!(!l.cut && l.whole.contains(what) && l.whole.contains("bleach"));
        let m = mailed(what, "ChatGPT, GPT-5.6", said);
        assert!(m.address.starts_with("mailto:hello@buttersmooth.app?subject=answer%20of%20ChatGPT") && !m.cut && !m.address.contains('+'));
        // A mail knows no plus for a space, and wants both signs for the end of a line.
        assert_eq!(field(&m.address, "body").unwrap(), l.whole.replace("\r\n", "\n").replace('\n', "\r\n"));
        // Left out it is nowhere, and what is too long is on the clipboard.
        assert!(!about_answer(what, "Claude", "").whole.contains("said") && !mailed(what, "Claude", "").address.contains("said"));
        let m = mailed(what, "Claude", &"é ".repeat(3000));
        assert!(m.cut && m.address.len() <= LONGEST && m.whole.contains(what));
        assert_eq!(field(&m.address, "body").as_deref(), Some(PASTE));
    }
    #[test]
    fn the_form_has_these_fields() {
        let form = include_str!("../../../.github/ISSUE_TEMPLATE/bug.yml");
        for f in FIELDS {
            assert!(form.lines().any(|l| l.trim() == format!("id: {f}")), "{f}");
        }
    }
}
