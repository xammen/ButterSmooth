// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Picking up where one left off: what is noted about the open windows, what never is, and when somebody is asked whether
//! they want them back. Bringing them back is in `putback.rs`, where they go in `places.rs`, and the same with a name in
//! `spaces.rs`.
use crate::places::{Place, Screen, Stands};
use serde::{Deserialize, Serialize};

/// How something is opened again. Only what is known for sure: a wrong document is worse than none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Opens {
    /// As the bar starts it.
    #[default]
    App,
    /// A folder in Explorer.
    Folder(String),
    /// A document, in the program it was open in.
    File(String),
    /// A terminal in this folder.
    Terminal(String),
}

/// A window as it is written down. Its title is not: only a number for each of its words, to tell two windows of one
/// program apart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Noted {
    /// The app as the bar knows it, and what it is called.
    pub app: String,
    pub name: String,
    /// The program itself, for documents and for apps that are in no list.
    pub exe: String,
    pub opens: Opens,
    pub words: Vec<u32>,
    /// Somebody chose the app for a workspace while it was not open: then it opens wherever it likes.
    pub place: Option<Place>,
    /// Its size cannot be changed, as with the picture some programs show while they start.
    pub fixed: bool,
}

/// All windows at one moment, front to back, and the screens they were on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    /// Seconds since 1970.
    pub at: i64,
    pub screens: Vec<Screen>,
    pub windows: Vec<Noted>,
}
impl Arrangement {
    /// Its apps, each once, in the order they first come up.
    pub fn apps(&self) -> Vec<&Noted> {
        apps(self.windows.iter())
    }
}
fn apps<'a>(all: impl Iterator<Item = &'a Noted>) -> Vec<&'a Noted> {
    let mut out: Vec<&Noted> = vec![];
    for w in all {
        if !out.iter().any(|o| o.app == w.app) {
            out.push(w);
        }
    }
    out
}

/// An open window, as Windows describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub app: String,
    pub name: String,
    pub exe: String,
    pub title: String,
    pub place: Place,
    pub fixed: bool,
    /// It has rights we do not have.
    pub elevated: bool,
    pub game: bool,
    /// What Explorer shows in it.
    pub folder: Option<String>,
    /// Files it may have open, all of which exist: from its command line and from the list of recent documents.
    pub files: Vec<String>,
}

/// Why a window is not written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Somebody said so.
    Chosen,
    /// Nobody is meant to know about it afterwards.
    Private,
    /// It keeps passwords.
    Vault,
    Rights,
    Game,
    /// A setup, or something that was started from a folder for passing things.
    Passing,
    /// A part of Windows nobody works in.
    Windows,
}

