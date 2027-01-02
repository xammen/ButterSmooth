//! What was copied, newest first: texts, files, pictures, codes from messages.
use crate::color::Color;
use crate::i18n::tr;
use crate::search::fold;
use crate::secret::{self, Kind, Secret};
use serde::{Deserialize, Serialize, Serializer};
use std::time::{Duration, Instant};

/// The clipboard can report the same capture more than once. Use the stash's
/// content identity, never a global cooldown that would swallow different shots.
#[derive(Default)]
pub struct ShotOffers(Option<(u64, Instant)>);

impl ShotOffers {
    pub fn accept(&mut self, id: u64, now: Instant) -> bool {
        if self.0.is_some_and(|(last, at)| last == id && now.saturating_duration_since(at) < Duration::from_millis(1250)) {
            return false;
        }
        self.0 = Some((id, now));
        true
    }

    pub fn recent(&self, now: Instant) -> bool {
        self.0.is_some_and(|(_, at)| now.saturating_duration_since(at) < Duration::from_secs(5))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum StashKind {
    Text(String),
    Files(Vec<String>),
    /// A PNG in the stash folder.
    Image(String),
    Code {
        code: String,
        from: String,
    },
}

/// What is known about a picture besides its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub bytes: u64,
    /// Taken of the screen, and not copied from somewhere.
    pub shot: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StashItem {
    pub id: u64,
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub pinned: bool,
    pub kind: StashKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// What somebody said about it: a password, or none. Without a word it is guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<bool>,
    /// What is seen in place of a password. It is found anew whenever the list is read.
    #[serde(skip)]
    pub veil: Option<Veil>,
}

/// A text with a password in it, as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Veil {
    pub kind: Kind,
    masked: String,
    /// Nothing but the password, and not something around it.
    pub whole: bool,
    /// Somebody wants to see it for a moment.
    pub lifted: bool,
}

/// The program something was copied in: what it is called, and where it is, for its icon.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub name: String,
    pub program: String,
}

/// A part of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    All,
    Texts,
    Pictures,
    Links,
    Files,
    /// What is kept for good. Only offered once there is something.
    Kept,
}
impl Sort {
    pub const ALL: [Sort; 6] = [Sort::All, Sort::Texts, Sort::Pictures, Sort::Links, Sort::Files, Sort::Kept];
}

/// What a copied thing is at a glance. Each has a face of its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Picture,
    Color(Color),
    /// The name of the site, and where on it.
    Link(String, String),
    /// A number or a code, a few signs long.
    Short(String),
    /// A password, behind dots or not: a letter must not be taken for another.
    Secret(String),
    /// Written for a machine: every letter is as wide as the others.
    Code,
    Text,
    Files,
}

