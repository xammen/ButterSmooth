// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The file that Windows itself writes of a screenshot, sometimes, and sometimes a little late. It is told by what is in it: every pixel is
//! the same, and it has appeared around that moment. Nothing else is ever taken for it, and as it was not written here it is never
//! deleted, only put into the Recycle Bin, and only if there is no doubt at all which one it is.
use smooth_platform::image::{self, Pixels};
use smooth_platform::{downloads, screen};
use std::collections::hash_map::DefaultHasher;
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// So long before and after the clipboard its file may come. They were never more than a second apart.
const BEFORE: Duration = Duration::from_secs(2);
const AFTER: Duration = Duration::from_secs(5);
/// It takes this long until another one that was taken at the end of that is known here.
const KNOWN: Duration = Duration::from_secs(3);
/// The clipboard may tell of the same one twice. Nobody takes two of them as fast as that.
const AGAIN: Duration = Duration::from_millis(1250);
/// More names than this are not looked at, nor more files opened, nor larger ones.
const NAMES: usize = 50_000;
const OPENED: usize = 8;
const LONG: u64 = 200 << 20;
/// So often it is tried to be rid of one that somebody has open, and so long in between.
const TRIES: u32 = 4;
const PAUSE: Duration = Duration::from_millis(700);

/// Which disk, and which file on it.
pub type Id = (u64, [u8; 16]);
/// The ones that were written here a moment ago, whatever is on them.
static WRITTEN: Mutex<Vec<(SystemTime, Id)>> = Mutex::new(vec![]);
/// The screenshots of the last moments.
static TAKEN: Mutex<Vec<(SystemTime, Arc<Snip>)>> = Mutex::new(vec![]);
fn open<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn recent<T>(all: &mut Vec<(SystemTime, T)>) {
    all.retain(|x| x.0.elapsed().is_ok_and(|t| t < Duration::from_secs(60)));
}
/// This one is ours, so it is never theirs.
pub fn is_ours(id: Id) {
    let mut all = open(&WRITTEN);
    recent(&mut all);
    all.push((SystemTime::now(), id));
}

/// The program ends, and nobody can wait for anything any more.
#[derive(Default)]
pub struct Hurry(Mutex<bool>, Condvar);
impl Hurry {
    pub fn set(&self, yes: bool) {
        *open(&self.0) = yes;
        self.1.notify_all();
    }
    fn is(&self) -> bool {
        *open(&self.0)
    }
    /// That long, or until there is a hurry.
    fn wait(&self, time: Duration) {
        drop(self.1.wait_timeout_while(open(&self.0), time, |h| !*h));
    }
}

/// A screenshot that Windows has taken, and what is known of the file it may have written. The picture itself is not here, only what tells it
/// from others: something on it may be covered later.
pub struct Snip {
    /// When the clipboard told of it.
    at: SystemTime,
    look: (u32, u32, u64, u64),
    its: Mutex<Its>,
    /// Somebody is at it already.
    clears: Mutex<()>,
}
#[derive(Default)]
struct Its {
    /// The same picture was taken twice, so nobody knows whose file is whose.
    twin: bool,
    own: Option<Id>,
    /// Somebody wanted a file of it, and that one is it.
    saved: bool,
    /// Something on it is covered, or it is not wanted any more. Then theirs is not to stay.
    covered: bool,
    removed: bool,
    gone: bool,
    told: bool,
}
/// What there is to say of their file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Binned,
    /// It is still there, and shows what was covered.
    Bare,
    /// It is still there.
    Stays,
}
/// A file with exactly that picture, as it was when it was read.
struct Found {
    path: PathBuf,
    is: Id,
    long: u64,
    written: SystemTime,
}

