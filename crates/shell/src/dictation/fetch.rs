// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the engine of the dictation needs is fetched once, after a clear yes, and lies in a folder of its own from then on. Every file has
//! one address, one size and one sum, all of them written down in the program. What has come of it stays there if the line breaks or
//! somebody stops it, and the next time goes on from there. It gets its name only when it is whole and checked.
use smooth_core::dictation::inflate::gunzip;
use smooth_core::dictation::{self, File, EAR, PACKS};
use smooth_core::i18n::tr;
use smooth_core::release::{fits, Trouble};
use smooth_platform::dictate::{self, Model};
use smooth_platform::util::{free, sha256, sha256_of, thread};
use smooth_platform::web::{self, Leash};
use smooth_platform::Post;
use std::fs;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub enum Step {
    /// So much of it is here, 0–1.
    Part(f32),
    Here,
    Failed(Trouble),
}

/// It goes on as long as somebody holds this.
pub struct Fetch(Arc<Leash>);
impl Drop for Fetch {
    fn drop(&mut self) {
        self.0.cut();
    }
}
/// Two at once would write into the same file.
static ONE: Mutex<()> = Mutex::new(());

pub fn folder() -> PathBuf {
    crate::app::file("dictation")
}
pub fn is_here(dir: &Path, f: &File) -> bool {
    dir.join(f.name).metadata().is_ok_and(|m| m.is_file() && m.len() == f.whole)
}
/// The same, letter by letter. That takes a moment.
fn is_right(dir: &Path, f: &File) -> bool {
    is_here(dir, f) && sha256_of(&dir.join(f.name)).is_some_and(|s| s == f.whole_sum)
}
pub fn model(dir: &Path, lang: &str) -> Model {
    let pack = dictation::pack(lang, |f| is_here(dir, f));
    Model { words: dir.join(pack.file.name), ear: dir.join(EAR.name), sums: [pack.file.whole_sum, EAR.whole_sum] }
}
/// How many bytes are still missing for this language.
pub fn missing(dir: &Path, lang: &str) -> u64 {
    dictation::missing(lang, |f| is_here(dir, f))
}
/// How much room they take, together with what has not come to an end.
pub fn takes(dir: &Path) -> u64 {
    known().flat_map(|f| [dir.join(f.name), part(dir, f), fresh(dir, f)]).filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum()
}
fn known() -> impl Iterator<Item = &'static File> {
    PACKS.iter().map(|p| &p.file).chain([&EAR])
}
fn part(dir: &Path, f: &File) -> PathBuf {
    dir.join(format!("{}.gz.part", f.name))
}
fn fresh(dir: &Path, f: &File) -> PathBuf {
    dir.join(format!("{}.new", f.name))
}
/// All of it goes. Only files we have put there ourselves, and the folder if nothing else is in it.
pub fn delete(dir: PathBuf, done: Post<()>) {
    dictate::let_go();
    thread("dictation files", move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        for f in known() {
            for p in [dir.join(f.name), part(&dir, f), fresh(&dir, f)] {
                let _ = fs::remove_file(p);
            }
        }
        let _ = fs::remove_dir(&dir);
        done(());
    });
}