/// The name of a program, in small letters and without its ending.
fn stem(exe: &str) -> String {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_string()
}
const VAULTS: [&str; 17] = [
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "protonpass",
    "nordpass",
    "enpass",
    "roboform",
    "keeper",
    "passwarden",
    "stickypassword",
    "padloc",
    "buttercup",
    "authy",
    "keeweb",
];
const BROWSERS: [&str; 17] =
    ["chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "arc", "zen", "librewolf", "waterfox", "floorp", "thorium", "chromium", "iexplore", "tor", "duckduckgo"];
/// They know themselves what they had open, and would open a document they are given beside it.
const REMEMBERS: [&str; 25] = [
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "vscodium",
    "codium",
    "zed",
    "sublime_text",
    "notepad",
    "notepad++",
    "idea64",
    "pycharm64",
    "webstorm64",
    "rider64",
    "clion64",
    "goland64",
    "phpstorm64",
    "rustrover64",
    "studio64",
    "slack",
    "discord",
    "obsidian",
    "teams",
    "ms-teams",
    "spotify",
];
const TERMINALS: [&str; 7] = ["windowsterminal", "wt", "cmd", "powershell", "pwsh", "conhost", "openconsole"];
/// A browser: it brings back its own pages, so it is opened once, and nothing is noted of what it shows.
pub fn browser(exe: &str) -> bool {
    BROWSERS.contains(&stem(exe).as_str())
}
/// Its title says what runs in it, and never which document it is about.
pub fn terminal(exe: &str) -> bool {
    TERMINALS.contains(&stem(exe).as_str())
}
/// Started once, it opens all it had.
pub fn remembers(exe: &str) -> bool {
    browser(exe) || REMEMBERS.contains(&stem(exe).as_str())
}
fn vault(s: &Seen) -> bool {
    let (exe, app) = (stem(&s.exe), s.app.to_lowercase());
    VAULTS.iter().any(|v| exe.starts_with(v) || app.contains(v))
}
/// What browsers write into the title of a window that is to leave no trace. Chrome does not, but nothing is noted of the
/// title of a browser anyway, and it does not bring such windows back.
fn private(title: &str) -> bool {
    const SAYS: [&str; 26] = [
        "inprivate",
        "incognito",
        "tor browser",
        "private browsing",
        "navigation privée",
        "navigation privee",
        "tryb prywatny",
        "prywatne",
        "privates fenster",
        "privater modus",
        "inkognito",
        "navegación privada",
        "incógnito",
        "navigazione anonima",
        "navigazione privata",
        "finestra anonima",
        "navegação privativa",
        "navegação privada",
        "navegação anônima",
        "anônima",
        "приватный просмотр",
        "приватное",
        "инкогнито",
        "隐私浏览",
        "隐私窗口",
        "无痕",
    ];
    let t = title.to_lowercase();
    SAYS.iter().any(|s| t.contains(s))
}
fn passing(exe: &str) -> bool {
    let (path, name) = (exe.to_lowercase(), stem(exe));
    path.contains("\\temp\\") || ["setup", "install", "uninst", "unins0", "update"].iter().any(|s| name.starts_with(s) || name.ends_with(s))
}

/// Why this window is left out, or `None` if it may be written down. `without`: apps somebody has chosen.
pub fn left_out(s: &Seen, without: &[String]) -> Option<Why> {
    match () {
        _ if s.app.is_empty() || without.iter().any(|a| a.eq_ignore_ascii_case(&s.app)) => Some(Why::Chosen),
        _ if vault(s) => Some(Why::Vault),
        _ if (browser(&s.exe) || s.exe.is_empty()) && private(&s.title) => Some(Why::Private),
        _ if s.elevated => Some(Why::Rights),
        _ if s.game || s.app.starts_with("steam:") => Some(Why::Game),
        _ if passing(&s.exe) => Some(Why::Passing),
        _ if matches!(stem(&s.exe).as_str(), "taskmgr" | "systemsettings" | "lockapp" | "consent" | "werfault") => Some(Why::Windows),
        _ => None,
    }
}

/// A number for each word that says something: enough to compare titles, and no title is written down.
pub fn words(title: &str) -> Vec<u32> {
    let mut out: Vec<u32> = vec![];
    for w in title.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2) {
        let h = w.to_lowercase().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
        if !out.contains(&h) && out.len() < 12 {
            out.push(h);
        }
    }
    out
}