impl StashItem {
    /// The picture that stands for it: itself, or the first one among copied files.
    pub fn face(&self) -> Option<&str> {
        match &self.kind {
            StashKind::Image(p) => Some(p),
            StashKind::Files(f) => f.iter().find(|f| is_picture(f) && !is_far(f)).map(String::as_str),
            _ => None,
        }
    }
    pub fn shot(&self) -> bool {
        self.picture.is_some_and(|p| p.shot)
    }
    /// The text as it may be seen.
    pub fn text(&self) -> Option<&str> {
        match (&self.kind, &self.veil) {
            (StashKind::Text(_), Some(v)) if !v.lifted => Some(&v.masked),
            (StashKind::Text(t), _) => Some(t),
            _ => None,
        }
    }
    /// The same without what somebody is looking at just now.
    fn covered_text(&self) -> Option<&str> {
        self.veil.as_ref().map(|v| v.masked.as_str()).or_else(|| self.text())
    }
    /// As it looks with its password covered.
    pub fn covered(mut self) -> StashItem {
        self.veil.iter_mut().for_each(|v| v.lifted = false);
        self
    }
    /// Look whether this is a password.
    fn judge(&mut self, masks: bool) {
        let lifted = self.veil.take().is_some_and(|v| v.lifted);
        let StashKind::Text(t) = &self.kind else { return };
        self.veil = found(t, self.secret).filter(|_| masks).map(|s| Veil { kind: s.kind, masked: secret::masked(t, &s), whole: s.parts == secret::whole(t).parts, lifted });
    }
    /// Whether other programs had better not keep it. That does not depend on what is shown here.
    pub fn private(&self) -> bool {
        self.veil.is_some() || matches!(&self.kind, StashKind::Text(t) if found(t, self.secret).is_some())
    }
    /// The address, when the text is nothing else.
    pub fn link(&self) -> Option<&str> {
        let StashKind::Text(t) = &self.kind else { return None };
        let t = t.trim();
        ((t.starts_with("https://") || t.starts_with("http://")) && t.len() > 10 && !t.contains(char::is_whitespace)).then_some(t)
    }
    /// The colour, when the text is `#rrggbb` or `rgb(…)` and nothing else.
    pub fn color(&self) -> Option<Color> {
        let StashKind::Text(t) = &self.kind else { return None };
        color(t.trim())
    }
    pub fn look(&self) -> Look {
        // Of several files one picture says too little.
        if self.face().is_some() && !matches!(&self.kind, StashKind::Files(f) if f.len() > 1) {
            return Look::Picture;
        }
        match &self.kind {
            StashKind::Code { code, .. } => Look::Short(code.clone()),
            StashKind::Text(_) => {
                let t = self.text().unwrap_or_default().trim();
                if self.veil.as_ref().is_some_and(|v| v.whole) {
                    Look::Secret(t.into())
                } else if let Some(l) = self.link() {
                    let (site, path) = site(l);
                    Look::Link(site, path)
                } else if let Some(c) = color(t) {
                    Look::Color(c)
                } else if is_short(t) {
                    Look::Short(t.into())
                } else if is_code(t) {
                    Look::Code
                } else {
                    Look::Text
                }
            }
            _ => Look::Files,
        }
    }
    /// The beginning of a text in one line.
    pub fn line(&self) -> String {
        let t = match &self.kind {
            StashKind::Text(_) => self.text().unwrap_or_default(),
            StashKind::Code { code, .. } => code,
            _ => return String::new(),
        };
        // Someone may have copied a book.
        let head: String = t.trim_start().chars().take(400).collect();
        head.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    pub fn is(&self, s: Sort) -> bool {
        match s {
            Sort::All => true,
            Sort::Pictures => self.face().is_some(),
            Sort::Texts => matches!(self.kind, StashKind::Text(_) | StashKind::Code { .. }) && self.link().is_none(),
            Sort::Links => self.link().is_some(),
            Sort::Files => matches!(self.kind, StashKind::Files(_)),
            Sort::Kept => self.pinned,
        }
    }
    /// What a search looks through. Of a password only what can be seen, or it could be guessed letter by letter.
    fn words(&self) -> String {
        const FAR: usize = 20_000;
        let mut t = match &self.kind {
            StashKind::Text(_) => self.covered_text().unwrap_or_default().chars().take(FAR).collect(),
            StashKind::Files(f) => f.iter().flat_map(|f| [f.as_str(), "\n"]).collect(),
            StashKind::Code { code, from } => format!("{code}\n{from}\ncode\n{}", tr("Code")),
            StashKind::Image(_) => String::new(),
        };
        if self.face().is_some() {
            t += &format!("\npicture\n{}", tr("Picture"));
        }
        if self.shot() {
            t += &format!("\nscreenshot\n{}", tr("Screenshot"));
        }
        if self.link().is_some() {
            t += &format!("\nlink\n{}", tr("Link"));
        }
        match self.veil.as_ref().map(|v| v.kind) {
            Some(Kind::Password) => t += &format!("\npassword\n{}", tr("Password")),
            Some(Kind::Key) => t += &format!("\nkey\n{}\npassword\n{}", tr("Secret key"), tr("Password")),
            None => {}
        }
        if let Some(s) = &self.source {
            t += &format!("\n{}", s.name);
        }
        t.chars().map(fold).collect()
    }
    fn weight(&self) -> u64 {
        match &self.kind {
            StashKind::Image(_) => self.picture.map_or(0, |p| p.bytes),
            StashKind::Text(t) => t.len() as u64,
            _ => 0,
        }
    }
    /// Something that is worthless in a few minutes, and nobody's business.
    fn passing(&self) -> bool {
        matches!(self.kind, StashKind::Code { .. }) && !self.pinned
    }
    fn is_image(&self) -> bool {
        matches!(self.kind, StashKind::Image(_))
    }
}

/// `said`: what somebody has said about it.
fn found(t: &str, said: Option<bool>) -> Option<Secret> {
    match said {
        Some(false) => None,
        Some(true) => secret::find(t).or_else(|| Some(secret::whole(t))),
        None => secret::find(t),
    }
}

/// `#rrggbb`, with or without how much can be seen through it, or `rgb(…)` as style sheets have it.
fn color(t: &str) -> Option<Color> {
    if let Some(hex) = t.strip_prefix('#') {
        return (matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Color::parse(&t[..7])).flatten();
    }
    let low = t.to_ascii_lowercase();
    let inner = low.strip_prefix("rgba").or_else(|| low.strip_prefix("rgb"))?.trim_start().strip_prefix('(')?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
    if !(3..=4).contains(&parts.len()) {
        return None;
    }
    let one = |p: &str| match p.strip_suffix('%') {
        Some(n) => n.parse::<f32>().ok().filter(|n| (0.0..=100.0).contains(n)).map(|n| (n * 2.55).round() as u8),
        None => p.parse::<u8>().ok(),
    };
    let [r, g, b] = [one(parts[0])?, one(parts[1])?, one(parts[2])?];
    parts.get(3).is_none_or(|a| a.trim_end_matches('%').parse::<f32>().is_ok()).then(|| Color::parse(&format!("#{r:02x}{g:02x}{b:02x}"))).flatten()
}

/// The two halves of an address as somebody reads it: without what only machines need.
fn site(link: &str) -> (String, String) {
    let rest = link.split_once("://").map_or(link, |x| x.1);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    // What stands before an @ is a name to sign in with, and could pretend to be the site.
    let host = host.rsplit('@').next().unwrap_or(host);
    let path = if path == "/" { "" } else { path };
    (host.strip_prefix("www.").unwrap_or(host).to_string(), readable(path))
}
/// `%C3%A9` is an é.
fn readable(path: &str) -> String {
    let b = path.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match hex.filter(|h| *h > 0x20) {
            Some(h) => {
                out.push(h);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| path.into())
}

/// A number, a time, a price, a code from a message: short enough to be written very large.
fn is_short(t: &str) -> bool {
    let n = t.chars().count();
    if n == 0 || n > 14 || t.contains(['\n', '\t', '(']) || !t.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    // A date in words is a text.
    t.chars().filter(|c| c.is_lowercase()).count() <= 3
}

/// Was this written for a machine? Better to miss some than to set a letter to somebody like a program.
fn is_code(t: &str) -> bool {
    let head: String = t.chars().take(4000).collect();
    let lines: Vec<&str> = head.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let Some(first) = lines.first() else { return false };
    let low = first.to_ascii_lowercase();
    const BEGINS: [&str; 24] = [
        "#include",
        "#!/",
        "<?xml",
        "<?php",
        "<!doctype",
        "<html",
        "<div",
        "<svg",
        "import {",
        "import \"",
        "from \"",
        "fn ",
        "pub fn ",
        "pub struct ",
        "impl ",
        "const ",
        "function ",
        "def ",
        "async fn ",
        "async function ",
        "using namespace",
        "package main",
        "select * from",
        "$env:",
    ];
    if BEGINS.iter().any(|b| low.starts_with(b)) {
        return true;
    }
    // A line for a terminal.
    const TOOLS: [&str; 20] =
        ["cargo", "git", "npm", "npx", "pnpm", "yarn", "docker", "sudo", "pip", "python", "node", "curl", "ssh", "apt", "brew", "kubectl", "winget", "powershell", "ffmpeg", "dotnet"];
    let mut words = first.split_whitespace();
    let tool = words.next().is_some_and(|w| TOOLS.contains(&w));
    if tool && words.next().is_some_and(|w| w.starts_with(['-', '.', '/']) || w.bytes().all(|b| b.is_ascii_lowercase() || b"-_:@/.=".contains(&b))) && !first.ends_with(['.', '!', '?']) {
        return true;
    }
    // A path.
    let b = first.as_bytes();
    if lines.len() == 1 && b.len() > 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" {
        return true;
    }
    if (low.starts_with("select ") && head.to_ascii_lowercase().contains(" from ")) || (low.starts_with(['{', '[']) && head.contains("\":")) {
        return true;
    }
    let signs = ["=>", "->", "::", "();", ");", "</", "/>", "&&", "||", "==", "!=", "+=", " = ", "{}", "[]"].iter().filter(|s| head.contains(**s)).count();
    // In French a space goes before the semicolon at the end of a line.
    let ends = lines.iter().filter(|l| l.ends_with(['{', '}', ';', ',']) && !l.ends_with(" ;") && !l.ends_with(',') || l.ends_with("),") || l.ends_with("\",")).count();
    signs >= 3 || ends > 0 && signs >= 1 && ends * 3 >= lines.len() || lines.len() >= 3 && ends * 2 >= lines.len()
}

/// Is this file on another computer, by its name? To look into it would mean to knock there and say who we are, and to wait for an answer.
/// A drive with a letter of its own is one somebody has connected.
pub fn is_far(path: &str) -> bool {
    let p = path.replace('/', "\\");
    let Some(rest) = p.strip_prefix(r"\\") else { return false };
    match rest.strip_prefix(r"?\").or_else(|| rest.strip_prefix(r".\")) {
        // `\\?\C:\…` is on this computer.
        Some(own) => own.as_bytes().get(1) != Some(&b':'),
        None => true,
    }
}
/// Is this file a picture, by its name?
pub fn is_picture(path: &str) -> bool {
    let end = path.rsplit(['\\', '/']).next().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase());
    matches!(end.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "avif" | "ico"))
}

