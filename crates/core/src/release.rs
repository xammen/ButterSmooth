//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use crate::date::Date;
use crate::i18n::tr;
use crate::paper::{self, Paper};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where releases come from. The repository had another name before, and GitHub sends whoever asks for that on to this one:
/// `web::get` goes along. An answer that speaks of any other name than this one is no release for us.
pub const REPO: &str = "xammen/ButterSmooth";
/// The file of a release that is the program.
const FILE: &str = "ButterSmooth.exe";
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;
/// More text than this is not about a new version any more.
const BODY: usize = 64 << 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    /// `0.2.0`, also with a `v` in front. A beta has more after that and is not for everybody, so it is none.
    pub fn parse(s: &str) -> Option<Version> {
        let mut n = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(v)
    }
    /// As it is said: `0.7`, and `0.7.1` when that makes a difference.
    pub fn short(&self) -> String {
        if self.2 == 0 {
            format!("{}.{}", self.0, self.1)
        } else {
            self.to_string()
        }
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub day: Option<Date>,
    /// What is new, as it was written: `paper` reads it.
    pub body: String,
    /// Where the program can be fetched, and the same for somebody who has signed in.
    pub url: String,
    pub api: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    pub page: String,
}

impl Release {
    pub fn paper(&self) -> Paper {
        paper::read(self.version, self.day, &self.body, paper::language())
    }
}

/// The answer of `/repos/…/releases/latest`. A release that lacks anything needed to check the file is none.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if ["draft", "prerelease"].iter().any(|k| v.get(k).and_then(Value::as_bool).unwrap_or(false)) {
        return None;
    }
    let file = v.get("assets")?.as_array()?.iter().find(|a| text(a, "name") == FILE)?;
    let digest = text(file, "digest").to_lowercase();
    let r = Release {
        version: Version::parse(&text(&v, "tag_name"))?,
        day: Date::parse(&text(&v, "published_at")),
        body: text(&v, "body").chars().take(BODY).collect(),
        url: text(file, "browser_download_url"),
        api: text(file, "url"),
        size: file.get("size")?.as_u64()?,
        sum: digest.strip_prefix("sha256:")?.into(),
        page: text(&v, "html_url"),
    };
    let ours = r.url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
        && r.api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/"))
        && r.page.starts_with(&format!("https://github.com/{REPO}/releases/"));
    let whole = r.sum.len() == 64 && r.sum.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=LARGEST).contains(&r.size);
    (ours && whole).then_some(r)
}

/// Whether a program is one of this fork. Every copy of it has the address of its own updates inside, and the original
/// has another: even a file that was published by mistake can never put that one in the place of this.
pub fn ours(program: &[u8]) -> bool {
    program.windows(REPO.len()).any(|w| w == REPO.as_bytes())
}

/// What can go wrong on the way to a new version. Until the very last step nothing has changed then.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// No connection, or no sensible answer.
    Silence,
    /// Not the file that was published.
    Changed,
    /// It is, but not of this program.
    Foreign,
    /// So many megabytes have to be free.
    Room(u32),
    /// The folder belongs to somebody else.
    Denied,
    /// It gives no answer on this computer.
    Broken,
    /// Windows says it best.
    Other(String),
}
impl Trouble {
    pub fn of(e: &std::io::Error, size: u64) -> Trouble {
        use std::io::ErrorKind::*;
        match e.kind() {
            PermissionDenied | ReadOnlyFilesystem => Trouble::Denied,
            StorageFull | QuotaExceeded => Trouble::Room(megabytes(size)),
            _ => Trouble::Other(e.to_string()),
        }
    }
    pub fn says(&self) -> String {
        match self {
            Trouble::Silence => tr("GitHub does not answer. Check your connection and try again.").into(),
            Trouble::Changed => tr("What arrived is not what was published").into(),
            Trouble::Foreign => tr("This file is not ButterSmooth, so it was not installed").into(),
            Trouble::Room(mb) => tr("There is not enough room on this PC. {} MB have to be free for a moment.").replace("{}", &mb.to_string()),
            Trouble::Denied => tr("ButterSmooth is not allowed to change the folder it is in, so it cannot update itself there.").into(),
            Trouble::Broken => tr("The new version does not start on this computer").into(),
            Trouble::Other(e) => format!("{} {e}", tr("ButterSmooth cannot change its own file:")),
        }
    }
}
/// What has to be free for a file of this size, and a little air.
pub fn needs(size: u64) -> u64 {
    size + (16 << 20)
}
fn megabytes(size: u64) -> u32 {
    (needs(size) / 1_000_000) as u32 + 1
}
/// Whether it fits, if Windows knows how much is free.
pub fn fits(size: u64, free: Option<u64>) -> Result<(), Trouble> {
    match free {
        Some(f) if f < needs(size) => Err(Trouble::Room(megabytes(size))),
        _ => Ok(()),
    }
}