fn look_of(p: &Pixels) -> (u32, u32, u64, u64) {
    let sum = |n: u8| {
        let mut h = DefaultHasher::new();
        n.hash(&mut h);
        p.bgra.hash(&mut h);
        h.finish()
    };
    (p.w, p.h, sum(1), sum(2))
}
fn state_of(f: &File) -> Option<(Id, u64, SystemTime)> {
    let m = f.metadata().ok()?;
    Some((super::file::which(f)?, m.len(), m.modified().ok()?))
}
impl Snip {
    /// `at`: when the clipboard told of it.
    pub fn new(at: SystemTime, p: &Pixels) -> Arc<Snip> {
        Snip::known(at, SystemTime::now(), p)
    }
    fn known(at: SystemTime, now: SystemTime, p: &Pixels) -> Arc<Snip> {
        let look = look_of(p);
        let mut all = open(&TAKEN);
        recent(&mut all);
        if let Some((_, s)) = all.iter().find(|(_, s)| s.look == look && at < s.at + AGAIN) {
            return s.clone();
        }
        let twins: Vec<_> = all.iter().filter(|(_, s)| s.look == look && at < s.at + BEFORE + AFTER).collect();
        twins.iter().for_each(|(_, s)| open(&s.its).twin = true);
        let its = Its { twin: !twins.is_empty(), ..Its::default() };
        let s = Arc::new(Snip { at, look, its: Mutex::new(its), clears: Mutex::new(()) });
        all.push((now, s.clone()));
        s
    }
    /// For whoever has to tell two of them apart.
    pub fn number(&self) -> u64 {
        self.look.2
    }
    pub fn cover(&self) {
        open(&self.its).covered = true;
    }
    pub fn covered(&self) -> bool {
        open(&self.its).covered
    }
    /// It counts as saved, with the file that Windows wrote.
    pub fn saved(&self) -> bool {
        open(&self.its).saved
    }
    /// There is one of ours by now.
    pub fn is_ours_now(&self) {
        open(&self.its).saved = false;
    }
    pub fn remove(&self) {
        let mut i = open(&self.its);
        (i.removed, i.saved) = (true, false);
    }
    /// Theirs is not to stay, and it is not certain that it is gone.
    pub fn owes(&self) -> bool {
        let i = open(&self.its);
        (i.covered || i.removed) && !i.gone
    }