/// The file this window shows, if its title says so: by its whole name, or without the ending where that comes first.
fn shown<'a>(title: &str, files: &'a [String]) -> Option<&'a String> {
    let t = title.to_lowercase();
    files.iter().find(|f| {
        let name = f.rsplit('\\').next().unwrap_or(f).to_lowercase();
        let Some((stem, ext)) = name.rsplit_once('.') else { return false };
        // Opening one of these would run it.
        let runs = ["exe", "bat", "cmd", "com", "ps1", "vbs", "js", "jse", "wsf", "msi", "lnk", "url", "scr", "reg", "hta", "jar", "pif", "msc", "cpl"].contains(&ext);
        let first = || stem.chars().count() > 2 && t.strip_prefix(stem).is_some_and(|r| r.starts_with(" - ") || r.starts_with(" – ") || r.starts_with(" — ") || r.starts_with(" * ") || r.is_empty());
        !runs && (t.contains(&name) || first())
    })
}
/// A title that is nothing but a folder, as terminals can be told to have.
fn folder_in(title: &str) -> Option<&str> {
    let t = title.trim();
    let disk = t.as_bytes().get(..3).is_some_and(|b| b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\');
    (disk && !t.to_lowercase().ends_with(".exe") && !t.contains(['"', '|', '<', '>', '*', '?'])).then_some(t)
}

/// What is written down about a window, or `None` if nothing may be.
pub fn note(s: &Seen, without: &[String]) -> Option<Noted> {
    if left_out(s, without).is_some() {
        return None;
    }
    let exe = stem(&s.exe);
    let opens = match () {
        _ if exe == "explorer" => s.folder.clone().map_or(Opens::App, Opens::Folder),
        _ if remembers(&s.exe) => Opens::App,
        _ if terminal(&s.exe) => folder_in(&s.title).map_or(Opens::App, |f| Opens::Terminal(f.into())),
        _ => shown(&s.title, &s.files).map_or(Opens::App, |f| Opens::File(f.clone())),
    };
    let words = if browser(&s.exe) { vec![] } else { words(&s.title) };
    Some(Noted { app: s.app.clone(), name: s.name.clone(), exe: s.exe.clone(), opens, words, place: Some(s.place), fixed: s.fixed })
}

/// When Windows shuts down it closes one program after the other, and we may be the last to hear of it. What was closed so
/// shortly before the end was there until then.
pub const ENDING: i64 = 15;

/// The windows of now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Journal {
    pub screens: Vec<Screen>,
    pub open: Vec<(isize, Noted)>,
    closed: Vec<(i64, Noted)>,
}
impl Journal {
    /// `list`: what can be seen now, front to back. `elsewhere`: whether a window that cannot is on another desktop, and
    /// therefore still there. Returns what is gone.
    pub fn update(&mut self, now: i64, screens: Vec<Screen>, list: Vec<(isize, Noted)>, elsewhere: impl Fn(isize) -> bool) -> Vec<(isize, Noted)> {
        self.screens = screens;
        let mut gone = vec![];
        let mut open = list;
        for (h, w) in std::mem::take(&mut self.open) {
            if open.iter().any(|o| o.0 == h) {
                continue;
            }
            if elsewhere(h) {
                open.push((h, w));
            } else {
                gone.push((h, w));
            }
        }
        self.open = open;
        self.closed.retain(|c| now - c.0 <= ENDING);
        self.closed.extend(gone.iter().map(|g| (now, g.1.clone())));
        gone
    }
    pub fn arrangement(&self, now: i64) -> Arrangement {
        Arrangement { at: now, screens: self.screens.clone(), windows: self.open.iter().map(|o| o.1.clone()).collect() }
    }
    /// The same when somebody signs out or shuts down.
    pub fn ending(&self, now: i64) -> Arrangement {
        let mut a = self.arrangement(now);
        a.windows.extend(self.closed.iter().filter(|c| now - c.0 <= ENDING).map(|c| c.1.clone()));
        a
    }
}

/// What somebody did when they were asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// They let it pass, or began to work.
    Passed,
}
/// What it has learnt from the answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Learn {
    /// How often in a row it was not wanted; letting it pass counts for half.
    halves: u32,
    /// So many chances go by without a question.
    pub skip: u32,
}
impl Learn {
    pub fn answered(&mut self, a: Answer) {
        self.halves = match a {
            Answer::Yes => 0,
            Answer::No => self.halves + 2,
            Answer::Passed => self.halves + 1,
        }
        .min(10);
        // One no, and the next time is left out; two, and the next three; and so on up to a month of them.
        self.skip = if a == Answer::Yes { 0 } else { (1 << (self.halves / 2)) - 1 };
    }
    /// There is something to offer. Says whether to do so, once for each chance.
    pub fn may_ask(&mut self) -> bool {
        let yes = self.skip == 0;
        self.skip = self.skip.saturating_sub(1);
        yes
    }
}

/// What is kept from one day to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The sign-in all this belongs to.
    pub session: String,
    pub now: Arrangement,
    /// How it was when the last session ended.
    pub before: Option<Arrangement>,
    pub learn: Learn,
}
impl Kept {
    /// Somebody has signed in, or only this program has begun again. `true`: there is something of before to come back to.
    pub fn begin(&mut self, session: &str) -> bool {
        if self.session == session || session.is_empty() {
            return false;
        }
        // Windows did not say then which one it was. It may well be this one, and nobody is asked on a guess.
        let known = !self.session.is_empty();
        self.session = session.into();
        if !known {
            return false;
        }
        let was = std::mem::take(&mut self.now);
        // Nothing was open at the end, perhaps because the computer was only on for a moment. Then what was before that is
        // no longer where anybody left off either.
        self.before = (!was.windows.is_empty()).then_some(was);
        self.before.is_some()
    }
}