/// Did a picture on the clipboard come from a program that takes screenshots? Windows does some of it
/// through helpers; for those `keys` counts, the seconds since the keys for a screenshot were pressed.
pub fn is_shot(program: &str, keys: Option<u64>) -> bool {
    let p = program.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    // `snow_shot` in one version, `snowshot` in another.
    let p = p.strip_suffix(".exe").unwrap_or(&p).replace(['-', '_', ' '], "");
    const TAKERS: [&str; 18] = [
        "snippingtool",
        "screenclippinghost",
        "screensketch",
        "sharex",
        "greenshot",
        "lightshot",
        "flameshot",
        "picpick",
        "snagit",
        "snipaste",
        "pixpin",
        "snowshot",
        "sniplite",
        "ksnip",
        "gyazo",
        "monosnap",
        "fscapture",
        "winsnap",
    ];
    const HELPERS: [&str; 7] = ["", "explorer", "csrss", "svchost", "dllhost", "shellexperiencehost", "applicationframehost"];
    TAKERS.iter().any(|t| p.starts_with(t)) || HELPERS.contains(&p.as_str()) && keys.is_some_and(|s| s <= 60)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stash {
    #[serde(serialize_with = "lasting")]
    pub items: Vec<StashItem>,
    #[serde(default)]
    next: u64,
    /// Picture files of what has been deleted and can still be brought back. Written down with the list, so that they
    /// go even if the program ends before their time has come.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trash: Vec<String>,
    /// Passwords are covered.
    #[serde(skip)]
    masks: bool,
}

/// What was deleted in one go, each with how many stood behind it.
#[derive(Clone, Debug, Default)]
pub struct Removed(Vec<(usize, StashItem)>);
impl Removed {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.0.iter().map(|x| x.1.id)
    }
    pub fn has(&self, f: impl Fn(&StashItem) -> bool) -> bool {
        self.0.iter().any(|x| f(&x.1))
    }
}

/// Login codes are never written down, unless somebody pinned one.
fn lasting<S: Serializer>(items: &[StashItem], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(items.iter().filter(|i| !i.passing()))
}

impl Stash {
    /// How many are kept, not counting pinned ones: pictures, and everything else.
    pub const PICTURES: usize = 60;
    pub const OTHERS: usize = 150;
    /// How much all of them may take.
    const PICTURE_BYTES: u64 = 400_000_000;
    const TEXT_BYTES: u64 = 1_500_000;

    /// The same thing copied again moves up. Returns image files that fell out.
    pub fn push(&mut self, kind: StashKind, at: i64, picture: Option<Picture>) -> Vec<String> {
        self.push_from(kind, at, picture, None)
    }
    /// The same, when it is known which program it comes from. What we put there ourselves says nothing new about that.
    pub fn push_from(&mut self, kind: StashKind, at: i64, picture: Option<Picture>, source: Option<Source>) -> Vec<String> {
        let mut new = match self.items.iter().position(|x| x.kind == kind) {
            Some(i) => self.items.remove(i),
            None => {
                // The number may be missing in the file, and two things must not have the same.
                self.number();
                let mut new = StashItem { id: self.next, at, pinned: false, kind, picture: None, source: None, secret: None, veil: None };
                new.judge(self.masks);
                new
            }
        };
        new.at = at;
        new.source = source.or(new.source);
        if let Some(p) = picture {
            new.picture = Some(Picture { shot: p.shot || new.shot(), ..p });
        }
        let image = new.is_image();
        self.items.insert(0, new);
        self.trim(image)
    }
    /// Let go of the oldest ones of a kind while there are too many. The newest always stays.
    fn trim(&mut self, image: bool) -> Vec<String> {
        let (most, bytes) = if image { (Self::PICTURES, Self::PICTURE_BYTES) } else { (Self::OTHERS, Self::TEXT_BYTES) };
        let mut gone = vec![];
        loop {
            let of: Vec<usize> = (0..self.items.len()).filter(|&i| !self.items[i].pinned && self.items[i].is_image() == image).collect();
            let sum: u64 = of.iter().map(|&i| self.items[i].weight()).sum();
            match of.last() {
                Some(&last) if of.len() > 1 && (of.len() > most || sum > bytes) => gone.push(self.items.remove(last)),
                _ => return images(&gone),
            }
        }
    }

