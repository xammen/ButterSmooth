// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What becomes of a picture that was taken: first of all it is in the clipboard, and then in the list of what was copied. It is a file
//! only once somebody wants that, or has left it alone.
//!
//! Windows is asked to keep every one of them out of its history and off other devices: whatever is covered later could not be taken back
//! from there. The one that comes out of the touching up takes its place everywhere else: in the clipboard, in our list, and in the file,
//! see `file`.
use super::file::{self, Mine};
use super::theirs::{Hurry, Snip};
use crate::app::App;
use crate::jobs::{Copied, Link, Msg};
use smooth_platform::image::{self, Pixels};
use smooth_platform::{clipboard, screen, util};
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{
    atomic::{AtomicU64, Ordering::Relaxed},
    Arc, Mutex,
};

/// What becomes of its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// If there is one it is about this picture from now on. If there is none, none is made.
    Follows,
    /// It is to be one, and never two.
    Save,
    /// Once it is in the clipboard for certain, none of ours is left.
    Goes,
}
/// What can still be drawn on afterwards, packed.
pub enum Pack {
    /// That is known already.
    No,
    Itself,
    Under(Arc<Pixels>),
}
/// When somebody wanted it in the clipboard. If anything else was copied since then, that is newer and stays.
#[derive(Clone, Copy)]
pub struct Click {
    number: u32,
    order: u64,
}
impl Click {
    pub fn now() -> Click {
        static ORDER: AtomicU64 = AtomicU64::new(1);
        Click { number: clipboard::number(), order: ORDER.fetch_add(1, Relaxed) }
    }
}
/// The last picture that was put there: under which number it is there, and of which click. The next one takes its place all the same.
static LAST: Mutex<(u32, u64)> = Mutex::new((0, 0));
fn copied(host: isize, p: &Pixels, click: Click) -> u32 {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let was = *last;
    let number = clipboard::write_picture(host, p, || {
        let n = clipboard::number();
        n == click.number || n == was.0 && was.1 < click.order
    });
    if number != 0 {
        *last = (number, click.order);
    }
    number
}
fn packed_as_well(host: isize, number: u32, png: &[u8]) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = clipboard::add_png(host, number, png);
    if now != 0 && last.0 == number {
        last.0 = now;
    }
}
pub struct Job {
    /// Which picture this is. Touched up it has the same number, and the next `turn`.
    pub id: u64,
    pub turn: u32,
    /// It may have to be unpacked first.
    pub picture: Box<dyn FnOnce() -> Option<Arc<Pixels>> + Send>,
    pub pack: Pack,
    /// Something of the one before is not to be anywhere any more.
    pub covers: bool,
    pub copy: Option<Click>,
    pub file: Fate,
    /// The one somebody has chosen, or else the usual one.
    pub folder: Option<PathBuf>,
    /// It is to be in our own list.
    pub list: bool,
    /// Windows has taken it, and may have saved it. `as_is`: this is still what it took.
    pub snip: Option<Arc<Snip>>,
    pub as_is: bool,
    pub hurry: Arc<Hurry>,
}
/// What the next one has to know of the one before.
pub struct Filed {
    id: u64,
    file: Option<Mine>,
    /// Older ones that should be gone and are not.
    left: Vec<Mine>,
}
/// What did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It is no file.
    Unsaved,
    /// An older one is still in a file.
    Held,
    /// Somebody else has changed that file or put another one there, so it was left alone.
    Changed,
}
/// What came of it.
pub struct Kept {
    pub id: u64,
    pub turn: u32,
    pub covers: bool,
    /// The picture to draw on, packed.
    pub packed: Option<Arc<Vec<u8>>>,
    pub trouble: Option<Trouble>,
    pub listed: Option<Copied>,
    /// There is a file of it, as it is now.
    pub saved: bool,
    /// None of ours was to be left.
    pub goes: bool,
}

