// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The list of what was copied, on the disk: encrypted for the user of this computer, since a password or half a letter may well be in
//! it. Until 0.1.0 it lay there as plain text.
//!
//! The way from there takes two steps. What is written first is the new file; the old one goes only once the new one can be read
//! again and this copy has run for a while: an update that does not start is taken back within seconds, and the version before knows
//! only the old one.
use smooth_core::stash::Stash;
use smooth_core::store;
use smooth_core::writer::DISK;
use smooth_platform::{secret, util::data_dir};
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const NEW: &str = "stash.bin";
const OLD: &str = "stash.json";
/// The version before may come back until then.
pub const SETTLED: Duration = Duration::from_secs(180);
static SINCE: OnceLock<Instant> = OnceLock::new();

pub fn load() -> Stash {
    SINCE.get_or_init(Instant::now);
    let mut all = load_from(&data_dir());
    crate::pictures::ours().bring_home(&mut all);
    all
}
/// Hands it over to be written. `true`: it is too early to be rid of the plain file, and somebody has to come back for that.
pub fn keep(s: &Stash) -> bool {
    let (dir, s) = (data_dir(), s.clone());
    let settled = SINCE.get_or_init(Instant::now).elapsed() >= SETTLED;
    DISK.put(dir.join(NEW), move || save_to(&dir, &s, settled).map(drop));
    !settled && waits()
}
/// Whether the file of before is still there.
pub fn waits() -> bool {
    data_dir().join(OLD).exists()
}

fn load_from(dir: &Path) -> Stash {
    let (new, old) = (dir.join(NEW), dir.join(OLD));
    let before = || store::load::<Stash>(&old);
    let Some(bytes) = store::bytes(&new) else { return before() };
    let (read, whole) = secret::open(&bytes).map(secret_text).map_or((None, false), |t| store::parse::<Stash>(&t.0));
    let Some(mut all) = read else {
        // Of another user, or from another computer. Perhaps it can be read there.
        store::set_aside(&new);
        return before();
    };
    if !whole {
        // An entry of a kind that only another version knows. The others are still good.
        store::put_aside(&new, true);
    }
    // Written after ours: an older version has been here in between.
    let when = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    if when(&old).zip(when(&new)).is_some_and(|(o, n)| o > n) {
        all.add(before());
    }
    all
}
fn save_to(dir: &Path, s: &Stash, settled: bool) -> io::Result<bool> {
    let (new, old) = (dir.join(NEW), dir.join(OLD));
    let text = secret_text(serde_json::to_vec(s)?);
    store::write_atomic(&new, &secret::seal(&text.0).ok_or(io::ErrorKind::PermissionDenied)?)?;
    if !old.exists() {
        return Ok(true);
    }
    let kept = || Some(secret_text(secret::open(&std::fs::read(&new).ok()?)?).0 == text.0);
    if settled && kept() == Some(true) {
        std::fs::remove_file(&old)?;
    }
    Ok(!old.exists())
}

/// It does not stay behind in memory.
struct Text(Vec<u8>);
fn secret_text(b: Vec<u8>) -> Text {
    Text(b)
}
impl Drop for Text {
    fn drop(&mut self) {
        secret::wipe(&mut self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::stash::StashKind;

    fn text(s: &str) -> StashKind {
        StashKind::Text(s.into())
    }
    fn list(all: &[&str]) -> Stash {
        let mut s = Stash::default();
        all.iter().enumerate().for_each(|(i, t)| _ = s.push(text(t), i as i64, None));
        s
    }
    fn says(s: &Stash) -> Vec<String> {
        s.items.iter().map(|i| if let StashKind::Text(t) = &i.kind { t.clone() } else { String::new() }).collect()
    }
    struct Dir(std::path::PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("buttersmooth-sealed-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn one_entry_nobody_knows_costs_only_itself() {
        let d = Dir::new("kinds");
        let text = br#"{"items":[{"id":2,"kind":{"Hologram":1}},{"id":1,"kind":{"Text":"a"}}],"next":2}"#;
        std::fs::write(d.0.join(NEW), secret::seal(text).unwrap()).unwrap();
        assert_eq!(says(&load_from(&d.0)), ["a"]);
        assert!(d.0.join("stash.bad").exists() && d.0.join(NEW).exists());
    }
    #[test]
    fn nobody_else_reads_what_was_copied() {
        let d = Dir::new("plain");
        assert!(save_to(&d.0, &list(&["my password is swordfish"]), true).unwrap());
        for f in std::fs::read_dir(&d.0).unwrap().flatten() {
            let b = std::fs::read(f.path()).unwrap();
            assert!(!b.windows(9).any(|w| w == b"swordfish"), "{:?}", f.path());
        }
        assert_eq!(says(&load_from(&d.0)), ["my password is swordfish"]);
    }
    #[test]
    fn the_list_of_before_comes_along() {
        let d = Dir::new("before");
        store::save(&d.0.join(OLD), &list(&["one", "two"])).unwrap();
        let mut s = load_from(&d.0);
        assert_eq!(says(&s), ["two", "one"]);
        // An update may still be taken back, and the version before needs its file.
        assert!(!save_to(&d.0, &s, false).unwrap());
        assert_eq!(says(&store::load(&d.0.join(OLD))), ["two", "one"]);
        s.push(text("three"), 9, None);
        assert!(save_to(&d.0, &s, true).unwrap());
        assert!(!d.0.join(OLD).exists());
        assert_eq!(says(&load_from(&d.0)), ["three", "two", "one"]);
    }
    #[test]
    fn what_an_older_version_added_is_not_lost() {
        let d = Dir::new("back");
        let mut s = list(&["one", "two"]);
        s.items[1].pinned = true;
        save_to(&d.0, &s, true).unwrap();
        store::save(&d.0.join(OLD), &list(&["two", "later"])).unwrap();
        let late = std::fs::File::options().write(true).open(d.0.join(OLD)).unwrap();
        late.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
        drop(late);
        let s = load_from(&d.0);
        assert_eq!(says(&s), ["later", "two", "one"]);
        assert!(s.items[2].pinned);
        let mut ids: Vec<u64> = s.items.iter().map(|i| i.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 3);
    }
    #[test]
    fn one_that_cannot_be_opened_is_kept() {
        let d = Dir::new("foreign");
        std::fs::write(d.0.join(NEW), b"sealed by somebody else").unwrap();
        assert!(load_from(&d.0).items.is_empty());
        save_to(&d.0, &list(&["new"]), true).unwrap();
        assert_eq!(std::fs::read(d.0.join("stash.bad")).unwrap(), b"sealed by somebody else");
        assert_eq!(says(&load_from(&d.0)), ["new"]);
    }
}