    // Passwords.

    /// Look through all of them, and cover what is a password from now on, or nothing.
    pub fn judge(&mut self, masks: bool) {
        self.masks = masks;
        self.items.iter_mut().for_each(|i| i.judge(masks));
    }
    /// Somebody knows better, and that is remembered.
    pub fn say(&mut self, id: u64, secret: bool) {
        let masks = self.masks;
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id && matches!(i.kind, StashKind::Text(_))) {
            // Where the guess is the same there is nothing to remember.
            i.secret = Some(secret).filter(|s| *s != matches!(&i.kind, StashKind::Text(t) if secret::find(t).is_some()));
            i.veil = None;
            i.judge(masks);
        }
    }
    /// Show it, or no longer. True if there is something to show.
    pub fn lift(&mut self, id: u64) -> bool {
        let veil = self.items.iter_mut().find(|i| i.id == id).and_then(|i| i.veil.as_mut());
        veil.map(|v| v.lifted ^= true).is_some()
    }
    /// All are covered again. True if one was not.
    pub fn cover(&mut self) -> bool {
        let up = self.items.iter_mut().filter_map(|i| i.veil.as_mut()).filter(|v| v.lifted);
        up.map(|v| v.lifted = false).count() > 0
    }
    /// The passwords that are older than `age` seconds go, but for those that are kept. True if there were any.
    pub fn forget_secrets(&mut self, age: i64, now: i64) -> bool {
        let n = self.items.len();
        self.items.retain(|i| i.pinned || i.veil.is_none() || i.at.saturating_add(age) > now);
        self.items.len() < n
    }
    /// When the oldest of them was copied.
    pub fn oldest_secret(&self) -> Option<i64> {
        self.items.iter().filter(|i| !i.pinned && i.veil.is_some()).map(|i| i.at).min()
    }

    /// A number that nothing in the list has, whatever the file said.
    fn number(&mut self) {
        self.next = self.items.iter().map(|i| i.id).fold(self.next, u64::max) + 1;
    }
    /// What another list has besides, as if it had been copied after this one.
    pub fn add(&mut self, other: Stash) {
        for i in other.items.into_iter().rev().filter(|i| !i.passing()) {
            if !self.items.iter().any(|x| x.kind == i.kind) {
                self.number();
                self.items.insert(0, StashItem { id: self.next, ..i });
            }
        }
        self.trash.extend(other.trash);
    }
    pub fn get(&self, id: u64) -> Option<&StashItem> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn remove(&mut self, id: u64) -> Vec<String> {
        let (gone, keep) = std::mem::take(&mut self.items).into_iter().partition(|i| i.id == id);
        self.items = keep;
        images(&gone)
    }
    /// Older versions wrote login codes down. True if there were any.
    pub fn forget_codes(&mut self) -> bool {
        let n = self.items.len();
        self.items.retain(|i| !i.passing());
        self.items.len() < n
    }
    /// Pinned things survive.
    pub fn clear(&mut self) -> Vec<String> {
        let (keep, gone) = std::mem::take(&mut self.items).into_iter().partition(|i| i.pinned);
        self.items = keep;
        images(&gone)
    }
    /// Take these out, to be brought back or let go of for good. Their pictures are not deleted yet.
    pub fn take(&mut self, ids: &[u64]) -> Removed {
        let n = self.items.len();
        let mut gone = vec![];
        let mut keep = Vec::with_capacity(n);
        for (i, item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            if ids.contains(&item.id) {
                // Counted from the old end: what is copied in the meantime comes in at the new one.
                gone.push((n - 1 - i, item));
            } else {
                keep.push(item);
            }
        }
        self.items = keep;
        self.trash.extend(gone.iter().filter_map(|(_, i)| match &i.kind {
            StashKind::Image(f) => Some(f.clone()),
            _ => None,
        }));
        Removed(gone)
    }
    /// Several texts as one, each on a line of its own, in the order of `ids`. `None` if one of them is no text.
    pub fn joined(&self, ids: &[u64]) -> Option<String> {
        let texts = ids.iter().map(|id| match &self.get(*id)?.kind {
            StashKind::Text(t) | StashKind::Code { code: t, .. } => Some(t.trim_end_matches(['\r', '\n'])),
            _ => None,
        });
        texts.collect::<Option<Vec<_>>>().filter(|t| !t.is_empty()).map(|t| t.join("\r\n"))
    }
    /// Whether one of these is nobody's business.
    pub fn private(&self, ids: &[u64]) -> bool {
        ids.iter().filter_map(|id| self.get(*id)).any(|i| i.private() || matches!(i.kind, StashKind::Code { .. }))
    }
    /// Put them back where they were. What has been copied again since stays where it is now.
    pub fn restore(&mut self, removed: Removed) {
        for (behind, item) in removed.0.into_iter().rev() {
            if let StashKind::Image(f) = &item.kind {
                self.trash.retain(|t| t != f);
            }
            match self.items.iter_mut().find(|i| i.kind == item.kind) {
                Some(again) => again.pinned |= item.pinned,
                None => self.items.insert(self.items.len().saturating_sub(behind), item),
            }
        }
    }
    /// Something on this picture has been covered since, so it is not to be anywhere any more: not in the list, and not in what can still
    /// be brought back. If somebody has kept it, `by` takes its place there and stays kept; then this says which one that is.
    pub fn banish(&mut self, file: &str, back: &mut Vec<Removed>, by: Option<(&StashKind, Option<Picture>)>) -> Option<u64> {
        let is = |i: &StashItem| matches!(&i.kind, StashKind::Image(f) if f == file);
        back.iter_mut().for_each(|r| r.0.retain(|x| !is(&x.1)));
        back.retain(|r| !r.is_empty());
        self.trash.retain(|t| t != file);
        let kept = by.zip(self.items.iter_mut().find(|i| i.pinned && is(i))).map(|((kind, picture), i)| {
            (i.kind, i.picture) = (kind.clone(), picture);
            i.id
        });
        self.items.retain(|i| !is(i) && (kept.is_none() || kept == Some(i.id) || by.is_none_or(|b| *b.0 != i.kind)));
        kept
    }
    /// These could not be deleted yet. They are written down with the list until they are.
    pub fn throw(&mut self, files: impl IntoIterator<Item = String>) {
        self.trash.extend(files);
    }
    /// The files of what is gone for good. Those that are in the list again are not among them.
    pub fn empty_trash(&mut self) -> Vec<String> {
        let mut gone = std::mem::take(&mut self.trash);
        gone.retain(|f| !self.items.iter().any(|i| matches!(&i.kind, StashKind::Image(p) if p == f)));
        gone
    }
    /// What fits a query, the newest first. Every word has to be in there somewhere.
    pub fn find(&self, query: &str, sort: Sort) -> Vec<u64> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.chars().map(fold).collect()).collect();
        let mut v: Vec<&StashItem> = self.items.iter().filter(|i| i.is(sort)).collect();
        if !words.is_empty() {
            v.retain(|i| {
                let t = i.words();
                words.iter().all(|w| t.contains(w.as_str()))
            });
        }
        v.iter().map(|i| i.id).collect()
    }
}