/// What somebody is in the middle of while a new version is ready. The bar must not go away then, not even for a moment. A call is
/// none of it: we only listen to the window of Discord, and it does not notice when we start anew.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Busy {
    pub locked: bool,
    pub covered: bool,
}
impl Busy {
    pub fn any(&self) -> bool {
        self.locked || self.covered
    }
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back, until that was said.
    pub failed: String,
    /// The same, for good: it is not offered again unless somebody asks.
    pub bad: String,
    /// The version before the last update, and whether nobody has looked yet at what is new since then.
    pub from: String,
    pub unread: bool,
    /// When that update was, in seconds, and whether its small moment at the end was already there.
    pub when: i64,
    /// What the packet in the bar has done for the version in `told`: how often it has spoken, whether it was pointed at, and
    /// whether somebody does not want to see it until the next one.
    pub spoken: u8,
    pub pointed: bool,
    pub hushed: bool,
    /// The numbers in here are those of ButterSmooth, which begin with 0.1.0. Before that they were counted on from the program it was
    /// made from, and went up to 0.7: next to those every version of ours would look old.
    pub anew: bool,
    /// Somebody was here before the welcome of 0.2, and has neither been through it since nor said that they do not want to.
    pub unwelcomed: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
/// The version with another welcome.
const WELCOMES: Version = Version(0, 2, 0);
impl Memory {
    /// To be asked wherever it is read. What was noted about numbers of before is forgotten, but not that somebody was here: they
    /// hear what is new.
    pub fn renumbered(self) -> Memory {
        if self.anew {
            return self;
        }
        Memory { ran: if self.ran.is_empty() { self.ran } else { Version::default().to_string() }, anew: true, ..Default::default() }
    }
    /// Nothing of this program has ever run here.
    pub fn first(&self) -> bool {
        self.ran.is_empty()
    }
    /// Called once at every start: is there something to say about the version now running? `known`: the program was in use here
    /// before, even if nobody wrote down which one that was. `now` in seconds.
    pub fn begin(&mut self, own: Version, known: bool, now: i64) -> Option<News> {
        // A build with a number of its own is for whoever has made it.
        if own == Version::default() {
            return None;
        }
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string())).or(known.then(Version::default));
        let failed = std::mem::take(&mut self.failed);
        // The one that was taken back may have come far enough to write down that it was here.
        if self.came_from().is_some_and(|f| f >= own) {
            (self.from, self.unread) = (String::new(), false);
        }
        if !failed.is_empty() {
            // The copy that stayed has said so already if it knows.
            let known = std::mem::replace(&mut self.bad, failed.clone()) == failed;
            return (!known).then_some(News::Failed(failed));
        }
        let was = was.filter(|w| *w < own)?;
        self.unwelcomed |= was < WELCOMES && own >= WELCOMES;
        // Whoever has not looked yet hears of both updates.
        if !self.unread {
            self.from = was.to_string();
        }
        (self.unread, self.when) = (true, now);
        Some(News::Updated)
    }
    /// The version the last update came from.
    pub fn came_from(&self) -> Option<Version> {
        Version::parse(&self.from)
    }
    /// 0.2 has another welcome, and whoever was here before it is asked once whether they want to see it. That is about this one version,
    /// so it stands here and not in the notes.
    pub fn asks_again(&self, own: Version) -> bool {
        self.unwelcomed && (own.0, own.1) == (WELCOMES.0, WELCOMES.1)
    }
    /// Somebody has seen what is new. `false`: that was known.
    pub fn seen(&mut self) -> bool {
        std::mem::take(&mut self.unread)
    }
    /// Whether this one is offered by itself.
    pub fn fine(&self, v: Version) -> bool {
        Version::parse(&self.bad) != Some(v)
    }
    /// What is new for whoever sits here: since the last update, or else in this version.
    pub fn papers(&self, own: Version) -> Vec<Paper> {
        // Somebody whose version nobody has written down hears of this one.
        let since = self.came_from().filter(|f| *f != Version::default()).map_or(vec![], |f| paper::thinned(paper::since(f, own, paper::language())));
        if since.is_empty() {
            paper::of(own, paper::language())
        } else {
            since
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
            (self.spoken, self.pointed, self.hushed) = (0, false, false);
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper::Note;

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.3.0", "published_at": "2027-01-10T09:12:44Z", "draft": false, "prerelease": false, "html_url": "https://github.com/xammen/ButterSmooth/releases/tag/v0.3.0",
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": "ButterSmooth.exe", "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": "https://api.github.com/repos/xammen/ButterSmooth/releases/assets/1",
                "browser_download_url": "https://github.com/xammen/ButterSmooth/releases/download/v0.3.0/ButterSmooth.exe",
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    #[test]
    fn only_a_program_of_this_fork_takes_its_place() {
        assert_eq!(REPO, "xammen/ButterSmooth");
        assert!(ours(b"MZ\0\0repos/xammen/ButterSmooth/releases/latest\0"));
        assert!(!ours(b"MZ\0\0repos/fursonek/smooth/releases/latest\0"), "the original");
        assert!(!ours(b"") && !ours(b"xammen/Butter"));
    }
    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert_eq!(v("v0.2.10"), Some(Version(0, 2, 10)));
        assert!(v("0.2.10") > v("0.2.9") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "0.3.0-beta", "1.+2.3", "1.2.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    /// Whether they want to go through the new welcome is asked of those who come from before it, as long as 0.2 runs, and of nobody else.
    #[test]
    fn who_is_asked_about_the_new_welcome() {
        let v = |s: &str| Version::parse(s).unwrap();
        let after = |way: &[&str], known: bool| {
            let mut m = Memory { anew: true, ..Default::default() };
            way.iter().for_each(|o| _ = m.begin(v(o), known, 0));
            m.asks_again(v(way.last().unwrap()))
        };
        for (way, asks) in [
            // Before the update, and after it.
            (&["0.1.0"][..], false),
            (&["0.1.0", "0.1.1"], false),
            (&["0.1.0", "0.2.0"], true),
            (&["0.1.0", "0.2.3"], true),
            // Not answered yet, and there is another small one.
            (&["0.1.0", "0.2.0", "0.2.0", "0.2.1"], true),
            // New here, and later versions.
            (&["0.2.0"], false),
            (&["0.2.0", "0.2.1"], false),
            (&["0.1.0", "0.3.0"], false),
            (&["0.1.0", "0.2.0", "0.3.0"], false),
            (&["0.1.0", "1.2.0"], false),
        ] {
            assert_eq!(after(way, false), asks, "{way:?}");
        }
        assert!(after(&["0.2.0"], true), "somebody was here, and nobody has written down with which one");
        // Once it is said it stays said, also after the next small one, and what is written down is read again.
        let mut m = Memory { ran: "0.1.0".into(), anew: true, ..Default::default() };
        m.begin(v("0.2.0"), true, 0);
        let mut m: Memory = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(m.asks_again(v("0.2.0")));
        m.unwelcomed = false;
        m.begin(v("0.2.1"), true, 0);
        assert!(!m.asks_again(v("0.2.1")));
        assert!(!serde_json::from_str::<Memory>(r#"{ "ran": "0.1.0", "anew": true }"#).unwrap().asks_again(v("0.2.0")), "what 0.1.0 has written");
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.size), (Version(0, 3, 0), 3_000_000));
        assert!(r.sum.starts_with("ba7816bf"));
        assert_eq!(r.day, Some(Date::new(2027, 1, 10)));
        assert_eq!(r.paper().notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = "ButterSmooth-arm64.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/xammen/ButterSmooth-shell/releases/download/v0.3.0/ButterSmooth.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "http://github.com/xammen/ButterSmooth/releases/download/v0.3.0/ButterSmooth.exe".into()), None);
        // The program this one was forked from must not replace it.
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/fursonek/smooth/releases/download/v0.3.0/ButterSmooth.exe".into()), None);
        // What a copy hears that still knows the repository by the name it had before, or the other way round: nothing new, and no harm.
        for k in ["url", "browser_download_url"] {
            assert_eq!(answer(|v| v["assets"][0][k] = v["assets"][0][k].as_str().unwrap().replace(REPO, "xammen/before").into()), None, "{k}");
        }
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 2, 9)) && m.tell(Version(0, 3, 1)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(Version(0, 2, 0), false, 1), None);
        assert_eq!(m.begin(Version(0, 3, 0), false, 1), Some(News::Updated));
        assert_eq!(m.begin(Version(0, 3, 0), false, 1), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(Version(0, 2, 0), false, 1), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(Version(0, 2, 0), false, 1), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(Version(0, 2, 0), false, 1), None);
    }
    /// It knows where it came from, across any number of updates, until somebody has looked.
    #[test]
    fn what_is_new_since_the_last_look() {
        let mut m = Memory::default();
        assert!(m.first());
        m.begin(Version(0, 4, 0), false, 1);
        assert!(!m.first() && !m.unread && m.came_from().is_none());
        m.begin(Version(0, 5, 0), false, 1);
        assert!(m.unread && m.came_from() == Some(Version(0, 4, 0)));
        m.begin(Version(0, 6, 0), false, 1);
        assert!(m.unread && m.came_from() == Some(Version(0, 4, 0)), "nobody has looked yet");
        assert_eq!(m.papers(Version(0, 6, 0)).iter().map(|p| p.version).collect::<Vec<_>>(), [Version(0, 6, 0), Version(0, 5, 0), Version(0, 4, 1)]);
        assert!(m.seen() && !m.seen());
        m.begin(Version(0, 6, 0), false, 1);
        assert!(!m.unread && m.papers(Version(0, 6, 0)).len() == 3, "once by itself, and at any time when asked");
        m.begin(Version(0, 7, 0), false, 1);
        assert!(m.unread && m.came_from() == Some(Version(0, 6, 0)));
        // Kept by a version that did not know any of this yet.
        let mut old: Memory = serde_json::from_str(r#"{"ran": "0.5.0", "told": "0.6.0", "failed": ""}"#).unwrap();
        assert_eq!(old.begin(Version(0, 6, 0), false, 1), Some(News::Updated));
        assert!(old.unread && old.came_from() == Some(Version(0, 5, 0)));
    }
    /// Everything 0.7.0 can have noted: that it ran, that a newer one was offered, spoken of, taken back.
    #[test]
    fn the_numbers_began_anew() {
        let old = r#"{"ran":"0.7.0","told":"0.8.0","failed":"0.8.0","bad":"0.7.1","from":"0.6.0","unread":true,"when":5,"spoken":3,"pointed":true,"hushed":true}"#;
        let mut m = serde_json::from_str::<Memory>(old).unwrap().renumbered();
        assert!(!m.first());
        assert_eq!(m.begin(Version(0, 1, 0), true, 9), Some(News::Updated), "and not that 0.8.0 has failed");
        assert_eq!(m.papers(Version(0, 1, 0)).iter().map(|p| p.version).collect::<Vec<_>>(), [Version(0, 1, 0)]);
        assert!(m.seen() && m.begin(Version(0, 1, 0), true, 9).is_none() && !m.unread, "once");
        for next in [Version(0, 1, 1), Version(0, 7, 1), Version(0, 8, 0)] {
            assert!(m.tell(next) && m.fine(next) && !m.hushed && m.spoken == 0, "{next}");
        }
        // From then on they count.
        let kept: Memory = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(kept.clone().renumbered() == kept && !kept.clone().tell(Version(0, 8, 0)));
        assert!(Memory::default().renumbered().first(), "nobody was here");
    }
    /// The new one has written down that it was here, and then it was taken back.
    #[test]
    fn taken_back() {
        let mut m = Memory { ran: "0.6.0".into(), from: "0.5.0".into(), ..Default::default() };
        m.begin(Version(0, 7, 0), false, 1);
        m.failed = "0.7.0".into();
        assert_eq!(m.begin(Version(0, 6, 0), false, 1), Some(News::Failed("0.7.0".into())));
        assert!(!m.unread && m.came_from().is_none());
        assert!(!m.fine(Version(0, 7, 0)) && m.fine(Version(0, 7, 1)));
        assert_eq!(m.papers(Version(0, 6, 0)).len(), 1, "what is in this version can still be read");
    }
    /// Whatever number it was and whatever it is now: once, and never for a step back or for no step at all.
    #[test]
    fn any_step_forward_is_an_update() {
        let v = |s: &str| Version::parse(s).unwrap();
        for (from, to) in [("0.7.0", "0.8.0"), ("0.7.0", "1.2.0"), ("0.7.9", "0.7.10"), ("0.9.0", "0.10.0"), ("0.7.0", "0.7.1"), ("1.9.9", "12.0.0")] {
            let mut m = Memory { ran: from.into(), ..Default::default() };
            assert_eq!(m.begin(v(to), true, 50), Some(News::Updated), "{from} {to}");
            assert!(m.unread && m.came_from() == Some(v(from)) && m.when == 50);
            assert_eq!(m.begin(v(to), true, 60), None, "{to} again");
            assert!(m.unread && m.when == 50, "nobody has looked yet");
            // An older one, put there by hand.
            assert_eq!(m.begin(v(from), true, 70), None, "{to} {from}");
            assert!(!m.unread && m.came_from().is_none());
        }
    }
    /// 0.6.0 could not show any of this, but it has written down that it ran, and in these words.
    #[test]
    fn from_the_last_one_that_did_not_know_of_this() {
        let mut m: Memory = serde_json::from_str(r#"{"ran":"0.6.0","told":"0.6.0","failed":""}"#).unwrap();
        assert!(!m.first(), "nobody new");
        assert_eq!(m.begin(Version(0, 7, 0), true, 5), Some(News::Updated));
        assert!(m.unread && m.came_from() == Some(Version(0, 6, 0)) && !m.first());
        // Its file was lost, but not the settings.
        let mut m = Memory::default();
        assert_eq!(m.begin(Version(0, 7, 0), true, 5), Some(News::Updated));
        assert_eq!(m.papers(Version(0, 6, 0)).len(), 1, "of the one that runs, and not of all there ever were");
        assert_eq!(m.begin(Version(0, 7, 0), true, 5), None);
        // And somebody who is really new.
        let mut m = Memory::default();
        assert!(m.first() && m.begin(Version(0, 7, 0), false, 5).is_none() && !m.unread && !m.first());
    }
    #[test]
    fn a_build_of_ones_own() {
        // The same number again.
        let mut m = Memory { ran: "0.7.0".into(), ..Default::default() };
        let was = m.clone();
        assert!(m.begin(Version(0, 7, 0), true, 5).is_none() && m == was);
        // `0.8.0-beta` is no number here: it changes nothing, and the next real one is compared with the last real one.
        assert_eq!(Version::parse("0.8.0-beta").unwrap_or_default(), Version::default());
        assert!(m.begin(Version::default(), true, 5).is_none() && m == was);
        assert_eq!(m.begin(Version(0, 8, 0), true, 5), Some(News::Updated));
        assert_eq!(m.came_from(), Some(Version(0, 7, 0)));
    }
    #[test]
    fn what_was_said_is_said_of_one_version() {
        let mut m = Memory::default();
        m.tell(Version(0, 7, 0));
        (m.spoken, m.pointed, m.hushed) = (2, true, true);
        assert!(!m.tell(Version(0, 7, 0)) && m.hushed && m.spoken == 2);
        assert!(m.tell(Version(0, 7, 1)) && !m.hushed && !m.pointed && m.spoken == 0);
    }
    #[test]
    fn room_for_it() {
        assert_eq!(fits(8_000_000, Some(9_000_000)), Err(Trouble::Room(25)));
        assert!(fits(8_000_000, Some(25_000_000)).is_ok() && fits(8_000_000, None).is_ok());
        let of = |k: std::io::ErrorKind| Trouble::of(&k.into(), 8_000_000);
        assert_eq!((of(std::io::ErrorKind::StorageFull), of(std::io::ErrorKind::PermissionDenied)), (Trouble::Room(25), Trouble::Denied));
        assert!(Trouble::Room(25).says().contains("25 MB"));
    }
}
