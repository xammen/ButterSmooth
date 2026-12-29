//! Things the user keeps: to-dos, own events, screen time. Plain JSON files, written atomically.
use crate::date::Date;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;

/// Files that are there and could not be read. Nothing may take their place before they have been set aside.
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
fn unread() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    UNREAD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The text of a file, or `None` if there is no such file. One that is not proper text is copied to `.bad` first.
pub fn read(path: &Path) -> Option<String> {
    let b = bytes(path)?;
    if let Some(b) = b.strip_prefix(&[0xff, 0xfe]) {
        // What Notepad calls Unicode.
        let (pairs, tail) = b.as_chunks::<2>();
        let units: Vec<_> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let text = String::from_utf16(&units);
        if !tail.is_empty() || text.is_err() {
            put_aside(path, true);
        }
        return Some(text.unwrap_or_else(|_| String::from_utf16_lossy(&units)));
    }
    let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&b);
    if std::str::from_utf8(b).is_err() {
        put_aside(path, true);
    }
    Some(String::from_utf8_lossy(b).into_owned())
}
/// What is in a file, or `None` if there is no such file. What the program cannot read it would replace with the next save, so a
/// file that is busy is tried again, and then set aside.
pub fn bytes(path: &Path) -> Option<Vec<u8>> {
    for wait in [0, 50, 150, 400, 900] {
        std::thread::sleep(Duration::from_millis(wait));
        match std::fs::read(path) {
            Ok(b) => return Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => {}
        }
    }
    set_aside(path);
    None
}
/// Call it `.bad`, so that nothing is written over it.
pub fn set_aside(path: &Path) {
    put_aside(path, false);
}
/// The same, or with a copy where some of it is still of use.
pub fn put_aside(path: &Path, copy: bool) {
    if keep_bad(path, copy).is_err() {
        // Whoever has it does not even let it be renamed, or there is no room for a copy. That is made up for before the next save.
        unread().push(path.into());
    }
}

/// Puts a file aside as `.bad`, with the time of now: it would keep its old one, and how long ago this happened matters.
fn keep_bad(path: &Path, copy: bool) -> std::io::Result<()> {
    // The one from before may be all there was, and this one what was begun after it. So each has a name of its own, up to a point.
    let same = |p: &PathBuf| std::fs::read(p).ok().zip(std::fs::read(path).ok()).is_some_and(|(a, b)| a == b);
    let names = || std::iter::once(path.with_extension("bad")).chain((2..=9).map(|n| path.with_extension(format!("{n}.bad"))));
    let bad = names().find(|p| !p.exists() || same(p)).or(names().last()).unwrap_or_default();
    if copy {
        std::fs::copy(path, &bad)?;
    } else {
        std::fs::rename(path, &bad)?;
    }
    let _ = std::fs::File::options().write(true).open(&bad).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    Ok(())
}

/// Reads a file, or gives the default. A file that makes no sense is kept as `.bad`, also when most of it does:
/// of a list only the entries are left out that nobody can read.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Some(text) = read(path) else { return T::default() };
    let (all, whole) = parse(text.as_bytes());
    if !whole {
        put_aside(path, all.is_some());
    }
    all.unwrap_or_default()
}
/// What can be read of a file, and whether that is all of it.
pub fn parse<T: DeserializeOwned>(text: &[u8]) -> (Option<T>, bool) {
    match serde_json::from_slice(text) {
        Ok(all) => (Some(all), true),
        Err(_) => (serde_json::from_slice(text).ok().and_then(sound), false),
    }
}
/// What there is without the entries that do not fit, in the list itself or in the lists of an object.
fn sound<T: DeserializeOwned>(mut all: Value) -> Option<T> {
    let fits = |v: Value| serde_json::from_value::<T>(v).is_ok();
    match &mut all {
        Value::Array(list) => list.retain(|x| fits(Value::Array(vec![x.clone()]))),
        Value::Object(o) => {
            // Each entry is tried alone, next to what is no list.
            let mut rest = o.clone();
            rest.values_mut().filter_map(Value::as_array_mut).for_each(Vec::clear);
            for (key, list) in o.iter_mut().filter_map(|(k, v)| Some((k, v.as_array_mut()?))) {
                list.retain(|x| {
                    let mut one = rest.clone();
                    one.insert(key.clone(), Value::Array(vec![x.clone()]));
                    fits(Value::Object(one))
                });
            }
        }
        _ => {}
    }
    serde_json::from_value(all).ok()
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    write_atomic(path, serde_json::to_string_pretty(value)?.as_bytes())
}

