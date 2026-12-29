// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Finished downloads. Which of the files that appear in a folder were really downloaded, and when they are finished (`Sieve`); which of
//! them wait in the bar, and for how long (`Shelf`); and where each of them lies when the bar grows over it (`sheet`, `line`). None of it knows
//! Windows: `platform/downloads.rs` listens to the folder and looks at the files, `shell/arrivals.rs` shows them.
use crate::{rect, Rect};
use std::time::{Duration, Instant};

// Which of them were downloaded.

/// What browsers call a file they are still writing.
const PARTS: [&str; 8] = ["crdownload", "part", "partial", "opdownload", "download", "tmp", "temp", "aria2"];
/// So long nothing may have been heard of a new name before somebody looks at the file.
const REST: u64 = 700;
/// How often it is looked at again: soon at first, and hardly ever once it takes long.
const AGAIN: [u64; 4] = [1_000, 2_000, 4_000, 5_000];
const SELDOM: (u64, u64) = (600_000, 30_000);
/// Whatever is written for longer than this is no download.
const GIVE_UP: u64 = 6 * 3_600_000;
/// The mark is written after the file, so its absence has to be seen this often.
const UNMARKED: u8 = 3;
/// A file that did not come from a part of one must have been written so many seconds ago at most: whoever moves, copies or unpacks an
/// old one keeps its time.
const FRESH: i64 = 120;
/// So many new names in such a time are no person at work: something was unpacked, or synchronised.
const FLOOD: (usize, u64) = (8, 3_000);

fn ending(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase())
}
/// Is this what a browser writes to until all of it is there?
pub fn unfinished(name: &str) -> bool {
    PARTS.contains(&ending(name).as_str()) || name.starts_with("~$") || name.starts_with(".~")
}

/// What Windows keeps about where a file is from, in its `Zone.Identifier`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub zone: u8,
    /// The site, without its `www.`.
    pub site: Option<String>,
    /// It came out of an archive on this computer, and has the mark of that.
    pub unpacked: bool,
}
impl Mark {
    pub fn parse(text: &str) -> Option<Mark> {
        let value = |k: &str| text.lines().filter_map(|l| l.trim().split_once('=')).find(|(a, _)| a.trim().eq_ignore_ascii_case(k)).map(|(_, v)| v.trim());
        let zone = value("ZoneId")?.parse().ok()?;
        let (page, file) = (value("ReferrerUrl"), value("HostUrl"));
        let local = |u: &str| u.as_bytes().get(1) == Some(&b':') || u.starts_with("\\\\") || u.to_lowercase().starts_with("file:");
        // The page somebody was on tells more than the server the file lay on.
        let site = page.and_then(site).or_else(|| file.and_then(site));
        Some(Mark { zone, site, unpacked: page.is_some_and(local) && file.is_none_or(site_of_none) })
    }
    /// From the internet, and not from a neighbour or from nowhere.
    pub fn downloaded(&self) -> bool {
        self.zone >= 3 && !self.unpacked
    }
}
fn site_of_none(url: &str) -> bool {
    site(url).is_none()
}
/// The name of the site in an address.
fn site(url: &str) -> Option<String> {
    let url = url.strip_prefix("blob:").unwrap_or(url);
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?;
    let host = host.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |h| h.0).trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (!host.is_empty() && host.len() < 254 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-[]:".contains(c))).then(|| host.to_string())
}

/// What somebody who looked at a file has found.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// It is not there any more, a folder, hidden, or only in the cloud.
    Nothing,
    /// Somebody still writes to it.
    Busy,
    /// Its size, when it was written last (seconds since 1970), and its mark.
    File { bytes: u64, written: i64, mark: Option<Mark> },
}
/// What happens in the folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    Came(String),
    Went(String),
    Renamed(String, String),
}