/// `before`: the job this one takes the place of. `over`: hears when all of it is done.
pub fn keep(link: &Link, host: isize, job: Job, before: Option<Receiver<Filed>>, over: SyncSender<()>) -> Receiver<Filed> {
    let (tx, rx) = sync_channel(1);
    let link = link.clone();
    util::urgent_thread("shot", move || {
        let (id, turn, covers) = (job.id, job.turn, job.covers);
        let picture = (job.picture)();
        // Whatever still becomes of the file of the one before, nobody waits for that to paste this one.
        let number = picture.as_ref().zip(job.copy).map_or(0, |(p, click)| copied(host, p, click));
        if job.copy.is_some() {
            link.send(Msg::Then(Box::new(move |a: &mut App| a.shot_copied(id, turn, number != 0))));
        }
        let png = picture.as_ref().and_then(|p| image::png(p).ok());
        if let Some(png) = png.as_ref().filter(|_| number != 0) {
            packed_as_well(host, number, png);
        }
        let old = before.and_then(|b| b.recv().ok()).filter(|f| f.id == id);
        let (old, mut left) = old.map_or((None, vec![]), |f| (f.file, f.left));
        let folder = || job.folder.clone().or_else(|| screen::folder(true));
        let theirs = || -> Option<bool> { Some(job.snip.as_ref().filter(|_| job.as_is)?.is_there(&folder()?, &job.hurry)) };
        let (file, trouble, saved) = match job.file {
            // It is nowhere else, so everything stays as it is.
            Fate::Goes if number == 0 => {
                let there = old.is_some();
                (old, None, there)
            }
            // They have saved it already, and one is enough.
            Fate::Save if old.is_none() && theirs() == Some(true) => (None, None, true),
            fate => {
                let was = old.is_some() || job.snip.as_ref().is_some_and(|s| s.saved());
                let save = fate == Fate::Save || fate == Fate::Follows && was;
                let (f, t) = filed(folder, old, png.as_deref(), save, covers, &mut left);
                let there = f.is_some() && !matches!(t, Some(Trouble::Unsaved));
                match &job.snip {
                    Some(s) if fate == Fate::Goes && matches!(t, None | Some(Trouble::Changed)) => s.remove(),
                    Some(s) if there => s.is_ours_now(),
                    _ => {}
                }
                (f, t, there)
            }
        };
        let listed = picture.as_ref().zip(png.as_ref()).filter(|_| job.list && !(job.file == Fate::Goes && number == 0)).and_then(|(p, png)| crate::jobs::keep_shot(p, png));
        let packed = match &job.pack {
            Pack::No => None,
            Pack::Under(p) => image::png(p).ok(),
            Pack::Itself => png,
        };
        let kept = Kept { id, turn, covers, packed: packed.map(Arc::new), trouble, listed, saved, goes: job.file == Fate::Goes };
        // In this order: what comes of the next one is never heard before this.
        link.send(Msg::Then(Box::new(move |a: &mut App| a.shot_kept(kept))));
        let _ = tx.send(Filed { id, file, left });
        // Only now, as theirs may have been all there was. If it still is, it stays.
        if let Some(s) = job.snip.filter(|s| !s.saved()) {
            cleared(&link, &s, job.folder, &job.hurry);
        }
        let _ = over.try_send(());
    });
    rx
}
fn cleared(link: &Link, s: &Snip, folder: Option<PathBuf>, hurry: &Hurry) {
    if let Some(t) = s.clear(folder, hurry) {
        link.send(Msg::Then(Box::new(move |a: &mut App| a.told_of_theirs(t))));
    }
}
/// The file that Windows wrote of one that is being closed is still to go. `over`: hears when that is done.
pub fn clear(link: &Link, s: Arc<Snip>, folder: Option<PathBuf>, hurry: Arc<Hurry>, over: SyncSender<()>) {
    let link = link.clone();
    util::thread("theirs", move || {
        cleared(&link, &s, folder, &hurry);
        let _ = over.try_send(());
    });
}