/// So long after the start nobody is asked yet, and so long nothing new may have appeared: Windows and the programs that
/// begin with it open their windows by themselves, and none is to be there twice.
const FIRST: f32 = 6.0;
const QUIET: f32 = 5.0;
/// If it is never quiet, somebody is at work.
const LATEST: f32 = 150.0;
/// With fewer windows it is no trouble to open them by hand.
pub const WORTH: usize = 2;
/// Nobody remembers what they did three weeks ago.
const STALE: i64 = 21 * 24 * 3600;

/// What it depends on whether to ask.
#[derive(Clone, Debug, Default)]
pub struct Chance<'a> {
    pub before: Option<&'a Arrangement>,
    pub now: i64,
    /// Seconds since we are here, and since the last window appeared.
    pub since: f32,
    pub quiet: f32,
    /// The apps of the windows that are open.
    pub open: Vec<&'a str>,
    /// A game, a video in full screen, somebody who sees this program for the first time.
    pub busy: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Look again in so many seconds.
    Wait(f32),
    Ask,
    Never,
}
/// Whether to ask now.
pub fn ask(c: &Chance) -> Verdict {
    let Some(b) = c.before.filter(|b| c.now - b.at < STALE && missing(b, &c.open).len() >= WORTH) else { return Verdict::Never };
    let there = b.windows.len() - missing(b, &c.open).len();
    if there * 2 > b.windows.len() {
        // Most of it has come back by itself.
        return Verdict::Never;
    }
    if c.since > LATEST {
        return Verdict::Never;
    }
    let left = (FIRST - c.since).max(QUIET - c.quiet);
    if c.busy || left > 0.0 {
        return Verdict::Wait(left.max(0.5));
    }
    Verdict::Ask
}
/// The windows that are not open, by their number: of an app with three windows then and one now, two.
pub fn missing(b: &Arrangement, open: &[&str]) -> Vec<usize> {
    let mut there: Vec<&str> = open.to_vec();
    let mut out = vec![];
    for (i, w) in b.windows.iter().enumerate() {
        match there.iter().position(|a| *a == w.app) {
            Some(n) => _ = there.swap_remove(n),
            None => out.push(i),
        }
    }
    // One that opens all its windows by itself is there as soon as one of them is.
    out.retain(|i| !(remembers(&b.windows[*i].exe) && open.contains(&b.windows[*i].app.as_str())));
    out
}

/// Windows that went at about the same time.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub at: f32,
    pub noted: Noted,
    /// The program did not end the way programs do.
    pub crashed: bool,
}
/// So close to each other it was one thing that happened.
const TOGETHER: f32 = 2.5;
/// Whether several windows went at once without anybody closing them. Returns them.
pub fn crash(lost: &[Lost]) -> Vec<Noted> {
    let Some(last) = lost.iter().map(|l| l.at).reduce(f32::max) else { return vec![] };
    let all: Vec<Noted> = lost.iter().filter(|l| l.crashed && last - l.at <= TOGETHER).map(|l| l.noted.clone()).collect();
    if all.len() >= WORTH {
        all
    } else {
        vec![]
    }
}

/// Whether a program ended in this way because something was wrong in it: with memory or instructions, or with what it threw
/// and nobody caught. Closing its console is none of that, and neither is the -1 that some give when they are told to end.
pub fn crashed(code: u32) -> bool {
    const CONSOLE_CLOSED: u32 = 0xC000_013A;
    (0xC000_0000..0xF000_0000).contains(&code) && code != CONSOLE_CLOSED
}

/// So long after it has appeared a window may have come to the front by itself. Later somebody went there.
pub const PUSHY: f32 = 3.0;
/// Whether the keyboard goes back to where somebody was typing when a window that was opened for them came to the front.
/// `typed`: seconds since they last did something. `age`: since that window is there, `None` if it was there before.
pub fn give_back(was: isize, front: isize, age: Option<f32>, typed: f32) -> bool {
    was != 0 && was != front && age.is_some_and(|a| a < PUSHY) && typed < 2.0
}