#[derive(Debug)]
struct Doubt {
    name: String,
    /// It had the name of a part before, so a browser has finished it.
    part: bool,
    since: u64,
    due: u64,
    tries: usize,
    unmarked: u8,
    bytes: Option<u64>,
}
/// Tells downloads from everything else that appears in the folder. Times are milliseconds of any clock that only goes forward.
#[derive(Debug, Default)]
pub struct Sieve {
    doubts: Vec<Doubt>,
    /// When names came that had not been parts before.
    came: Vec<u64>,
    /// No mark can be there: the drive cannot keep one, or somebody told Windows not to write any. Then only what had been a part counts.
    pub blind: bool,
}
impl Sieve {
    pub fn moved(&mut self, m: &Move, now: u64) {
        match m {
            Move::Came(n) => {
                if !unfinished(n) {
                    self.came.retain(|t| now - t < 2 * FLOOD.1);
                    // Of a flood it is enough to know that it is one.
                    if self.came.len() < 4 * FLOOD.0 {
                        self.came.push(now);
                    }
                    self.doubt(n, false, now);
                }
            }
            Move::Went(n) => self.doubts.retain(|d| d.name != *n),
            Move::Renamed(a, b) => {
                let was = self.doubts.iter().position(|d| d.name == *a).map(|i| self.doubts.remove(i));
                if !unfinished(b) && (unfinished(a) || was.is_some()) {
                    self.doubt(b, unfinished(a) || was.is_some_and(|d| d.part), now);
                }
            }
        }
    }
    fn doubt(&mut self, name: &str, part: bool, now: u64) {
        self.doubts.retain(|d| d.name != name);
        if part || !self.floods(now) {
            // What a browser has renamed is complete, and only its mark may still be missing.
            let due = now + if part { REST / 4 } else { REST };
            self.doubts.push(Doubt { name: name.into(), part, since: now, due, tries: 0, unmarked: 0, bytes: None });
        }
        if self.floods(now) {
            self.doubts.retain(|d| d.part);
        }
    }
    fn floods(&self, now: u64) -> bool {
        self.came.iter().filter(|t| now - **t < FLOOD.1).count() >= FLOOD.0
    }
    /// The next one to look at, if it is time for one.
    pub fn ask(&self, now: u64) -> Option<String> {
        self.doubts.iter().filter(|d| d.due <= now).min_by_key(|d| d.due).map(|d| d.name.clone())
    }
    /// When to ask again. Without anything in doubt, never.
    pub fn due(&self) -> Option<u64> {
        self.doubts.iter().map(|d| d.due).min()
    }
    /// What was found. `clock`: seconds since 1970. The size and the site, if it is a download and finished.
    pub fn looked(&mut self, name: &str, l: Look, now: u64, clock: i64) -> Option<(u64, Option<String>)> {
        let i = self.doubts.iter().position(|d| d.name == name)?;
        let d = &mut self.doubts[i];
        let later = |d: &mut Doubt| {
            d.due = now + if now - d.since > SELDOM.0 { SELDOM.1 } else { AGAIN[d.tries.min(AGAIN.len() - 1)] };
            d.tries += 1;
            now - d.since < GIVE_UP
        };
        let (stays, found) = match l {
            Look::Nothing => (false, None),
            Look::Busy => (later(d), None),
            // A place kept for a file that is written somewhere else.
            Look::File { bytes: 0, .. } => (later(d), None),
            Look::File { bytes, written, mark } => {
                let still = d.part || d.bytes.replace(bytes) == Some(bytes);
                match mark {
                    _ if !d.part && clock - written > FRESH => (false, None),
                    Some(m) if !m.downloaded() => (false, None),
                    Some(m) if still => (false, Some((bytes, m.site))),
                    Some(_) => (later(d), None),
                    // Whoever writes without a pause gets no mark yet.
                    None if !still => (later(d), None),
                    None if self.blind => (false, d.part.then_some((bytes, None))),
                    None => {
                        d.unmarked += 1;
                        (later(d) && d.unmarked < UNMARKED, None)
                    }
                }
            }
        };
        if !stays {
            self.doubts.remove(i);
        }
        found
    }
}

// What may be done with them.