/// Written beside it under a name of its own, since several threads and two copies of the program may save the same file at once,
/// and then put in its place.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if unread().iter().any(|p| p == path) {
        match keep_bad(path, false) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => unread().retain(|p| p != path),
        }
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Relaxed)));
    let tmp = path.with_file_name(name);
    let write = || {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        // Or a power cut could leave the new name with nothing behind it.
        f.sync_all()
    };
    write().and_then(|()| replace(&tmp, path)).inspect_err(|_| drop(std::fs::remove_file(&tmp)))
}
/// Whoever looks for viruses or makes a backup may have the file open for a moment, and it cannot be replaced then.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    for ms in [5, 15, 40, 90] {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => std::thread::sleep(Duration::from_millis(ms)),
            r => return r,
        }
    }
    std::fs::rename(from, to)
}
/// Removes what was being written when the program or the computer went down. Nobody writes for an hour.
pub fn tidy(dir: &Path) {
    let old = |m: std::fs::Metadata| m.is_file() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|t| t > Duration::from_secs(3600)));
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "tmp") && e.metadata().is_ok_and(old) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// A timer that outlives a restart of the program.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptTimer {
    pub total: i64,
    /// Milliseconds that were left when it was written down.
    pub left: i64,
    /// That moment, in seconds since 1970.
    pub at: i64,
    pub paused: bool,
    pub focus: bool,
}
impl KeptTimer {
    /// Milliseconds left now, if it still runs.
    pub fn now(&self, utc: i64) -> Option<i64> {
        let gone = if self.paused { 0 } else { (utc - self.at).max(0) * 1000 };
        Some(self.left - gone).filter(|l| self.total > 0 && *l > 0)
    }
}

/// The screen stays on, for some time or until somebody has enough of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Awake {
    pub on: bool,
    /// In seconds since 1970, if it ends by itself.
    pub until: Option<i64>,
}
impl Awake {
    pub fn new(now: i64, secs: Option<i64>) -> Awake {
        Awake { on: true, until: secs.map(|s| now + s) }
    }
    /// Whether it goes on.
    pub fn lasts(&self, now: i64) -> bool {
        self.on && self.until.is_none_or(|u| u > now)
    }
    /// The seconds that are left, by whole minutes: the last one is one until it is over.
    pub fn left(&self, now: i64) -> Option<i64> {
        self.until.map(|u| ((u - now).max(0) + 59) / 60 * 60)
    }
}

fn no<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    #[serde(default)]
    pub done: bool,
    pub day: Date,
    /// It belongs to no day. `day` is when it was written down, or done.
    #[serde(default, skip_serializing_if = "no")]
    pub loose: bool,
    /// Which of the colours for entries, see `Palette::tag`.
    #[serde(default, skip_serializing_if = "no")]
    pub color: u8,
}