    /// All that are certainly this picture, and whether that is all there is to know: one that nobody could read may be it as well. Links are
    /// left alone, and so is everything that is no PNG.
    fn look(&self, folder: &Path) -> (Vec<Found>, bool) {
        let all = match std::fs::read_dir(folder) {
            Ok(a) => a,
            Err(e) => return (vec![], e.kind() == ErrorKind::NotFound),
        };
        let mut near: Vec<(Duration, PathBuf)> = vec![];
        for f in all.take(NAMES).flatten() {
            let path = f.path();
            if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                continue;
            }
            let Some(made) = f.metadata().ok().filter(|m| m.is_file() && m.len() <= LONG).and_then(|m| m.created().ok()) else { continue };
            let far = match made.duration_since(self.at) {
                Ok(late) if late <= AFTER => late,
                Err(e) if e.duration() <= BEFORE => e.duration(),
                _ => continue,
            };
            near.push((far, path));
        }
        near.sort();
        let mut sure = near.len() <= OPENED;
        near.truncate(OPENED);
        let mut found = vec![];
        for (_, path) in near {
            match self.is(path) {
                Ok(f) => found.extend(f),
                Err(()) => sure = false,
            }
        }
        (found, sure)
    }
    /// Its size is at the beginning of the file, so most of the others are not even unpacked. An error: nobody can tell now.
    fn is(&self, path: PathBuf) -> Result<Option<Found>, ()> {
        let mut f = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(()),
        };
        // Before and after: whoever writes to it meanwhile makes another one of it.
        let was = state_of(&f).ok_or(())?;
        let mut b = vec![];
        f.read_to_end(&mut b).map_err(|_| ())?;
        let n = |at: usize| b.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap())).ok_or(());
        if (n(16)?, n(20)?) != (self.look.0, self.look.1) {
            return Ok(None);
        }
        // It may still be on its way to the disk.
        if look_of(&image::decode(&b, 0).map_err(|_| ())?) != self.look {
            return Ok(None);
        }
        let (is, long, written) = state_of(&f).filter(|s| *s == was && s.1 == b.len() as u64).ok_or(())?;
        let ours = open(&WRITTEN).iter().any(|w| w.1 == is);
        Ok((!ours).then_some(Found { path, is, long, written }))
    }
    /// Windows has saved it there already, or does so in the next moments. Not for the thread of the interface.
    pub fn is_there(self: &Arc<Snip>, folder: &Path, hurry: &Hurry) -> bool {
        loop {
            // Asked first, so that there is always one last look.
            let last = hurry.is() || self.at.elapsed().is_ok_and(|t| t >= AFTER);
            let found = self.look(folder).0;
            let all = open(&TAKEN);
            // It counts for one picture and not for two.
            let taken = |f: &Found| all.iter().any(|(_, s)| !Arc::ptr_eq(s, self) && open(&s.its).own == Some(f.is));
            if let Some(f) = found.iter().find(|f| !taken(f)) {
                let mut i = open(&self.its);
                (i.own, i.saved) = (Some(f.is), true);
                return true;
            }
            drop(all);
            if last {
                return false;
            }
            hurry.wait(Duration::from_millis(400));
        }
    }
    /// It goes into the Recycle Bin, once no other can come any more, and only if it is the one there is. It is said once if it stays, and
    /// whoever takes the next step with the picture tries this again. Not for the thread of the interface.
    pub fn clear(&self, chosen: Option<PathBuf>, hurry: &Hurry) -> Option<Told> {
        let _one = self.clears.try_lock().ok()?;
        if !self.owes() {
            return None;
        }
        // As long as there is no other file of it, it is all somebody has.
        if !self.saved() {
            hurry.wait((AFTER + KNOWN).saturating_sub(self.at.elapsed().unwrap_or_default()));
            let mut folders: Vec<PathBuf> = screen::folder(false).into_iter().chain(chosen).collect();
            folders.sort();
            folders.dedup();
            for n in 0..TRIES {
                if n > 0 {
                    hurry.wait(PAUSE);
                }
                let (mut found, mut sure) = (vec![], true);
                for (f, s) in folders.iter().map(|f| self.look(f)) {
                    found.extend(f);
                    sure &= s;
                }
                // Two names of the same folder.
                found.sort_by_key(|f| f.is);
                found.dedup_by_key(|f| f.is);
                let (twin, own) = Some(open(&self.its)).map(|i| (i.twin, i.own)).unwrap();
                match &found[..] {
                    [] if sure => return None,
                    [one] if sure && !twin && own.is_none_or(|o| o == one.is) => {
                        if recycle(one) {
                            let mut i = open(&self.its);
                            i.gone = true;
                            return i.covered.then_some(Told::Binned);
                        }
                    }
                    [_, _, ..] => break,
                    [_] if twin => break,
                    _ => {}
                }
            }
        }
        let mut i = open(&self.its);
        (!std::mem::replace(&mut i.told, true)).then_some(if i.covered { Told::Bare } else { Told::Stays })
    }
}
/// Only if it is still the file that was read, and as it was then. Windows wants its name, so for a moment after this somebody could still put
/// another one there. That is accepted: it would be in the Recycle Bin, and not lost.
fn recycle(f: &Found) -> bool {
    #[cfg(test)]
    if let Some(m) = MEANWHILE.take() {
        m();
    }
    let now = File::open(&f.path).ok().and_then(|n| state_of(&n));
    now == Some((f.is, f.long, f.written)) && bin(&f.path)
}
#[cfg(not(test))]
fn bin(f: &Path) -> bool {
    f.to_str().is_some_and(downloads::throw_away)
}
/// A test only hears of it.
#[cfg(test)]
fn bin(f: &Path) -> bool {
    let _ = downloads::throw_away;
    open(&BINNED).push(f.to_path_buf());
    true
}
#[cfg(test)]
pub static BINNED: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);
#[cfg(test)]
thread_local! {
    /// What somebody does between the look at a file and the end of it.
    static MEANWHILE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::util;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Instant;
    fn dir(name: &str) -> PathBuf {
        let d = util::data_dir().join("theirs").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// Another one in each test, as all of them are known everywhere.
    fn picture(seed: u8) -> Pixels {
        Pixels { w: 40, h: 30, bgra: (0..40 * 30u32).flat_map(|i| [i as u8, seed, (i / 40) as u8, 255]).collect() }
    }
    fn put(d: &Path, name: &str, p: &Pixels) -> PathBuf {
        let f = d.join(name);
        std::fs::write(&f, image::png(p).unwrap()).unwrap();
        f
    }
    fn binned(f: &Path) -> bool {
        open(&BINNED).iter().any(|b| b == f)
    }
    fn ago(ms: u64) -> SystemTime {
        SystemTime::now() - Duration::from_millis(ms)
    }
    fn calm() -> Hurry {
        Hurry::default()
    }
    fn hurried() -> Hurry {
        let h = Hurry::default();
        h.set(true);
        h
    }
    #[test]
    fn only_the_same_picture_from_that_moment_is_theirs() {
        let d = dir("same");
        let p = picture(1);
        let mut other = picture(1);
        other.bgra[777 * 4] ^= 1;
        let wrong = put(&d, "one pixel.png", &other);
        let s = Snip::new(SystemTime::now(), &p);
        s.remove();
        assert!(!s.is_there(&d, &hurried()) && s.clear(Some(d.clone()), &hurried()).is_none(), "one pixel is another one");
        // Ours is not theirs either.
        let own = super::super::file::save(&d, &image::png(&p).unwrap()).unwrap();
        assert!(!s.is_there(&d, &hurried()));
        let f = put(&d, "Capture.png", &p);
        std::fs::write(d.join("Capture.txt"), image::png(&p).unwrap()).unwrap();
        assert!(s.is_there(&d, &hurried()));
        s.remove();
        assert_eq!(s.clear(Some(d.clone()), &hurried()), None);
        assert!(binned(&f) && !binned(&wrong) && !binned(&own.path) && !s.owes());
        // The same picture, but from another moment.
        for at in [SystemTime::now() + Duration::from_secs(60), ago(60_000)] {
            let s = Snip { at, look: look_of(&p), its: Mutex::default(), clears: Mutex::default() };
            assert!(!Arc::new(s).is_there(&d, &hurried()));
        }
        assert!(!s.is_there(&d.join("nowhere"), &hurried()));
    }
    #[test]
    fn it_may_come_late_or_not_at_all() {
        let d = dir("late");
        let (to, s) = (d.clone(), Snip::new(SystemTime::now(), &picture(3)));
        let writes = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            put(&to, "late.png", &picture(3))
        });
        assert!(s.is_there(&d, &calm()));
        writes.join().unwrap();
        let since = Instant::now();
        assert!(!Snip::new(SystemTime::now(), &picture(4)).is_there(&d, &calm()));
        assert!(since.elapsed() < Duration::from_secs(7), "it is waited for without an end");
    }
    /// A second one just like it comes before the time is over, or the same was taken twice: then all of them stay, and that is said once.
    #[test]
    fn with_two_of_them_nobody_knows() {
        let d = dir("two");
        let s = Snip::new(ago(6500), &picture(2));
        s.cover();
        let a = put(&d, "a.png", &picture(2));
        std::fs::File::options().write(true).open(&a).unwrap().set_times(made(ago(5000))).unwrap();
        let (to, begun) = (d.clone(), Instant::now());
        let writes = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            let b = put(&to, "b.png", &picture(2));
            std::fs::File::options().write(true).open(&b).unwrap().set_times(made(ago(3000))).unwrap();
            b
        });
        assert_eq!(s.clear(Some(d.clone()), &calm()), Some(Told::Bare));
        assert!(!binned(&a) && !binned(&writes.join().unwrap()) && begun.elapsed() > Duration::from_secs(1));
        assert_eq!((s.clear(Some(d), &calm()), s.owes()), (None, true));

        let d = dir("twin");
        let now = SystemTime::now();
        let first = Snip::known(ago(4000), ago(3900), &picture(5));
        let same = Snip::known(ago(3000), ago(2900), &picture(5));
        assert!(Arc::ptr_eq(&first, &same) && !open(&first.its).twin, "the clipboard told of it twice");
        // The clipboard was slow to rest, and somebody took the same once more meanwhile.
        let slow = Snip::known(ago(4000), ago(2500), &picture(61));
        let next = Snip::known(ago(2600), ago(2200), &picture(61));
        assert!(!Arc::ptr_eq(&slow, &next) && open(&slow.its).twin && open(&next.its).twin);
        let second = Snip::known(now, now, &picture(5));
        let f = put(&d, "a.png", &picture(5));
        for s in [&first, &second] {
            s.cover();
            assert_eq!(s.clear(Some(d.clone()), &hurried()), Some(Told::Bare));
        }
        assert!(!binned(&f));
        // And it is the file of one of them, not of both.
        assert!(second.is_there(&d, &hurried()) && !first.is_there(&d, &hurried()));
    }
    fn made(at: SystemTime) -> std::fs::FileTimes {
        use std::os::windows::fs::FileTimesExt;
        std::fs::FileTimes::new().set_created(at)
    }
    #[test]
    fn another_file_in_its_place_stays() {
        let d = dir("replaced");
        let s = Snip::new(ago(100), &picture(6));
        s.cover();
        let f = put(&d, "a.png", &picture(6));
        let to = f.clone();
        MEANWHILE.set(Some(Box::new(move || {
            std::fs::remove_file(&to).unwrap();
            std::fs::write(&to, b"something else").unwrap();
        })));
        s.clear(Some(d), &hurried());
        assert!(!binned(&f), "it was not looked at once more");
    }
    #[test]
    fn whoever_has_no_time_does_not_wait() {
        let d = dir("hurry");
        let (s, h) = (Snip::new(SystemTime::now(), &picture(7)), Arc::new(calm()));
        let (ends, since) = (h.clone(), Instant::now());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            ends.set(true);
        });
        assert!(!s.is_there(&d, &h));
        assert!(since.elapsed() < Duration::from_millis(1500), "{:?}", since.elapsed());
    }
    /// Another program has it open for longer than is waited here. It is not forgotten.
    #[test]
    fn what_could_not_go_is_told_and_tried_again() {
        let d = dir("locked");
        let s = Snip::new(ago(100), &picture(8));
        let f = put(&d, "a.png", &picture(8));
        s.cover();
        let holds = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        assert_eq!(s.clear(Some(d.clone()), &hurried()), Some(Told::Bare));
        assert_eq!((s.clear(Some(d.clone()), &hurried()), s.owes()), (None, true));
        drop(holds);
        assert_eq!((s.clear(Some(d), &hurried()), s.owes(), binned(&f)), (Some(Told::Binned), false, true));
    }
}