/// Files that do something when they are opened. A click never opens them, and nothing in them is looked at for a picture.
const RISKY: &str = " ade adp app appinstaller application appref-ms appx appxbundle bas bat chm cmd com cpl crt diagcab dll exe fxp gadget hlp hta img inf ins iso isp \
    its jar jnlp js jse ksh lnk mad maf mda mdb mde msc msh msh1 msh2 msi msix msixbundle msp mst ocx ops osd pcd pif pl plg ppkg prf prg printerexport ps1 ps1xml ps2 ps2xml psc1 psc2 \
    psd1 psdm1 psm1 py pyc pyw pyz pyzw rb rdp reg scf scr sct search-ms searchconnector-ms settingcontent-ms sh shb shs sys theme themepack udl url vb vbe vbp vbs vhd vhdx \
    vsmacros vsw webpnp website wsb ws wsc wsf wsh xbap xll xnk ";
const PICTURES: [&str; 8] = ["jpg", "jpeg", "png", "gif", "bmp", "webp", "jfif", "avif"];
/// Larger ones would take long to read for so small a picture.
const LARGEST: u64 = 60 << 20;

/// The ending Windows goes by. It ignores dots and spaces at the end of a name.
pub fn kind(name: &str) -> String {
    ending(name.trim_end_matches(['.', ' ']))
}
pub fn risky(name: &str) -> bool {
    let k = kind(name);
    !k.is_empty() && RISKY.contains(&format!(" {k} "))
}
/// Can it be shown as what it is?
pub fn picture(name: &str, bytes: u64) -> bool {
    bytes <= LARGEST && PICTURES.contains(&kind(name).as_str())
}
/// A name as it can be shown: signs that turn the direction of writing around would let `gpj.exe` look like `exe.jpg`.
pub fn plain(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{061c}' | '\u{feff}')).collect()
}
/// The same, no longer than `fits` allows. What is left out is in the middle, for the ending is what matters.
pub fn shorten(name: &str, fits: impl Fn(&str) -> bool) -> String {
    let all: Vec<char> = plain(name).chars().collect();
    let whole: String = all.iter().collect();
    if fits(&whole) {
        return whole;
    }
    let tail = (kind(name).chars().count() + 5).min(all.len() / 2).min(16);
    let cut = |n: usize| {
        let head: String = all[..n].iter().collect();
        format!("{}…{}", head.trim_end(), all[all.len() - tail..].iter().collect::<String>().trim_start())
    };
    let (mut a, mut b) = (1, all.len() - tail);
    while a < b {
        let m = (a + b).div_ceil(2);
        if fits(&cut(m)) {
            a = m;
        } else {
            b = m - 1;
        }
    }
    cut(a.min(all.len() - tail))
}

// Those that wait.

/// What it shows itself as, and whether a click may open it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// The picture that it is.
    Picture,
    /// The icon of its kind.
    Kind,
    /// The same, and it would do something when it is opened.
    Risky,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub id: u64,
    pub path: String,
    pub name: String,
    pub bytes: u64,
    /// The site it is from, if Windows knows.
    pub site: Option<String>,
    pub face: Face,
    /// How long it still stays; none: until somebody takes it away.
    left: Option<Duration>,
}
/// No more than these are kept. Whoever fetches a hundred files finds them in the folder.
pub const MOST: usize = 24;
/// Their numbers go from one to this, and begin again.
pub const NUMBERS: u64 = 999;
/// After somebody was at them they stay for so long at least, however short their time is.
const LINGER: Duration = Duration::from_secs(4);