/// Something the user has written down for a day. What came after `start` is left out of the file where it says nothing, so
/// a file of before is read as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnEvent {
    pub title: String,
    /// Local seconds, of the first time if there are several.
    pub start: i64,
    /// How long it takes, in minutes. 0: nobody said.
    #[serde(default, skip_serializing_if = "no")]
    pub minutes: i64,
    #[serde(default, skip_serializing_if = "no")]
    pub all_day: bool,
    /// So many minutes before it begins it rings.
    #[serde(default, skip_serializing_if = "no")]
    pub remind: Option<i64>,
    #[serde(default, skip_serializing_if = "no")]
    pub repeat: Repeat,
    /// The days of a repetition on which it does not take place.
    #[serde(default, skip_serializing_if = "no")]
    pub skip: Vec<Date>,
    /// The days on which it was ticked off.
    #[serde(default, skip_serializing_if = "no")]
    pub done: Vec<Date>,
    #[serde(default, skip_serializing_if = "no")]
    pub color: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Often {
    #[default]
    Once,
    Daily,
    /// From Monday to Friday.
    Weekdays,
    Weekly,
    Monthly,
    Yearly,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Repeat {
    pub often: Often,
    /// Every so many of them; 0 and 1 are the same.
    pub every: u8,
}
impl Repeat {
    pub fn new(often: Often, every: u8) -> Repeat {
        Repeat { often, every: if every == 1 { 0 } else { every } }
    }
    pub fn on(self) -> bool {
        self.often != Often::Once
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ScreenTime {
    /// Day → app → seconds.
    pub days: BTreeMap<String, BTreeMap<String, i64>>,
}

impl ScreenTime {
    pub fn add(&mut self, day: Date, app: &str, secs: i64) {
        *self.days.entry(day.key()).or_default().entry(app.to_string()).or_default() += secs;
        // A clock can be wrong by years, and then every day there is would be old. It is right once it has shown a few of them.
        let oldest = day.add(-60).key();
        if self.days.range(oldest.clone()..=day.key()).count() > 2 {
            self.days.retain(|k, _| *k >= oldest);
        }
    }
    pub fn total(&self, day: Date) -> i64 {
        self.days.get(&day.key()).map_or(0, |d| d.values().sum())
    }
    /// How much higher in the search an app belongs that was used a lot in the last two weeks: an hour makes a difference, a
    /// hundred hours not a much bigger one.
    pub fn usual(&self, day: Date) -> std::collections::HashMap<String, i32> {
        let mut secs = std::collections::HashMap::<&str, i64>::new();
        for (app, s) in self.days.range(day.add(-14).key()..=day.key()).flat_map(|d| d.1) {
            *secs.entry(app).or_default() += s;
        }
        secs.into_iter().map(|(a, s)| (a.to_string(), (40.0 * (1.0 + s.max(0) as f64 / 3600.0).log2()).min(120.0) as i32)).filter(|x| x.1 > 0).collect()
    }
    pub fn top(&self, day: Date, n: usize) -> Vec<(String, i64)> {
        let mut v: Vec<_> = self.days.get(&day.key()).into_iter().flatten().map(|(a, s)| (a.clone(), *s)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

/// ButterSmooth is removed and the settings stay: what nobody would miss goes, copies of what is elsewhere and notes of the program to itself.
pub fn forget(dir: &Path) {
    for f in ["claude.json", "crash.txt", "report.json", "update.json", "timer.json", "habits.json", "windows-settings.json", "resume.bin"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let _ = std::fs::remove_dir_all(dir.join("calendars"));
    // Only goes if nothing is left in it.
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_screen_stays_on_for_a_while() {
        let a = Awake::new(1000, Some(3600));
        assert_eq!((a.left(1000), a.left(1001), a.left(1061), a.left(4599), a.left(9999)), (Some(3600), Some(3600), Some(3540), Some(60), Some(0)));
        assert!(a.lasts(4599) && !a.lasts(4600));
        let a = Awake::new(1000, None);
        assert!(a.lasts(i64::MAX) && a.left(5).is_none());
        assert!(!Awake::default().lasts(0), "no file, or one that says nothing");
    }
    #[test]
    fn a_timer_goes_on() {
        let t = KeptTimer { total: 600, left: 90_000, at: 1000, paused: false, focus: true };
        assert_eq!((t.now(1002), t.now(990), t.now(1090)), (Some(88_000), Some(90_000), None));
        assert_eq!(KeptTimer { paused: true, ..t }.now(5000), Some(90_000));
        assert_eq!(KeptTimer::default().now(0), None);
    }
    #[test]
    fn what_is_used_a_lot_counts_more_but_not_without_end() {
        let (mut s, day) = (ScreenTime::default(), Date::new(2026, 5, 20));
        s.add(day, "often", 3600 * 500);
        s.add(day.add(-13), "some", 3600);
        s.add(day.add(-14), "some", 7200);
        s.add(day.add(-30), "once", 3600 * 90);
        s.add(day, "glance", 20);
        let u = s.usual(day);
        assert_eq!((u.len(), u["often"], u["some"]), (2, 120, 80));
    }
    #[test]
    fn a_wrong_clock_forgets_nothing() {
        let (mut s, day) = (ScreenTime::default(), Date::new(2026, 5, 20));
        (0..80).for_each(|n| s.add(day.add(n), "app", 60));
        assert_eq!(s.days.len(), 61);
        let (last, wrong) = (day.add(79), Date::new(2087, 1, 1));
        s.add(wrong, "app", 60);
        s.add(wrong.add(1), "app", 60);
        assert_eq!(s.days.len(), 63);
        assert_eq!(s.usual(last), ScreenTime { days: s.days.clone().into_iter().filter(|d| d.0 <= last.key()).collect() }.usual(last), "what is still to come was not used yet");
        s.add(last.add(1), "app", 60);
        assert!(s.total(last) == 60 && s.total(last.add(-40)) == 60);
        // Somebody who was away for long is not wrong.
        (0..3).for_each(|n| s.add(last.add(200 + n), "app", 60));
        assert_eq!(s.total(last), 0);
    }
    #[test]
    fn a_second_broken_file_does_not_replace_the_first() {
        let p = std::env::temp_dir().join(format!("buttersmooth-twice-{}.json", std::process::id()));
        for text in ["{all there was", "{little", "{little", "[1, \"two\"]"] {
            std::fs::write(&p, text).unwrap();
            load::<Vec<i32>>(&p);
        }
        let of = |n: &str| std::fs::read_to_string(p.with_extension(n)).unwrap_or_default();
        assert_eq!([of("bad"), of("2.bad"), of("3.bad"), of("4.bad")], ["{all there was", "{little", "[1, \"two\"]", ""]);
        for n in 0..12 {
            std::fs::write(&p, format!("{{{n}")).unwrap();
            load::<Vec<i32>>(&p);
        }
        assert_eq!((of("bad").as_str(), of("9.bad").as_str(), of("10.bad").as_str()), ("{all there was", "{11", ""));
        for n in ["json", "bad"].map(String::from).into_iter().chain((2..=9).map(|n| format!("{n}.bad"))) {
            let _ = std::fs::remove_file(p.with_extension(n));
        }
    }
    #[test]
    fn forgets_only_what_is_not_the_users() {
        let dir = std::env::temp_dir().join(format!("buttersmooth-forget-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("calendars")).unwrap();
        for f in ["claude.json", "crash.txt", "update.json", "calendars/a.ics", "config.toml", "todos.json"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        forget(&dir);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["config.toml", "todos.json"]);
        left.iter().for_each(|f| std::fs::remove_file(dir.join(f)).unwrap());
        forget(&dir);
        assert!(!dir.exists(), "an empty folder is of no use to anyone");
    }
    #[test]
    fn broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("buttersmooth-test-{}.json", std::process::id()));
        std::fs::write(&p, "{oops").unwrap();
        let v: Vec<Todo> = load(&p);
        assert!(v.is_empty() && p.with_extension("bad").exists());
        save(&p, &vec![Todo { text: "x".into(), done: true, day: Date::new(2026, 1, 2), ..Default::default() }]).unwrap();
        assert_eq!(load::<Vec<Todo>>(&p).len(), 1);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("bad"));
    }
    /// A folder of its own for one test, gone when that ends.
    struct Dir(std::path::PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("buttersmooth-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn names(&self) -> Vec<String> {
            let mut v: Vec<_> = std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
            v.sort();
            v
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[cfg(windows)]
    fn held(path: &Path, share: u32) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
    }
    #[cfg(windows)]
    #[test]
    fn what_could_not_be_read_is_not_written_over() {
        let d = Dir::new("busy");
        let p = d.0.join("todos.json");
        save(&p, &vec!["one", "two"]).unwrap();
        // Somebody else has it, and nobody may read or rename it.
        let other = held(&p, 0);
        assert_eq!(load::<Vec<String>>(&p), Vec::<String>::new());
        drop(other);
        save(&p, &vec!["three"]).unwrap();
        assert_eq!(load::<Vec<String>>(&p), ["three"]);
        assert_eq!(load::<Vec<String>>(&d.0.join("todos.bad")), ["one", "two"], "the list of before is lost");
        // Only once: what is there now is ours.
        save(&p, &vec!["four"]).unwrap();
        assert_eq!(load::<Vec<String>>(&d.0.join("todos.bad")), ["one", "two"]);
    }
    #[cfg(windows)]
    #[test]
    fn waits_for_whoever_looks_into_a_file() {
        let d = Dir::new("looked-at");
        let p = d.0.join("todos.json");
        save(&p, &1).unwrap();
        // The way a search for viruses or a backup has it open: others may read, but not replace it.
        let other = held(&p, 1);
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            drop(other);
        });
        save(&p, &2).unwrap();
        t.join().unwrap();
        assert_eq!((load::<i32>(&p), d.names()), (2, vec!["todos.json".to_string()]));
    }
    #[test]
    fn two_that_write_at_once_leave_one_whole_file() {
        let d = Dir::new("both");
        let p = d.0.join("bar.bin");
        let all = [vec![b'a'; 300_000], vec![b'b'; 1000], vec![b'c'; 90_000]];
        std::thread::scope(|s| {
            for b in &all {
                s.spawn(|| (0..40).for_each(|_| write_atomic(&p, b).unwrap()));
            }
        });
        assert!(all.contains(&std::fs::read(&p).unwrap()), "a mixture of them");
        assert_eq!(d.names(), ["bar.bin"]);
    }
    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let d = Dir::new("left");
        let p = d.0.join("x.json");
        // A folder can never be replaced by a file.
        std::fs::create_dir_all(p.join("inside")).unwrap();
        assert!(save(&p, &1).is_err());
        assert_eq!(d.names(), ["x.json"]);
        // One that was cut off long ago goes, one that is being written stays.
        for f in ["old.json.7-1.tmp", "new.json.7-2.tmp", "config.toml"] {
            std::fs::write(d.0.join(f), "x").unwrap();
        }
        let old = std::fs::File::options().write(true).open(d.0.join("old.json.7-1.tmp")).unwrap();
        old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90_000)).unwrap();
        drop(old);
        tidy(&d.0);
        assert_eq!(d.names(), ["config.toml", "new.json.7-2.tmp", "x.json"]);
    }
    #[test]
    fn a_file_of_before_is_read_and_says_no_more_than_it_must() {
        let old = r#"[{"title":"Dentist","start":1000}]"#;
        let v: Vec<OwnEvent> = serde_json::from_str(old).unwrap();
        assert_eq!(v, [OwnEvent { title: "Dentist".into(), start: 1000, ..Default::default() }]);
        assert_eq!(serde_json::to_string(&v).unwrap(), old);
        let old = r#"[{"text":"x","done":false,"day":{"y":2026,"m":1,"d":2}}]"#;
        assert_eq!(serde_json::to_string(&serde_json::from_str::<Vec<Todo>>(old).unwrap()).unwrap(), old);
        let e = OwnEvent { minutes: 60, remind: Some(10), repeat: Repeat::new(Often::Weekly, 2), skip: vec![Date::new(2026, 1, 2)], ..v[0].clone() };
        assert_eq!(serde_json::from_str::<OwnEvent>(&serde_json::to_string(&e).unwrap()).unwrap(), e);
    }
    #[test]
    #[cfg(windows)]
    fn a_busy_file_is_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = std::env::temp_dir().join(format!("buttersmooth-busy-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        std::fs::write(&p, "[1,2,3]").unwrap();
        // As a backup or a virus scanner may hold it: nobody else can read it or move it.
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
        assert!(load::<Vec<i32>>(&p).is_empty());
        assert!(save(&p, &vec![4]).is_err() && !bad.exists());
        drop(held);
        save(&p, &vec![4]).unwrap();
        assert_eq!((std::fs::read_to_string(&bad).unwrap().as_str(), load::<Vec<i32>>(&p)), ("[1,2,3]", vec![4]));
        // Only once: from here on it is our own.
        save(&p, &vec![5]).unwrap();
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[1,2,3]");
        let _ = (std::fs::remove_file(&p), std::fs::remove_file(&bad));
    }
    #[test]
    fn one_bad_entry_does_not_cost_the_list() {
        let p = std::env::temp_dir().join(format!("smooth-entry-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let day = r#"{"y":2026,"m":12,"d":24}"#;
        std::fs::write(&p, format!(r#"[{{"text":"a","done":true,"day":{day}}},{{"text":"no day"}},{{"text":"b","day":{day}}},7]"#)).unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(90 * 86400);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(long_ago).unwrap();
        let v: Vec<Todo> = load(&p);
        assert_eq!(v.iter().map(|t| (t.text.as_str(), t.done)).collect::<Vec<_>>(), [("a", true), ("b", false)]);
        assert!(p.exists() && bad.exists(), "what was left out is still somewhere");
        assert!(bad.metadata().unwrap().modified().unwrap() > long_ago + std::time::Duration::from_secs(86400), "it was put there now");
        std::fs::write(&p, r##"{"items":[{"id":1,"at":5,"pinned":true,"kind":{"Text":"a"}},{"id":2,"at":6,"pinned":false},{"id":3,"kind":{"Text":"c"}}]}"##).unwrap();
        let s: crate::stash::Stash = load(&p);
        assert_eq!(s.items.iter().map(|i| (i.id, i.pinned)).collect::<Vec<_>>(), [(1, true), (3, false)]);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&bad);
    }
    #[test]
    fn many_may_write_the_same_file() {
        let dir = std::env::temp_dir().join(format!("smooth-atomic-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        let p = dir.join("claude.json");
        let all: Vec<Vec<u8>> = (0..8).map(|i| vec![b'a' + i; 1 << 20]).collect();
        let start = std::sync::Barrier::new(all.len());
        std::thread::scope(|s| {
            for bytes in &all {
                s.spawn(|| {
                    start.wait();
                    // Windows may refuse one that comes at the very same moment, but never mixes two.
                    let _ = write_atomic(&p, bytes);
                });
            }
        });
        assert!(all.contains(&std::fs::read(&p).unwrap()));
        // A folder is in the way of the last step.
        assert!(write_atomic(&dir.join("folder"), b"x").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing is left behind");
        for (f, hours) in [("a.json.1.0.tmp", 2), ("b.json.2.0.tmp", 0)] {
            let f = std::fs::File::create(dir.join(f)).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600)).unwrap();
        }
        tidy(&dir);
        assert!(!dir.join("a.json.1.0.tmp").exists() && dir.join("b.json.2.0.tmp").exists() && p.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn reads_what_editors_write() {
        let p = std::env::temp_dir().join(format!("buttersmooth-read-{}.txt", std::process::id()));
        let bad = p.with_extension("bad");
        assert_eq!(read(&p), None);
        for (bytes, text, kept) in [(&b"\xef\xbb\xbf\xc5\xbb"[..], "Ż", false), (b"\xff\xfe\x7b\x01a\0", "Ża", false), (b"a = \xaf", "a = \u{fffd}", true)] {
            std::fs::write(&p, bytes).unwrap();
            assert_eq!((read(&p).as_deref(), bad.exists()), (Some(text), kept));
        }
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(&bad);
    }
    fn utf16(units: &[u16]) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        bytes
    }
    #[test]
    fn odd_utf16_byte_is_kept_before_the_next_save() {
        let p = std::env::temp_dir().join(format!("smooth-odd-utf16-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let mut bytes = utf16(&"[1,2]".encode_utf16().collect::<Vec<_>>());
        bytes.push(0xff);
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(load::<Vec<i32>>(&p), [1, 2]);
        save(&p, &vec![3]).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_file(bad).unwrap();
    }
    #[test]
    fn unpaired_utf16_surrogate_is_kept_before_the_next_save() {
        let p = std::env::temp_dir().join(format!("smooth-surrogate-utf16-{}.json", std::process::id()));
        let bad = p.with_extension("bad");
        let bytes = utf16(&[b'[' as u16, b'"' as u16, 0xd800, b'"' as u16, b']' as u16]);
        std::fs::write(&p, &bytes).unwrap();
        assert_eq!(load::<Vec<String>>(&p), ["\u{fffd}"]);
        save(&p, &vec!["kept"]).unwrap();
        assert_eq!(std::fs::read(&bad).unwrap(), bytes);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_file(bad).unwrap();
    }
    #[test]
    fn screen_time() {
        let mut s = ScreenTime::default();
        let d = Date::new(2026, 12, 24);
        s.add(d.add(-100), "Old", 5);
        s.add(d, "Edge", 60);
        s.add(d, "Notepad", 90);
        s.add(d, "Edge", 60);
        assert_eq!((s.total(d), s.top(d, 1)), (210, vec![("Edge".into(), 120)]));
        assert_eq!(s.days.len(), 2, "one day alone does not say that the clock is right");
        (1..3).for_each(|n| s.add(d.add(n), "Edge", 60));
        assert_eq!(s.days.len(), 3);
    }
}