fn images(v: &[StashItem]) -> Vec<String> {
    v.iter()
        .filter_map(|i| match &i.kind {
            StashKind::Image(f) => Some(f.clone()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nobody_knocks_at_another_computer() {
        for far in [r"\\srv\share\a.png", "//srv/share/a.png", r"\/srv\a.png", r"\\?\UNC\srv\share\a.png", r"\\.\UNC\srv\a.png", r"\\1.2.3.4@80\a.png"] {
            assert!(is_far(far), "{far}");
        }
        for near in [r"C:\a.png", r"\\?\C:\a.png", r"Z:\photos\a.png", "Microsoft.App_x!App", "", r"\a.png"] {
            assert!(!is_far(near), "{near}");
        }
        let item = |f: &[&str]| StashItem { id: 1, at: 0, pinned: false, kind: StashKind::Files(f.iter().map(|f| f.to_string()).collect()), picture: None, source: None, secret: None, veil: None };
        assert_eq!((item(&[r"\\srv\a.png"]).face(), item(&[r"\\srv\a.png"]).look()), (None, Look::Files));
        assert_eq!(item(&[r"\\srv\a.png", r"C:\b.png"]).face(), Some(r"C:\b.png"));
    }
    #[test]
    fn a_number_is_never_given_twice() {
        let mut s: Stash = serde_json::from_str(r#"{"items":[{"id":7,"kind":{"Text":"a"}}]}"#).unwrap();
        s.push(StashKind::Text("b".into()), 1, None);
        assert_eq!(s.items.iter().map(|i| i.id).collect::<Vec<_>>(), [8, 7]);
        let mut s: Stash = serde_json::from_str(r#"{"items":[{"id":7,"kind":{"Text":"a"}}]}"#).unwrap();
        s.add(serde_json::from_str(r#"{"items":[{"id":1,"kind":{"Text":"b"}}]}"#).unwrap());
        assert_eq!(s.items.iter().map(|i| i.id).collect::<Vec<_>>(), [8, 7]);
    }
    #[test]
    fn one_flight_per_capture_not_one_per_clipboard_message() {
        let mut offers = ShotOffers::default();
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        assert!(!offers.recent(now));
        assert!(offers.accept(1, now));
        assert!(!offers.accept(1, at(140)));
        assert!(!offers.accept(1, at(600)));
        assert!(offers.accept(2, at(610)));
        assert!(!offers.accept(2, at(700)));
        assert!(offers.accept(2, at(1910)));
        assert!(offers.recent(at(1920)));
        assert!(!offers.recent(at(6910)));
    }

    fn text(t: &str) -> StashKind {
        StashKind::Text(t.into())
    }
    fn image(n: impl std::fmt::Display) -> StashKind {
        StashKind::Image(format!("{n}.png"))
    }
    const SHOT: Picture = Picture { w: 8, h: 6, bytes: 900, shot: true };

    #[test]
    fn what_was_covered_since_is_nowhere_any_more() {
        let file = |i: &StashItem| if let StashKind::Image(f) = &i.kind { f.clone() } else { String::new() };
        let begin = |pinned: bool| {
            let mut s = Stash::default();
            for n in ["old", "secret", "new"] {
                s.push(image(n), 1, Some(SHOT));
            }
            s.items[1].pinned = pinned;
            s
        };
        let by = image("covered");
        // Kept: the other one is in its place, and kept as well.
        let mut s = begin(true);
        let id = s.items[1].id;
        assert_eq!(s.banish("secret.png", &mut vec![], Some((&by, Some(SHOT)))), Some(id));
        assert_eq!(s.items.iter().map(file).collect::<Vec<_>>(), ["new.png", "covered.png", "old.png"]);
        assert!(s.items[1].pinned && s.items[1].id == id);
        // The covered one could not be stored: nor may the other one stay.
        let mut s = begin(true);
        assert_eq!(s.banish("secret.png", &mut vec![], None), None);
        assert_eq!(s.items.len(), 2);
        // Not kept, or deleted a moment ago: it cannot be brought back, and what went with it can.
        let mut s = begin(false);
        assert_eq!(s.banish("secret.png", &mut vec![], Some((&by, None))), None);
        assert_eq!(s.items.iter().map(file).collect::<Vec<_>>(), ["new.png", "old.png"]);
        for pinned in [false, true] {
            let mut s = begin(pinned);
            let ids: Vec<u64> = s.items.iter().map(|i| i.id).collect();
            let mut back = vec![s.take(&ids[..2]), s.take(&ids[2..])];
            s.banish("secret.png", &mut back, Some((&by, None)));
            assert!(!s.trash.iter().any(|t| t == "secret.png"));
            back.into_iter().rev().for_each(|r| s.restore(r));
            assert_eq!(s.items.iter().map(file).collect::<Vec<_>>(), ["new.png", "old.png"]);
        }
    }
    #[test]
    fn moves_up_and_forgets() {
        let mut s = Stash::default();
        for i in 0..Stash::OTHERS {
            assert!(s.push(text(&format!("{i}")), 2, None).is_empty());
        }
        let id = s.items[5].id;
        let again = s.items[5].kind.clone();
        s.push(again, 3, None);
        assert_eq!((s.items.len(), s.items[0].id, s.items[0].at), (Stash::OTHERS, id, 3), "the same thing, higher up");
        s.push(text("one more"), 4, None);
        assert_eq!((s.items.len(), s.items.iter().any(|i| i.kind == text("0"))), (Stash::OTHERS, false));
        s.items[0].pinned = true;
        s.clear();
        assert_eq!(s.items.len(), 1);
    }
    #[test]
    fn several_texts_are_pasted_line_by_line() {
        let mut s = Stash::default();
        s.push(text("one\n"), 1, None);
        s.push(text("two"), 2, None);
        s.push(image(1), 3, Some(SHOT));
        assert_eq!(s.joined(&[2, 1]).as_deref(), Some("two\r\none"));
        assert_eq!(s.joined(&[1, 3]), None);
        assert_eq!(s.joined(&[]), None);
    }
    #[test]
    fn what_is_deleted_comes_back_to_its_place() {
        let mut s = Stash::default();
        for (i, t) in ["a", "b", "c", "d", "e"].iter().enumerate() {
            s.push(text(t), i as i64, None);
        }
        s.push(image(1), 9, Some(SHOT));
        let before = s.items.clone();
        let ids: Vec<u64> = s.items.iter().filter(|i| [image(1), text("d"), text("b"), text("a")].contains(&i.kind)).map(|i| i.id).collect();
        let first = s.take(&ids[..2]);
        let second = s.take(&ids[2..]);
        assert_eq!((first.len(), second.len(), s.items.len()), (2, 2, 2));
        // Somebody copies something while the way back is still open.
        s.push(text("new"), 10, None);
        s.restore(second);
        s.restore(first);
        assert_eq!(s.items[1..], before[..]);
        assert!(s.empty_trash().is_empty(), "nothing is to be deleted after all");
    }
    #[test]
    fn what_is_deleted_leaves_the_disk_even_after_a_restart() {
        let mut s = Stash::default();
        s.push(image(1), 1, Some(SHOT));
        s.push(image(2), 2, Some(SHOT));
        s.push(text("secret words"), 3, None);
        let all: Vec<u64> = s.items.iter().map(|i| i.id).collect();
        let removed = s.take(&all);
        let written = serde_json::to_string(&s).unwrap();
        assert!(!written.contains("secret words"), "{written}");
        // The program ends here. The next one knows what to delete.
        let mut next: Stash = serde_json::from_str(&written).unwrap();
        assert_eq!(next.empty_trash(), ["2.png", "1.png"]);
        // The same picture copied again keeps its file.
        s.push(image(1), 4, Some(SHOT));
        assert_eq!(s.empty_trash(), ["2.png"]);
        s.restore(removed);
        assert_eq!(s.items.len(), 3, "not the same thing twice");
    }
    #[test]
    fn texts_do_not_push_pictures_out() {
        let mut s = Stash::default();
        s.push(image("a"), 1, Some(SHOT));
        for i in 0..Stash::OTHERS + 5 {
            assert!(s.push(text(&format!("{i}")), 2, None).is_empty());
        }
        let gone: Vec<_> = (0..Stash::PICTURES).flat_map(|i| s.push(image(i), 3, Some(SHOT))).collect();
        assert_eq!(gone, ["a.png"]);
    }
    #[test]
    fn big_pictures_make_room() {
        let big = Some(Picture { bytes: Stash::PICTURE_BYTES / 2, ..SHOT });
        let mut s = Stash::default();
        assert!(s.push(image(1), 1, big).is_empty() && s.push(image(2), 2, big).is_empty());
        s.items[1].pinned = true;
        assert!(s.push(image(3), 3, big).is_empty(), "what is pinned does not count");
        assert_eq!(s.push(image(4), 4, big), ["2.png"]);
        assert_eq!(s.push(image(5), 5, Some(Picture { bytes: Stash::PICTURE_BYTES * 2, ..SHOT })), ["3.png", "4.png"], "the newest stays, whatever it weighs");
    }
    #[test]
    fn a_picture_stays_a_screenshot() {
        let mut s = Stash::default();
        s.push(image(1), 1, Some(SHOT));
        s.push(image(1), 2, Some(Picture { shot: false, ..SHOT }));
        s.push(image(1), 3, None);
        assert_eq!((s.items.len(), s.items[0].picture), (1, Some(SHOT)));
    }
    #[test]
    fn finds() {
        let mut s = Stash::default();
        s.push(text("Zażółć gęślą jaźń"), 1, None);
        s.push(image(1), 2, Some(SHOT));
        s.push(image(2), 3, Some(Picture { shot: false, ..SHOT }));
        s.push(StashKind::Files(vec![r"C:\Trip\Beach.JPG".into(), r"C:\Trip\plan.pdf".into()]), 4, None);
        s.push(text("https://example.com/plan"), 5, None);
        s.items[4].pinned = true;
        let all: Vec<u64> = s.find("", Sort::All);
        assert_eq!(all, [5, 4, 3, 2, 1], "the newest first, whether it is kept or not");
        assert_eq!(s.find("", Sort::Kept), [1]);
        assert_eq!(s.find("gesla ZAZ", Sort::All), [1]);
        assert_eq!(s.find("screenshot", Sort::All), [2]);
        assert_eq!(s.find("picture", Sort::All), [4, 3, 2]);
        assert_eq!(s.find("plan", Sort::All), [5, 4]);
        assert_eq!(s.find("plan", Sort::Files), [4]);
        assert_eq!(s.find("", Sort::Pictures), [4, 3, 2]);
        assert_eq!(s.find("", Sort::Texts), [1]);
        assert_eq!(s.find("", Sort::Links), [5]);
        s.push_from(text("from afar"), 6, None, Some(Source { name: "Firefox".into(), program: String::new() }));
        s.push(text("from afar"), 7, None);
        assert_eq!(s.find("firefox", Sort::All), [6], "pasting it does not make us its source");
        assert!(s.find("plan nothing", Sort::All).is_empty());
    }
    #[test]
    fn knows_what_it_is() {
        let of = |k| StashItem { id: 1, at: 0, pinned: false, kind: k, picture: None, source: None, secret: None, veil: None };
        assert_eq!(of(text(" https://a.example/x \n")).link(), Some("https://a.example/x"));
        assert_eq!(of(text("see https://a.example/x")).link(), None);
        assert!(of(text("#7aa2f7")).color().is_some() && of(text("#7aa2f")).color().is_none() && of(text("#general")).color().is_none());
        assert_eq!(of(text("  one\r\n\ttwo  ")).line(), "one two");
        assert_eq!(of(StashKind::Files(vec!["a.txt".into(), "b.png".into()])).face(), Some("b.png"));
        assert!(is_picture(r"C:\a.b\c.PnG") && !is_picture(r"C:\a.png\c") && !is_picture("png"));
    }
    #[test]
    fn every_kind_has_its_face() {
        let look = |t: &str| StashItem { id: 1, at: 0, pinned: false, kind: text(t), picture: None, source: None, secret: None, veil: None }.look();
        let link = |a: &str, b: &str| Look::Link(a.into(), b.into());
        assert_eq!(look("https://www.rust-lang.org/learn"), link("rust-lang.org", "/learn"));
        assert_eq!(look("https://a.example/"), link("a.example", ""));
        assert_eq!(look("https://fr.wikipedia.org/wiki/%C3%89t%C3%A9%20indien?x=%zz"), link("fr.wikipedia.org", "/wiki/Été%20indien?x=%zz"));
        assert_eq!(look("https://bank.example@evil.example/login"), link("evil.example", "/login"));
        for (t, hex) in [("#2F7CF6", "#2f7cf6"), ("#2f7cf680", "#2f7cf6"), (" rgb(47, 124, 246) ", "#2f7cf6"), ("rgba(47,124,246,.5)", "#2f7cf6"), ("rgb(100% 0% 0% / 50%)", "#ff0000")] {
            assert_eq!(look(t), Look::Color(Color::parse(hex).unwrap()), "{t}");
        }
        for t in ["482 913", "13:00", "1 299,90 €", "A7X-99", "06 12 34 56 78", "v3", "#123"] {
            assert_eq!(look(t), Look::Short(t.into()));
        }
        for t in [
            "fn main() {\n    println!(\"hi\");\n}",
            "cargo test --workspace -- --nocapture",
            "git status",
            "SELECT name, total FROM orders WHERE total > 100;",
            "{\n  \"a\": 1\n}",
            r"C:\Users\Camille\notes.txt",
            "a => a.b == 1 && b::c()",
            "body {\n  color: red;\n  margin: 0;\n}",
        ] {
            assert_eq!(look(t), Look::Code, "{t}");
        }
        for t in [
            "le 3 mai 2025",
            "rgb(300, 0, 0)",
            "#general",
            "Bonjour,\n\nVoici la liste :\n- des pommes ;\n- des poires ;\n- du pain.",
            "Réunion déplacée à jeudi 14 h, salle du fond",
            "git est un outil très pratique.",
            "FR76 3000 4000 0500 0012 3456 789",
            "👍🎉",
            "node, c’est bien",
        ] {
            assert_eq!(look(t), Look::Text, "{t}");
        }
        let files =
            |f: &[&str]| StashItem { id: 1, at: 0, pinned: false, kind: StashKind::Files(f.iter().map(|f| f.to_string()).collect()), picture: None, source: None, secret: None, veil: None }.look();
        assert_eq!((files(&["a.pdf"]), files(&["a.png"]), files(&["a.png", "b.png"])), (Look::Files, Look::Picture, Look::Files));
    }
    #[test]
    fn screenshots() {
        for (program, keys, is) in [
            (r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch\SnippingTool\SnippingTool.exe", None, true),
            ("ShareX.exe", None, true),
            // It has changed its name from one version to the next.
            (r"C:\Program Files\Snow Shot\snowshot.exe", None, true),
            (r"C:\Program Files\Snow Shot\bin\snow_shot.exe", None, true),
            ("snow_shot_mini.exe", None, true),
            ("SnipLite.exe", None, true),
            ("sniplite_2.0_full.exe", None, true),
            (r"C:\Windows\explorer.exe", Some(3), true),
            ("", Some(60), true),
            ("", Some(61), false),
            ("", None, false),
            // Someone pressed the keys, gave up, and copied a picture from a page.
            ("msedge.exe", Some(5), false),
        ] {
            assert_eq!(is_shot(program, keys), is, "{program}");
        }
    }
    #[test]
    fn login_codes_are_not_written_down() {
        let code = |c: &str| StashKind::Code { code: c.into(), from: "Bank".into() };
        let mut s = Stash::default();
        s.push(text("a"), 1, None);
        s.push(code("111222"), 2, None);
        s.push(code("333444"), 3, None);
        s.items[0].pinned = true;
        let kept = serde_json::to_string(&s).unwrap();
        assert!(!kept.contains("111222") && kept.contains("333444") && s.items.len() == 3, "{kept}");
        assert_eq!(serde_json::from_str::<Stash>(&kept).unwrap().next, 3, "the next one gets a number of its own");
        assert!(s.forget_codes() && !s.forget_codes() && s.items.len() == 2);
    }
    #[test]
    fn reads_what_older_versions_wrote() {
        let s: Stash = serde_json::from_str(r#"{"items":[{"id":7,"at":5,"pinned":true,"kind":{"Image":"x.png"}}],"next":7}"#).unwrap();
        assert_eq!((s.items[0].picture, s.items[0].pinned), (None, true));
        assert!(!serde_json::to_string(&s).unwrap().contains("picture"));
    }

    fn full(t: &[&str]) -> Stash {
        let mut s = Stash::default();
        s.judge(true);
        t.iter().enumerate().for_each(|(n, t)| drop(s.push(text(t), n as i64 * 100, None)));
        s
    }
    #[test]
    fn a_password_is_seen_nowhere() {
        let mut s = full(&["xK9#mP2$vLq8", "Bonjour", "https://anna:tulipe99@db.example.org/x"]);
        let i = s.items[2].clone();
        assert!(matches!(i.look(), Look::Secret(t) if t == "xK9••••••••"));
        assert!(!i.line().contains("#m") && !i.text().unwrap().contains("#m"));
        assert_eq!(i.kind, text("xK9#mP2$vLq8"), "it is pasted as it is");
        assert!(!s.items[0].line().contains("lipe") && matches!(s.items[0].look(), Look::Link(site, _) if site == "db.example.org"));
        // Looked at for a moment.
        assert!(s.lift(i.id) && s.get(i.id).unwrap().line() == "xK9#mP2$vLq8");
        assert!(!s.get(i.id).unwrap().clone().covered().line().contains("#m"));
        assert!(s.cover() && !s.cover() && !s.get(i.id).unwrap().line().contains("#m"));
        assert!(!s.lift(s.items[1].id) && !s.lift(999));
        // Without the masks everything is as it was, but others are still asked not to keep it.
        s.judge(false);
        assert!(s.items[1].veil.is_none() && s.get(i.id).unwrap().line() == "xK9#mP2$vLq8" && s.private(&[i.id]) && !s.private(&[s.items[1].id]));
    }
    #[test]
    fn a_search_does_not_tell_what_it_is() {
        let mut s = full(&["xK9#mP2$vLq8", "le mot juste"]);
        let id = s.items[1].id;
        for lifted in [false, true] {
            for q in ["xk9#", "#mp", "vlq8", "8", "$"] {
                assert!(s.find(q, Sort::All).is_empty(), "{q}");
            }
            assert_eq!((s.find("xk9", Sort::All), s.find("password", Sort::All)), (vec![id], vec![id]), "{lifted}");
            s.lift(id);
        }
        assert_eq!(s.find("", Sort::Texts).len(), 2);
    }
    #[test]
    fn who_copied_it_knows_better() {
        let mut s = full(&["xK9#mP2$vLq8", "Ada Lovelace"]);
        let (word, name) = (s.items[1].id, s.items[0].id);
        s.say(word, false);
        s.say(name, true);
        let there = |s: &Stash| (s.get(word).unwrap().veil.is_none(), s.get(name).unwrap().line());
        assert_eq!(there(&s), (true, "Ada••••••••".to_string()));
        // It is remembered with the entry, also when the same is copied again.
        let mut s: Stash = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.judge(true);
        s.push(text("xK9#mP2$vLq8"), 900, None);
        assert_eq!(there(&s), (true, "Ada••••••••".to_string()));
        assert!(!s.private(&[word]) && s.private(&[word, name]));
        // Back to what it would be anyway: nothing is written down.
        s.say(word, true);
        s.say(name, false);
        assert!(!serde_json::to_string(&s).unwrap().contains("secret") && s.items.iter().all(|i| i.secret.is_none()));
        assert!(s.get(word).unwrap().veil.is_some());
    }
    #[test]
    fn passwords_are_forgotten_and_nothing_else() {
        let mut s = full(&["xK9#mP2$vLq8", "Bonjour", "Rk9$2vTqLm4!", "Word2024!"]);
        s.items[1].pinned = true;
        assert_eq!(s.oldest_secret(), Some(0));
        assert!(!s.forget_secrets(3600, 3599) && s.forget_secrets(3600, 3600));
        assert_eq!((s.items.len(), s.oldest_secret()), (3, Some(300)));
        assert!(s.forget_secrets(3600, 90_000) && s.items.len() == 2 && s.oldest_secret().is_none());
        assert!(!s.forget_secrets(i64::MAX, i64::MAX));
    }
    /// The list opens at a key: 500 of them must not be felt.
    #[test]
    fn five_hundred_are_judged_in_no_time() {
        let mut s = Stash::default();
        let long = "Le port ferme à 19 h, passez avant avec les deux jeux de clés. ".repeat(60);
        for n in 0..500 {
            let t = match n % 5 {
                0 => format!("xK9#mP2$vL{n}"),
                1 => format!("{long}{n}"),
                2 => format!("https://example.org/a/{n}?b=c"),
                3 => format!("let x{n} = foo.bar(baz)[{n}];"),
                _ => format!("Bonjour {n}"),
            };
            s.items.push(StashItem { id: n, at: 0, pinned: false, kind: text(&t), picture: None, source: None, secret: None, veil: None });
        }
        let t = Instant::now();
        s.judge(true);
        let took = t.elapsed();
        println!("500 entries, 100 of them long: {took:?}");
        assert_eq!(s.items.iter().filter(|i| i.veil.is_some()).count(), 100);
        assert!(took < Duration::from_millis(400));
    }
}