/// The downloads at the side of the screen, the newest first. Their time only passes while they can be seen and nobody is at them.
#[derive(Debug, Default)]
pub struct Shelf {
    pub items: Vec<Arrival>,
    next: u64,
    /// Since when the time runs that nobody has taken off them yet.
    since: Option<Instant>,
}
impl Shelf {
    /// Another one is finished. The same file fetched once more takes the place of the one before.
    pub fn put(&mut self, path: String, bytes: u64, site: Option<String>, face: Face, stay: Option<Duration>, now: Instant) -> u64 {
        self.pass(now);
        self.items.retain(|a| !same(&a.path, &path));
        // Small numbers, for a place on the screen is known by them. Nobody is left of the one that had it a thousand files ago.
        self.next = (1..=NUMBERS).map(|i| (self.next + i - 1) % NUMBERS + 1).find(|n| self.get(*n).is_none()).unwrap_or(1);
        let name = path.rsplit(['\\', '/']).next().unwrap_or_default().to_string();
        self.items.insert(0, Arrival { id: self.next, name, path, bytes, site, face, left: stay });
        self.items.truncate(MOST);
        self.next
    }
    pub fn get(&self, id: u64) -> Option<&Arrival> {
        self.items.iter().find(|a| a.id == id)
    }
    pub fn take(&mut self, id: u64) -> bool {
        let n = self.items.len();
        self.items.retain(|a| a.id != id);
        n != self.items.len()
    }
    /// Something happened to files in their folder: those that are gone go, and those with another name have that.
    pub fn moved(&mut self, folder: &str, m: &Move) -> bool {
        let at = |n: &str| format!("{}\\{n}", folder.trim_end_matches('\\'));
        match m {
            Move::Came(_) => false,
            Move::Went(n) => {
                let (p, n) = (at(n), self.items.len());
                self.items.retain(|a| !same(&a.path, &p));
                n != self.items.len()
            }
            Move::Renamed(a, b) => {
                let (a, to) = (at(a), at(b));
                // A browser may put a finished file over the place it had kept for it.
                let Some(i) = self.items.iter().position(|x| same(&x.path, &a)) else { return false };
                let bytes = self.items[i].bytes;
                (self.items[i].path, self.items[i].name) = (to, b.clone());
                self.items[i].face = match self.items[i].face {
                    _ if risky(b) => Face::Risky,
                    Face::Picture if !picture(b, bytes) => Face::Kind,
                    f => f,
                };
                true
            }
        }
    }
    fn pass(&mut self, now: Instant) {
        if let Some(t) = &mut self.since {
            let gone = now.saturating_duration_since(std::mem::replace(t, now));
            self.items.iter_mut().filter_map(|a| a.left.as_mut()).for_each(|l| *l = l.saturating_sub(gone));
        }
    }
    /// Whether the time runs. After it stood still nothing goes from under somebody's hand.
    pub fn run(&mut self, on: bool, now: Instant) {
        self.pass(now);
        if on && self.since.is_none() {
            self.items.iter_mut().filter_map(|a| a.left.as_mut()).for_each(|l| *l = (*l).max(LINGER));
            self.since = Some(now);
        } else if !on {
            self.since = None;
        }
    }
    /// Somebody has chosen another time. It begins anew for all of them.
    pub fn stay(&mut self, stay: Option<Duration>, now: Instant) {
        self.pass(now);
        self.items.iter_mut().for_each(|a| a.left = stay);
    }
    /// Take away those whose time is up. `true` if there were any.
    pub fn sweep(&mut self, now: Instant) -> bool {
        self.pass(now);
        let n = self.items.len();
        // A clock may wake a little early.
        self.items.retain(|a| a.left.is_none_or(|l| l > Duration::from_millis(5)));
        n != self.items.len()
    }
    /// When the next one goes. While the time stands still, never.
    pub fn due(&self) -> Option<Instant> {
        Some(self.since? + self.items.iter().filter_map(|a| a.left).min()?)
    }
}
/// Windows does not tell `A.txt` from `a.txt`.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

// Where they lie.

/// How high a line of the list is.
pub const ROW: f32 = 36.0;
/// Between the last line and the edge of the sheet, and beside them.
pub const PAD: f32 = 4.0;
/// How wide the sheet is over a parcel that says no name.
const SHEET: f32 = 212.0;
/// More lines than that are turned through. One is cut then, which says that there are more.
const LINES: usize = 8;
const CUT: f32 = 7.6;
/// What of the bar is left beside the parcel belongs to it, if it is no more than that.
const BESIDE: f32 = 18.0;