/// What becomes of the file. `old`: the one of the picture whose place this takes. As long as that is there it is not lost sight of,
/// whatever went wrong. `left`: what else there still is of it, and that is tried again each time.
fn filed(folder: impl Fn() -> Option<PathBuf>, old: Option<Mine>, png: Option<&[u8]>, save: bool, covers: bool, left: &mut Vec<Mine>) -> (Option<Mine>, Option<Trouble>) {
    let (file, mut trouble) = placed(folder, old, png, save, covers, left);
    // One of them may be all there is of the picture, until another one is there.
    if file.is_some() || !save {
        left.retain_mut(|o| match file::erase(o) {
            Ok(()) | Err(file::Kept::Gone) => false,
            Err(file::Kept::Changed) => {
                trouble = trouble.or(Some(Trouble::Changed));
                false
            }
            Err(_) => true,
        });
    }
    (file, if left.is_empty() { trouble } else { Some(Trouble::Held) })
}
fn placed(folder: impl Fn() -> Option<PathBuf>, old: Option<Mine>, png: Option<&[u8]>, save: bool, covers: bool, left: &mut Vec<Mine>) -> (Option<Mine>, Option<Trouble>) {
    let new = |png| match folder().ok_or(std::io::ErrorKind::NotFound.into()).and_then(|f| file::save(&f, png)) {
        Ok(f) => (Some(f), None),
        Err(_) => (None, Some(Trouble::Unsaved)),
    };
    let after = |old: Mine, e: file::Kept, left: &mut Vec<Mine>| match (e, png.filter(|_| save)) {
        // Somebody has thrown it away: then this is a new one.
        (file::Kept::Gone, Some(png)) => new(png),
        (file::Kept::Gone, None) => (None, None),
        (file::Kept::Changed, Some(png)) => {
            let (f, t) = new(png);
            (f, t.or(covers.then_some(Trouble::Changed)))
        }
        (file::Kept::Changed, None) => (None, covers.then_some(Trouble::Changed)),
        (file::Kept::Aside, _) => {
            left.push(old);
            (None, Some(Trouble::Held))
        }
        (_, _) if covers => (Some(old), Some(Trouble::Held)),
        (_, png) => (Some(old), png.map(|_| Trouble::Unsaved)),
    };
    match (old, png) {
        (None, Some(png)) if save => new(png),
        (None, None) if save => (None, Some(Trouble::Unsaved)),
        (None, _) => (None, None),
        (Some(mut old), Some(png)) if save => match file::replace(&mut old, png, left) {
            Ok(f) => (Some(f), None),
            Err(e) => after(old, e, left),
        },
        (Some(old), None) if save => (Some(old), Some(if covers { Trouble::Held } else { Trouble::Unsaved })),
        // Somebody has switched saving off in the meantime. The one without the cover must not stay all the same.
        (Some(mut old), _) => match file::erase(&mut old) {
            Ok(()) => (None, None),
            Err(e) => after(old, e, left),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    fn dir(name: &str) -> PathBuf {
        let d = util::data_dir().join("filed").join(name);
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn all(d: &std::path::Path) -> Vec<Vec<u8>> {
        let mut v: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|f| std::fs::read(f.path()).unwrap()).collect();
        v.sort();
        v
    }
    /// Without what else there is.
    fn filed(folder: impl Fn() -> Option<PathBuf>, old: Option<Mine>, png: Option<&[u8]>, save: bool, covers: bool) -> (Option<Mine>, Option<Trouble>) {
        let mut left = vec![];
        let done = super::filed(folder, old, png, save, covers, &mut left);
        assert!(left.is_empty());
        done
    }
    /// Its own name, as the folder may have a `~` too: that of ci is in `RUNNER~1`.
    fn aside(m: &Mine) -> bool {
        m.path.file_name().unwrap().to_string_lossy().contains('~')
    }
    /// The disk does not delete, or gives no file its name back. Whatever is left is told, and the next try finds it.
    #[test]
    fn an_original_under_another_name_is_told_and_goes_with_the_next_try() {
        for (what, names) in [("stays", usize::MAX), ("aside", 1)] {
            let d = dir(what);
            let to = || Some(d.clone());
            let one = filed(to, None, Some(b"secret"), true, false).0;
            let mut left = vec![];
            file::STAYS.set(names > 1);
            file::NAMES.set(names);
            let (now, t) = super::filed(to, one, Some(b"covered"), true, true, &mut left);
            file::STAYS.set(false);
            file::NAMES.set(usize::MAX);
            assert_eq!((t, left.len()), (Some(Trouble::Held), 1));
            assert!(left[0].path.exists() && aside(&left[0]));
            assert_eq!(now.is_some(), names > 1);
            let (now, t) = super::filed(to, now, Some(b"covered"), true, true, &mut left);
            assert_eq!((t, left.len(), all(&d)), (None, 0, vec![b"covered".to_vec()]));
            assert!(!aside(&now.unwrap()));
        }
    }
    /// Another program has it open and shares nothing. The next try is about the same file, with saving and without.
    #[test]
    fn what_could_not_be_covered_is_told_and_not_forgotten() {
        for save in [true, false] {
            let d = dir(if save { "held" } else { "held off" });
            let to = || Some(d.clone());
            let (one, t) = filed(to, None, Some(b"secret"), true, false);
            let one = one.unwrap();
            assert_eq!(t, None);
            let path = one.path.clone();
            let holds = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
            let (still, t) = filed(to, Some(one), Some(b"covered"), save, true);
            assert_eq!(t, Some(Trouble::Held));
            drop(holds);
            assert_eq!(all(&d), [b"secret".to_vec()], "a second file, or half of one");
            let (now, t) = filed(to, Some(still.expect("the original is forgotten")), Some(b"covered"), save, true);
            assert_eq!(t, None);
            assert_eq!(all(&d), if save { vec![b"covered".to_vec()] } else { vec![] });
            assert_eq!(now.map(|n| n.path), save.then_some(path));
        }
    }
    #[test]
    fn somebody_elses_file_is_left_alone_and_that_is_told() {
        for save in [true, false] {
            let d = dir(if save { "other" } else { "other off" });
            let to = || Some(d.clone());
            let one = filed(to, None, Some(b"secret"), true, false).0.unwrap();
            std::fs::remove_file(&one.path).unwrap();
            std::fs::write(&one.path, b"theirs").unwrap();
            let (now, t) = filed(to, Some(one), Some(b"covered"), save, true);
            assert_eq!(t, Some(Trouble::Changed));
            assert_eq!(now.is_some(), save);
            assert_eq!(all(&d), if save { vec![b"covered".to_vec(), b"theirs".to_vec()] } else { vec![b"theirs".to_vec()] });
        }
    }
    #[test]
    fn thrown_away_it_is_a_new_one_and_nothing_to_tell() {
        let d = dir("gone");
        let to = || Some(d.clone());
        let one = filed(to, None, Some(b"secret"), true, false).0.unwrap();
        std::fs::remove_file(&one.path).unwrap();
        let (now, t) = filed(to, Some(one), Some(b"covered"), true, true);
        assert_eq!((all(&d), t), (vec![b"covered".to_vec()], None));
        std::fs::remove_file(&now.as_ref().unwrap().path).unwrap();
        assert!(matches!(filed(to, now, Some(b"covered"), false, true), (None, None)));
    }
    #[test]
    fn without_a_picture_or_a_folder_the_original_is_not_forgotten_either() {
        let d = dir("nothing");
        let one = filed(|| Some(d.clone()), None, Some(b"secret"), true, false).0;
        let (still, t) = filed(|| None, one, None, true, true);
        assert_eq!((still.is_some(), t), (true, Some(Trouble::Held)));
        assert!(matches!(filed(|| None, None, Some(b"a"), true, false), (None, Some(Trouble::Unsaved))));
    }
}