/// Those of a list that stand where something can be seen of them.
pub fn on_show(a: &Arrangement) -> impl Iterator<Item = &Noted> {
    a.windows.iter().filter(|w| w.place.is_some_and(|p| p.stands != Stands::Minimised))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::places::area;

    pub fn seen(app: &str, exe: &str, title: &str) -> Seen {
        let place = Place { screen: 0, at: area(100, 100, 800, 600), ..Default::default() };
        Seen { app: app.into(), name: app.into(), exe: format!(r"C:\Program Files\{app}\{exe}.exe"), title: title.into(), place, ..Default::default() }
    }
    pub fn noted(app: &str) -> Noted {
        note(&seen(app, app, app), &[]).unwrap()
    }
    fn arranged(apps: &[&str]) -> Arrangement {
        Arrangement { at: 1000, windows: apps.iter().map(|a| noted(a)).collect(), ..Default::default() }
    }

    #[test]
    fn what_nobody_should_know_is_never_written_down() {
        let why = |s: Seen| left_out(&s, &["Diary".into()]);
        assert_eq!(why(seen("Diary", "diary", "Dear diary")), Some(Why::Chosen));
        assert_eq!(why(seen("Edge", "msedge", "Bank - [InPrivate] - Microsoft Edge")), Some(Why::Private));
        assert_eq!(why(seen("Firefox", "firefox", "Banque — Navigation privée de Mozilla Firefox")), Some(Why::Private));
        // In every language the program speaks.
        for t in [
            "Bank — Privater Modus von Mozilla Firefox",
            "Banco — Navegación privada de Mozilla Firefox",
            "Banca — Navigazione anonima di Mozilla Firefox",
            "Banco — Navegação privativa do Mozilla Firefox",
            "Bank — Mozilla Firefox (Tryb prywatny)",
            "Банк — Приватный просмотр Mozilla Firefox",
            "银行 — Mozilla Firefox 隐私浏览",
        ] {
            assert_eq!(why(seen("Firefox", "firefox", t)), Some(Why::Private), "{t}");
        }
        assert_eq!(why(seen("1Password", "1Password", "All Vaults")), Some(Why::Vault));
        assert_eq!(why(seen("KeePassXC", "KeePassXC", "secrets.kdbx - KeePassXC")), Some(Why::Vault));
        assert_eq!(why(seen("8bitSolutions.Bitwarden_abc!App", "Shell", "x")), Some(Why::Vault), "from the store, by its id");
        assert_eq!(why(Seen { elevated: true, ..seen("Regedit", "regedit", "Registry") }), Some(Why::Rights));
        assert_eq!(why(Seen { game: true, ..seen("Doom", "doom", "DOOM") }), Some(Why::Game));
        assert_eq!(why(seen("steam:4000", "hl2", "GMod")), Some(Why::Game));
        assert_eq!(why(Seen { exe: r"C:\Users\x\AppData\Local\Temp\is-1\vlc.exe".into(), ..seen("VLC", "vlc", "VLC") }), Some(Why::Passing));
        assert_eq!(why(seen("Git", "Git-setup", "Setup")), Some(Why::Passing));
        assert_eq!(why(seen("Blender", "blender", "* scene.blend - Blender 5.1")), None);
        // A text about it is no private window.
        assert_eq!(why(seen("Word", "winword", "Incognito mode explained.docx - Word")), None);
    }
    #[test]
    fn a_title_is_not_kept_and_that_of_a_browser_not_even_as_numbers() {
        let n = note(&seen("Word", "winword", "Salaires 2026.docx - Word"), &[]).unwrap();
        assert!(!serde_json::to_string(&n).unwrap().to_lowercase().contains("salaires"));
        assert_eq!(n.words.len(), 4, "salaires, 2026, docx, word");
        assert!(note(&seen("Chrome", "chrome", "My bank - Google Chrome"), &[]).unwrap().words.is_empty());
    }
    #[test]
    fn a_document_only_where_the_title_says_so() {
        let files = [r"D:\a\Budget.xlsx".to_string(), r"D:\b\Devis Dupont.docx".into(), r"D:\b\run.bat".into()];
        let opens = |exe: &str, title: &str| note(&Seen { files: files.to_vec(), ..seen("App", exe, title) }, &[]).unwrap().opens;
        assert_eq!(opens("excel", "Budget.xlsx - Excel"), Opens::File(files[0].clone()));
        assert_eq!(opens("winword", "Devis Dupont - Word"), Opens::File(files[1].clone()), "endings are hidden");
        assert_eq!(opens("winword", "Document1 - Word"), Opens::App);
        assert_eq!(opens("excel", "About Budget planning - Excel"), Opens::App);
        assert_eq!(opens("app", "run.bat - App"), Opens::App, "never something that runs");
        assert_eq!(opens("code", "Budget.xlsx - Visual Studio Code"), Opens::App, "it knows by itself");
        assert_eq!(opens("chrome", "Budget.xlsx - Google Chrome"), Opens::App);
    }
    #[test]
    fn folders_and_terminals() {
        let e = Seen { folder: Some(r"D:\Projets".into()), ..seen("Explorer", "explorer", "Projets") };
        assert_eq!(note(&e, &[]).unwrap().opens, Opens::Folder(r"D:\Projets".into()));
        assert_eq!(note(&seen("Explorer", "explorer", "Home"), &[]).unwrap().opens, Opens::App);
        let t = |title: &str| note(&seen("Terminal", "WindowsTerminal", title), &[]).unwrap().opens;
        assert_eq!(t(r"D:\Projets\site"), Opens::Terminal(r"D:\Projets\site".into()));
        assert_eq!(t(r"C:\Windows\System32\cmd.exe"), Opens::App);
        assert_eq!(t("PowerShell"), Opens::App);
        assert_eq!(t("npm run dev"), Opens::App, "no guess about where that is");
    }
    #[test]
    fn a_window_on_another_desktop_is_still_there() {
        let mut j = Journal::default();
        j.update(0, vec![], vec![(1, noted("A")), (2, noted("B"))], |_| false);
        assert!(j.update(10, vec![], vec![(2, noted("B"))], |h| h == 1).is_empty());
        assert_eq!(j.arrangement(10).windows.len(), 2);
        assert_eq!(j.update(20, vec![], vec![(2, noted("B"))], |_| false).len(), 1);
        assert_eq!(j.arrangement(20).windows.len(), 1);
    }
    #[test]
    fn what_windows_closes_at_the_end_was_open() {
        let mut j = Journal::default();
        j.update(0, vec![], vec![(1, noted("A")), (2, noted("B")), (3, noted("C"))], |_| false);
        j.update(100, vec![], vec![(2, noted("B")), (3, noted("C"))], |_| false);
        // Signing out begins, and we hear of it after two others are gone.
        j.update(200, vec![], vec![(3, noted("C"))], |_| false);
        j.update(202, vec![], vec![], |_| false);
        assert!(j.arrangement(203).windows.is_empty());
        let names: Vec<_> = j.ending(203).windows.iter().map(|w| w.app.clone()).collect();
        assert_eq!(names, ["B", "C"], "the first one was closed by hand long before");
        assert!(j.ending(300).windows.is_empty());
    }
    #[test]
    fn it_learns_from_a_no() {
        let mut l = Learn::default();
        assert!(l.may_ask() && l.may_ask());
        l.answered(Answer::No);
        assert_eq!((0..3).map(|_| l.may_ask()).collect::<Vec<_>>(), [false, true, true]);
        l.answered(Answer::No);
        assert_eq!((0..4).map(|_| l.may_ask()).collect::<Vec<_>>(), [false, false, false, true]);
        l.answered(Answer::Yes);
        assert!(l.may_ask());
        // Letting it pass once says little.
        l.answered(Answer::Passed);
        assert!(l.may_ask());
        l.answered(Answer::Passed);
        assert!(!l.may_ask() && l.may_ask());
        (0..50).for_each(|_| l.answered(Answer::No));
        assert_eq!(l.skip, 31, "it never gives up for good");
    }
    #[test]
    fn only_another_sign_in_is_a_new_beginning() {
        let mut k = Kept { session: "monday".into(), now: arranged(&["A", "B"]), ..Default::default() };
        assert!(!k.begin("monday") && k.before.is_none() && k.now.windows.len() == 2, "the program was only updated");
        assert!(k.begin("tuesday") && k.now.windows.is_empty());
        assert_eq!(k.before.as_ref().unwrap().windows.len(), 2);
        assert!(!k.begin("wednesday") && k.before.is_none(), "nothing was open on tuesday");
    }
    #[test]
    fn nobody_is_asked_when_windows_does_not_say_which_sign_in_it_is() {
        // The very first time, with everything open.
        assert!(!Kept::default().begin("monday"));
        let was = Kept { session: "monday".into(), now: arranged(&["A", "B"]), ..Default::default() };
        let mut k = was.clone();
        assert!(!k.begin("") && k == was, "and nothing is lost either");
        assert!(!k.begin("monday"));
        // It did not say so then.
        let mut k = Kept { session: String::new(), ..was };
        assert!(!k.begin("monday") && k.before.is_none() && k.now.windows.len() == 2);
        assert!(k.begin("tuesday"));
    }
    #[test]
    fn it_is_offered_when_it_is_quiet_and_most_is_missing() {
        let b = arranged(&["Blender", "Edge", "Word"]);
        let c = Chance { before: Some(&b), now: 2000, since: 20.0, quiet: 20.0, ..Default::default() };
        assert_eq!(ask(&c), Verdict::Ask);
        assert_eq!(ask(&Chance { since: 2.0, ..c.clone() }), Verdict::Wait(4.0));
        assert_eq!(ask(&Chance { quiet: 1.0, ..c.clone() }), Verdict::Wait(4.0), "something has just opened by itself");
        assert_eq!(ask(&Chance { open: vec!["Edge"], ..c.clone() }), Verdict::Ask);
        assert_eq!(ask(&Chance { open: vec!["Edge", "Word"], ..c.clone() }), Verdict::Never, "that came back by itself");
        assert!(matches!(ask(&Chance { busy: true, ..c.clone() }), Verdict::Wait(_)));
        assert_eq!(ask(&Chance { busy: true, since: 200.0, ..c.clone() }), Verdict::Never);
        assert_eq!(ask(&Chance { before: None, ..c.clone() }), Verdict::Never);
        assert_eq!(ask(&Chance { now: 2000 + STALE, ..c.clone() }), Verdict::Never);
        let one = arranged(&["Word"]);
        assert_eq!(ask(&Chance { before: Some(&one), ..c }), Verdict::Never, "that is one click");
    }
    #[test]
    fn a_browser_with_three_windows_is_there_with_one() {
        let mut b = arranged(&["Chrome", "Chrome", "Chrome", "Word", "Word"]);
        b.windows.iter_mut().filter(|w| w.app == "Chrome").for_each(|w| w.exe = "chrome.exe".into());
        assert_eq!(missing(&b, &[]), [0, 1, 2, 3, 4]);
        assert_eq!(missing(&b, &["Chrome", "Word"]), [4]);
        assert_eq!(b.apps().len(), 2);
    }
    #[test]
    fn a_crash_is_several_windows_at_once() {
        let lost = |at: f32, crashed| Lost { at, noted: noted("A"), crashed };
        assert_eq!(crash(&[lost(10.0, true), lost(10.4, true)]).len(), 2);
        assert!(crash(&[lost(10.0, false), lost(10.4, false)]).is_empty(), "closed by hand, both of them");
        assert!(crash(&[lost(10.0, true)]).is_empty());
        assert!(crash(&[lost(1.0, true), lost(10.4, true)]).is_empty());
        assert!(crash(&[]).is_empty());
    }
    #[test]
    fn whoever_types_keeps_the_keyboard() {
        let new = Some(0.2);
        assert!(give_back(1, 2, new, 0.4));
        assert!(!give_back(1, 2, new, 30.0));
        assert!(!give_back(1, 2, None, 0.4), "it was open all the time: they went there themselves");
        assert!(!give_back(1, 2, Some(8.0), 0.4), "and so they did to one that has long been there");
        assert!(!give_back(1, 1, new, 0.4) && !give_back(0, 2, new, 0.4));
    }
    #[test]
    fn ending_a_program_is_no_crash() {
        assert!([0xC000_0005, 0xC000_0409, 0xC000_00FD, 0xE06D_7363, 0xE043_4352].into_iter().all(crashed));
        for (code, how) in [(0, "closed"), (1, "ended by the task manager"), (0xC000_013A, "its console was closed"), (u32::MAX, "killed by another program"), (0x4001_0004, "signing out")] {
            assert!(!crashed(code), "{how}");
        }
    }
}