/// Programs that are built to be looked into can be sent to a server on this computer. Never one that is published.
fn way(f: &File) -> String {
    let own = cfg!(debug_assertions).then(|| std::env::var("SMOOTH_VOICE_FILES").ok()).flatten().filter(|u| web::practice(u));
    own.map_or_else(|| f.url(), |u| format!("{u}/{}.gz", f.name))
}
pub fn begin(dir: PathBuf, lang: &str, say: Post<Step>) -> Fetch {
    let pack = dictation::pack(lang, |f| is_here(&dir, f));
    get(dir, vec![&EAR, &pack.file], way, say)
}
fn get(dir: PathBuf, files: Vec<&'static File>, way: impl Fn(&File) -> String + Send + 'static, say: Post<Step>) -> Fetch {
    let leash = Arc::new(Leash::default());
    let mine = leash.clone();
    thread("dictation files", move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let done = all(&dir, &files, &way, &mine, &|p| say(Step::Part(p)));
        // Whoever has stopped it knows.
        if !mine.is_cut() {
            say(done.map_or_else(Step::Failed, |()| Step::Here));
        }
    });
    Fetch(leash)
}
fn all(dir: &Path, files: &[&'static File], way: &dyn Fn(&File) -> String, leash: &Arc<Leash>, say: &dyn Fn(f32)) -> Result<(), Trouble> {
    let files: Vec<_> = files.iter().filter(|f| !is_right(dir, f)).collect();
    let (whole, large) = (files.iter().map(|f| f.size).sum::<u64>(), files.iter().map(|f| f.size + f.whole).sum::<u64>());
    fs::create_dir_all(dir).map_err(|e| Trouble::of(&e, large))?;
    let there = files.iter().filter_map(|f| part(dir, f).metadata().ok()).map(|m| m.len()).sum::<u64>();
    fits(large.saturating_sub(there), free(dir))?;
    let mut before = 0;
    for f in files {
        one(dir, f, &way(f), leash, &|n| say(((before + n) as f64 / whole.max(1) as f64).min(1.0) as f32))?;
        before += f.size;
    }
    Ok(())
}
fn one(dir: &Path, f: &File, url: &str, leash: &Arc<Leash>, say: &dyn Fn(u64)) -> Result<(), Trouble> {
    let (packed, new) = (part(dir, f), fresh(dir, f));
    let bad = |e: io::Error| Trouble::of(&e, f.size + f.whole);
    let mut to = fs::OpenOptions::new().create(true).truncate(false).write(true).open(&packed).map_err(bad)?;
    let mut have = to.seek(SeekFrom::End(0)).map_err(bad)?;
    if have > f.size {
        empty(&mut to).map_err(bad)?;
        have = 0;
    }
    say(have);
    while have < f.size {
        let (was, mut anew, mut stuck) = (have, true, None);
        let come = web::rest(url, have, leash, |goes_on, b| {
            // The server would not go on in the middle.
            if std::mem::take(&mut anew) && !goes_on {
                stuck = empty(&mut to).err();
                have = 0;
            }
            stuck = stuck.take().or_else(|| to.write_all(b).err());
            have += b.len() as u64;
            say(have);
            stuck.is_none() && have <= f.size
        });
        if let Some(e) = stuck {
            return Err(bad(e));
        }
        // A line may break. As long as something more comes each time, nobody has to hear of it.
        if leash.is_cut() || have <= was && (come.is_err() || have < f.size) {
            return Err(Trouble::Silence);
        }
    }
    drop(to);
    let done = fs::read(&packed).map_err(bad).and_then(|b| if b.len() as u64 == f.size && sha256(&b) == f.sum { Ok(b) } else { Err(Trouble::Changed) });
    let done = done.and_then(|b| gunzip(&b, f.whole as usize).filter(|w| w.len() as u64 == f.whole && sha256(w) == f.whole_sum).ok_or(Trouble::Changed));
    if done == Err(Trouble::Changed) {
        // The next time from the beginning, or it would never be right.
        let _ = fs::remove_file(&packed);
    }
    let done = done.and_then(|b| {
        let write = || {
            let mut to = fs::File::create(&new)?;
            to.write_all(&b)?;
            to.sync_all()
        };
        write().and_then(|()| fs::rename(&new, dir.join(f.name))).map_err(bad)
    });
    if done.is_ok() {
        let _ = fs::remove_file(&packed);
    } else {
        let _ = fs::remove_file(&new);
    }
    done
}
fn empty(f: &mut fs::File) -> io::Result<()> {
    f.set_len(0)?;
    f.rewind()
}
/// In one sentence what has gone wrong.
pub fn says(t: &Trouble) -> String {
    match t {
        Trouble::Silence | Trouble::Changed | Trouble::Room(_) => t.says(),
        _ => tr("The file could not be saved on this PC.").into(),
    }
}

#[cfg(test)]
mod tests;