/// The bar with its end grown over the parcel. `at` goes over all of the height of the bar as well, so it begins as nothing but the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub at: Rect,
    /// On which sides it ends where the bar does.
    pub flush: (bool, bool),
    /// From where to where the lines go: over a parcel with a name exactly as it does.
    pub lines: (f32, f32),
}
/// How high all lines are, and how much of that can be seen. `room`: from the bar to the other edge of the screen.
pub fn lines(n: usize, room: f32) -> (f32, f32) {
    let all = n as f32 * ROW;
    let most = if n > LINES { CUT * ROW } else { all };
    (all, most.min(((room - 3.0 * PAD) / ROW).floor().max(1.0) * ROW))
}
/// `base`: the piece of the bar the parcel lies on. `high`: what is seen of the lines. `top`: the bar is at the top.
pub fn sheet(base: Rect, parcel: Rect, high: f32, top: bool) -> Sheet {
    let (mut a, mut b) = (parcel.x, parcel.right());
    let flush = (a - base.x <= BESIDE, base.right() - b <= BESIDE);
    // Without a name in the bar the lines still have one, as far as there is a bar to grow out of.
    let more = (SHEET - (b - a)).max(0.0);
    match flush {
        (true, true) => {}
        (true, false) => b += more,
        (false, true) => a -= more,
        _ => (a, b) = (a - more / 2.0, b + more / 2.0),
    }
    let flush = (flush.0 || a - base.x <= BESIDE, flush.1 || base.right() - b <= BESIDE);
    let lines = (a.max(base.x), b.min(base.right()));
    (a, b) = (if flush.0 { base.x } else { a }, if flush.1 { base.right() } else { b });
    let up = if high > 0.0 { high + PAD } else { 0.0 };
    Sheet { at: rect(a, if top { base.y } else { base.y - up }, b - a, base.h + up), flush, lines }
}
/// Line number `i` from the bar on, turned on by `by`. `edge`: where the bar ends and the lines begin. `beside`: from where to where they go.
pub fn line(i: usize, edge: f32, beside: (f32, f32), by: f32, top: bool) -> Rect {
    let from = i as f32 * ROW - by;
    rect(beside.0, if top { edge + from } else { edge - from - ROW }, beside.1 - beside.0, ROW)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEB: &str = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.exemple.fr/photos?album=3\r\nHostUrl=https://cdn-7.serveur.net/x/y.jpg\r\n";
    fn came(n: &str) -> Move {
        Move::Came(n.into())
    }
    fn renamed(a: &str, b: &str) -> Move {
        Move::Renamed(a.into(), b.into())
    }
    fn file(bytes: u64, written: i64, mark: Option<&str>) -> Look {
        Look::File { bytes, written, mark: mark.map(|m| Mark::parse(m).unwrap()) }
    }
    /// Looks at the files whenever that is wanted, until `end`, and says what was found and how often somebody looked.
    fn run(s: &mut Sieve, mut now: u64, end: u64, look: impl Fn(&str, u64) -> Look) -> (Vec<(String, u64)>, usize) {
        let (mut out, mut looks) = (vec![], 0);
        while let Some(t) = s.due().filter(|t| *t <= end) {
            now = now.max(t);
            while let Some(n) = s.ask(now) {
                looks += 1;
                if s.looked(&n, look(&n, now), now, 1000 + now as i64 / 1000).is_some() {
                    out.push((n, now));
                }
            }
        }
        (out, looks)
    }

    #[test]
    fn the_mark_says_where_it_is_from() {
        let m = Mark::parse(WEB).unwrap();
        assert_eq!((m.zone, m.site.as_deref(), m.downloaded()), (3, Some("exemple.fr"), true));
        let site = |t: &str| Mark::parse(&format!("[ZoneTransfer]\nZoneId=3\n{t}")).unwrap().site;
        assert_eq!(site("HostUrl=about:internet"), None);
        assert_eq!(site("HostUrl=blob:https://mail.exemple.fr/1234"), Some("mail.exemple.fr".into()));
        assert_eq!(site("HostUrl=https://moi:secret@Exemple.fr:8443/a"), Some("exemple.fr".into()), "never a name or a password");
        assert_eq!(site("HostUrl=https://exem\u{202e}ple.fr/a"), None);
        assert_eq!(site(""), None);
        assert!(Mark::parse("").is_none() && Mark::parse("ZoneId=x").is_none());
        assert!(!Mark::parse("ZoneId=1").unwrap().downloaded(), "from the network at home");
        let out = Mark::parse("[ZoneTransfer]\nZoneId=3\nReferrerUrl=C:\\Users\\a\\Downloads\\photos.zip").unwrap();
        assert!(out.unpacked && !out.downloaded() && out.site.is_none());
    }
    #[test]
    fn what_a_browser_renames_is_there_at_once() {
        let mut s = Sieve::default();
        for m in [came("Unconfirmed 12.crdownload"), came("a.pdf.part"), came("x.tmp"), came("y.opdownload")] {
            s.moved(&m, 0);
        }
        assert_eq!((s.due(), s.ask(1_000_000)), (None, None), "nobody looks while it is written, however long that takes");
        s.moved(&renamed("Unconfirmed 12.crdownload", "Facture.pdf"), 9_000_000);
        let (found, looks) = run(&mut s, 9_000_000, 9_100_000, |_, _| file(10, 0, Some(WEB)));
        assert_eq!((found, looks, s.due()), (vec![("Facture.pdf".into(), 9_000_175)], 1, None));
    }
    /// Firefox keeps the name with an empty file, and puts the finished one over it.
    #[test]
    fn an_empty_file_only_keeps_a_place() {
        let mut s = Sieve::default();
        s.moved(&came("film.mp4"), 0);
        s.moved(&came("x7.mp4.part"), 10);
        let (found, looks) = run(&mut s, 0, 60_000, |_, _| file(0, 1000, None));
        assert!(found.is_empty() && looks < 16, "{looks}");
        s.moved(&Move::Went("film.mp4".into()), 60_000);
        assert_eq!(s.due(), None);
        s.moved(&renamed("x7.mp4.part", "film.mp4"), 60_000);
        // The mark comes a little later.
        let (found, _) = run(&mut s, 60_000, 90_000, |_, t| file(10, 0, (t > 61_000).then_some(WEB)));
        assert_eq!(found.len(), 1);
    }
    #[test]
    fn who_writes_directly_is_waited_for() {
        let mut s = Sieve::default();
        s.moved(&came("gros.iso"), 0);
        // Half an hour during which nobody else may read it, and then a moment without a mark.
        let look = |_: &str, t: u64| if t < 1_800_000 { Look::Busy } else { file(9, 1000 + t as i64 / 1000, Some(WEB)) };
        let (found, looks) = run(&mut s, 0, 2_000_000, look);
        assert_eq!(found.len(), 1);
        assert!(found[0].1 < 1_870_000 && looks < 180, "{looks} looks, found at {}", found[0].1);
        // Whoever lets others read meanwhile is only finished when it does not grow any more.
        s.moved(&came("lent.bin"), 0);
        let (found, _) = run(&mut s, 0, 90_000, |_, t| file(t.min(20_000), 1000 + t as i64 / 1000, Some(WEB)));
        assert!(found[0].1 > 20_000, "{found:?}");
        // And nobody waits for ever.
        s.moved(&came("journal.log"), 0);
        let (found, looks) = run(&mut s, 0, u64::MAX, |_, _| Look::Busy);
        assert!(found.is_empty() && s.due().is_none() && looks < 1000);
    }
    #[test]
    fn what_was_not_downloaded_does_not_come() {
        let none = |m: Move, l: Look| {
            let mut s = Sieve::default();
            s.moved(&m, 0);
            let (found, looks) = run(&mut s, 0, 100_000, |_, _| l.clone());
            assert!(found.is_empty() && looks <= 5 && s.due().is_none(), "{m:?}");
        };
        none(came("note.txt"), file(5, 1000, None));
        none(came("Nouveau dossier"), Look::Nothing);
        none(came("ancien.pdf"), file(5, 1000 - 86_400, Some(WEB)));
        none(came("extrait.jpg"), file(5, 1000, Some("ZoneId=3\nReferrerUrl=C:\\x\\photos.zip")));
        none(came("reseau.doc"), file(5, 1000, Some("ZoneId=1")));
        // Another name for a file that has been there for long.
        let mut s = Sieve::default();
        s.moved(&renamed("a.pdf", "b.pdf"), 0);
        assert_eq!(s.due(), None);
        // A new one that gets another name right away is still the same.
        s.moved(&came("a.pdf"), 0);
        s.moved(&renamed("a.pdf", "b.pdf"), 100);
        assert_eq!(run(&mut s, 0, 10_000, |_, _| file(5, 1000, Some(WEB))).0[0].0, "b.pdf");
    }
    #[test]
    fn a_thousand_files_at_once_are_no_downloads() {
        let mut s = Sieve::default();
        s.moved(&renamed("1.crdownload", "vrai.zip"), 0);
        for i in 0..1000 {
            s.moved(&came(&format!("{i}.jpg")), i / 10);
        }
        assert!(s.came.len() <= 32);
        let (found, looks) = run(&mut s, 0, 100_000, |_, _| file(5, 1000, Some(WEB)));
        assert_eq!((found.len(), looks), (1, 1), "only the one a browser has finished");
        // Twenty pictures somebody has asked for do come: each was a part before.
        for i in 0..20 {
            s.moved(&came(&format!("{i}.crdownload")), 200_000);
            s.moved(&renamed(&format!("{i}.crdownload"), &format!("{i}.jpg")), 200_000 + i);
        }
        assert_eq!(run(&mut s, 200_000, 300_000, |_, _| file(5, 0, Some(WEB))).0.len(), 20);
    }
    #[test]
    fn what_does_something_is_known() {
        for n in ["Setup.exe", "a.MSI", "x.ps1", "x.bat", "x.lnk", "facture.pdf.js", "piege.exe. ", "a.iso", "x.url", "m.scr"] {
            assert!(risky(n) && !picture(n, 1), "{n}");
        }
        for n in ["photo.jpg", "a.pdf", "exe", "sans nom", "a.zip", "x.e xe", ""] {
            assert!(!risky(n), "{n}");
        }
        assert!(picture("a.JPG", 1) && !picture("a.jpg", LARGEST + 1) && !picture("a.svg", 1) && !picture("a.jpg.exe", 1));
        assert_eq!(plain("photo_\u{202e}gpj.exe"), "photo_gpj.exe");
    }
    #[test]
    fn the_ending_can_always_be_read() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(shorten("court.pdf", fits(20)), "court.pdf");
        let s = shorten("Relevé de compte joint, décembre 2026 (définitif).pdf", fits(24));
        assert!(s.ends_with(").pdf") && s.starts_with("Relevé") && s.chars().count() <= 24, "{s}");
        assert!(shorten("facture.pdf                                   .exe", fits(20)).ends_with(".exe"));
        assert!(shorten(&"é".repeat(400), fits(20)).chars().count() <= 20);
        assert_eq!(shorten("abcdef.gh", fits(0)).chars().filter(|c| *c == '…').count(), 1, "there is always something");
    }

    const S: Duration = Duration::from_secs(1);
    fn shelf(n: u32, stay: Option<Duration>, now: Instant) -> Shelf {
        let mut s = Shelf::default();
        for i in 0..n {
            s.put(format!(r"C:\D\{i}.pdf"), 5, None, Face::Kind, stay, now);
        }
        s
    }
    #[test]
    fn time_only_passes_while_nobody_is_there() {
        let t = Instant::now();
        let mut s = shelf(1, Some(30 * S), t);
        assert_eq!(s.due(), None, "it has not been seen yet");
        s.run(true, t + 100 * S);
        assert_eq!(s.due(), Some(t + 130 * S));
        // The pointer comes after twenty seconds and stays for an hour.
        s.run(false, t + 120 * S);
        assert!(!s.sweep(t + 3600 * S) && s.due().is_none());
        s.run(true, t + 3720 * S);
        assert_eq!(s.due(), Some(t + 3730 * S), "ten seconds were left");
        s.run(false, t + 3729 * S);
        s.run(true, t + 4000 * S);
        assert_eq!(s.due(), Some(t + 4004 * S), "and never less than a moment");
        assert!(!s.sweep(t + 4003 * S) && s.sweep(t + 4004 * S) && s.items.is_empty() && s.due().is_none());
    }
    #[test]
    fn the_oldest_goes_first_and_some_stay() {
        let t = Instant::now();
        let mut s = shelf(1, Some(30 * S), t);
        s.run(true, t);
        s.put(r"C:\D\b.pdf".into(), 5, None, Face::Kind, Some(30 * S), t + 10 * S);
        assert_eq!(s.due(), Some(t + 30 * S));
        assert!(s.sweep(t + 30 * S));
        assert_eq!((s.items.len(), s.items[0].name.as_str(), s.due()), (1, "b.pdf", Some(t + 40 * S)));
        s.stay(None, t + 31 * S);
        assert!(s.due().is_none() && !s.sweep(t + 999_999 * S));
        s.stay(Some(10 * S), t + 40 * S);
        assert_eq!(s.due(), Some(t + 50 * S), "another time begins anew");
    }
    #[test]
    fn it_goes_along_with_the_file() {
        let t = Instant::now();
        let mut s = shelf(3, None, t);
        assert!(!s.moved(r"C:\D", &came("new.pdf")) && !s.moved(r"C:\Other", &Move::Went("1.pdf".into())));
        assert!(s.moved(r"C:\D\", &renamed("1.PDF", "Bail.pdf")) && s.items[1].name == "Bail.pdf" && s.items[1].path == r"C:\D\Bail.pdf");
        assert!(s.moved(r"C:\D", &Move::Went("Bail.pdf".into())) && s.items.len() == 2);
        let old = s.items[0].id;
        let new = s.put(r"c:\d\2.pdf".into(), 9, None, Face::Kind, None, t);
        assert!(s.items.len() == 2 && s.get(old).is_none() && s.get(new).unwrap().bytes == 9, "the same file is there once");
        assert!(s.take(new) && !s.take(new));
        let all = shelf(100, None, t);
        assert_eq!((all.items.len(), all.items[0].name.as_str()), (MOST, "99.pdf"));
    }
    #[test]
    fn the_bar_grows_over_the_parcel() {
        let (base, parcel) = (rect(500.0, 1030.0, 900.0, 42.0), rect(1187.0, 1031.0, 212.0, 40.0));
        let s = sheet(base, parcel, 3.0 * ROW, false);
        assert_eq!((s.at, s.flush), (rect(1187.0, 1030.0 - 112.0, 213.0, 154.0), (false, true)), "as wide as the parcel, up to the end of the bar");
        assert_eq!(sheet(base, parcel, 0.0, false).at.h, base.h, "it begins as the bar");
        let t = sheet(Rect { y: 8.0, ..base }, parcel, ROW, true);
        assert_eq!((t.at.y, t.at.h), (8.0, 82.0), "at the top it grows down");
        // An island is all the parcel's own, however small it is.
        for w in [42.0, 212.0] {
            let own = rect(1000.0, 1030.0, w, 36.0);
            assert_eq!(sheet(own, own, ROW, false).at, rect(1000.0, 990.0, w, 76.0));
        }
        // A small one at either end, one in the middle of a strip, and one on a piece hardly wider than it.
        let small = |x: f32| rect(x, 1031.0, 42.0, 40.0);
        assert_eq!(sheet(base, small(1357.0), ROW, false).at.x, 1400.0 - 213.0);
        assert_eq!(sheet(base, small(501.0), ROW, false).at.right(), 713.0);
        let m = sheet(base, small(900.0), ROW, false);
        assert_eq!((m.at.w, m.flush), (212.0, (false, false)));
        assert_eq!(sheet(rect(900.0, 1030.0, 112.0, 42.0), small(969.0), ROW, false).at.w, 112.0, "never past the bar");
    }
    #[test]
    fn many_of_them_are_turned_through() {
        assert_eq!(lines(3, 1000.0), (108.0, 108.0));
        assert_eq!(lines(8, 1000.0), (288.0, 288.0));
        let (all, seen) = lines(20, 1000.0);
        assert!(all == 720.0 && seen > 7.0 * ROW && seen < 8.0 * ROW && seen % ROW != 0.0, "one is cut");
        assert_eq!(lines(8, 200.0).1, 5.0 * ROW, "a small screen");
        // The nearest lies on the bar, the others go away from it, and turning brings those that are further.
        let at = |i, by, top| line(i, 1000.0, (10.0, 222.0), by, top);
        assert_eq!((at(0, 0.0, false), at(1, 0.0, false).y, at(1, 36.0, false).y), (rect(10.0, 964.0, 212.0, 36.0), 928.0, 964.0));
        assert_eq!((at(0, 0.0, true).y, at(2, 10.0, true).y), (1000.0, 1062.0));
    }
}
