// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A new screenshot: what becomes of it when somebody touches it, and when nobody does.
use super::safe::{covers, draws, folder, lands, last, middle, newest, off, one, opened, presses, shots, taken, there, FROM};
use super::*;
use crate::shoot::{Keeps, Said, Shot, Snip, BINNED, FIELD, GIVEN};
use smooth_core::i18n::tr;
use smooth_platform::image::{self, Pixels};
use smooth_platform::{clipboard, giving};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, Arc};
use std::time::SystemTime;

/// In how many seconds the next one goes by itself, if one does.
fn left(a: &App) -> Option<f32> {
    let t = a.float_until().map(|t| t.saturating_duration_since(Instant::now()).as_secs_f32());
    assert_eq!(t.is_some(), a.waiting(Tick::Shot(crate::shoot::Due::Leaves)));
    t
}
fn gone(a: &mut App) {
    until(a, "it goes", |a| a.floating().is_empty());
}
fn read(f: &Path) -> Vec<u8> {
    image::decode(&std::fs::read(f).unwrap(), 0).unwrap().bgra
}
/// Its button for that, and the pointer is somewhere else afterwards.
fn does(a: &mut App, p: Part) {
    let id = last(a).id;
    presses(a, id, p, Button::Left);
    off(a);
}

#[test]
#[ignore = "needs a desktop"]
fn a_new_one_nobody_touches_is_saved_once_and_goes() {
    let Some(dir) = folder() else { return };
    // Not the first one ever, or a line on it would fade meanwhile.
    let (mut a, _queue) = one(|c| c.tools.hinted = true);
    let file = taken(&mut a).unwrap();
    let had = copied().len();
    let s = last(&a);
    assert!(s.shows && !s.pinned && !s.saved && files(&dir).is_empty(), "{s:?}");
    assert!(left(&a).is_some_and(|t| t > 7.0 && t <= 10.0), "{:?}", left(&a));
    // The pointer on it stops that, and off it it begins anew.
    let (x, y) = middle(&s);
    win::push(Ev::Move(s.input, x, y));
    a.run_for(500);
    assert_eq!(left(&a), None);
    off(&mut a);
    assert!(left(&a).is_some_and(|t| t > 9.5), "{:?}", left(&a));
    // While it waits there is that one timer, and nothing is painted or moved. (The minute may change once.)
    a.run_for(1200);
    let quiet: Vec<u64> = (0..2)
        .map(|_| {
            let was = smooth_compose::tally::sums();
            a.run_for(1000);
            smooth_compose::tally::sums().iter().zip(was).map(|(a, b)| a - b).sum()
        })
        .collect();
    assert!(quiet.contains(&0), "{quiet:?}");
    assert_eq!(a.timers.iter().filter(|t| matches!(t.0, Tick::Shot(_) | Tick::Float | Tick::FloatKey)).count(), 1);
    a.float_time_is_up();
    until(&mut a, "it says that it is saved", |a| last(a).saved);
    assert!(left(&a).is_some_and(|t| t < 1.5), "{:?}", left(&a));
    gone(&mut a);
    a.run_for(200);
    assert_eq!((files(&dir).len(), copied().len(), left(&a)), (1, had, None));
    assert!(shots(&a) == [file.clone()] && there(&file) && read(&files(&dir)[0]) == newest().0.bgra);
    // Whoever wants no files gets none.
    a.set(|c| c.tools.save = false);
    taken(&mut a);
    a.float_time_is_up();
    gone(&mut a);
    a.run_for(300);
    assert_eq!((files(&dir).len(), shots(&a).len()), (1, 2));
}

#[test]
#[ignore = "needs a desktop"]
fn the_cross_leaves_no_file() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let file = taken(&mut a).unwrap();
    does(&mut a, Part::Close);
    assert!(a.floating().is_empty());
    let id = {
        taken(&mut a);
        last(&a).id
    };
    presses(&mut a, id, Part::Picture, Button::Middle);
    a.run_for(500);
    assert!(a.floating().is_empty() && files(&dir).is_empty() && left(&a).is_none());
    assert!(shots(&a).len() == 2 && there(&file));
}

#[test]
#[ignore = "needs a desktop"]
fn copied_and_deleted_only_once_it_is_copied() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    taken(&mut a);
    does(&mut a, Part::Pin);
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    let saved = files(&dir);
    assert_eq!(saved.len(), 1);
    until(&mut a, "that has been read", |a| !a.float_tells());
    clipboard::REFUSES.store(true, Relaxed);
    let had = copied().len();
    does(&mut a, Part::Remove);
    until(&mut a, "it says so", |a| matches!(a.st.shoot.said, Some(Said::Trouble("Ça n’a pas été copié", _))));
    a.run_for(300);
    let s = last(&a);
    assert!(s.pinned && !s.leaves && s.saved && !a.float_tells(), "{s:?}");
    assert_eq!((files(&dir), copied().len()), (saved.clone(), had));
    clipboard::REFUSES.store(false, Relaxed);
    // With something drawn on it: that version is copied, and no file of it stays.
    covers(&mut a);
    off(&mut a);
    until(&mut a, "the file is the new one", |_| read(&files(&dir)[0]) == newest().0.bgra);
    let (had, now) = (copied().len(), newest().0);
    does(&mut a, Part::Remove);
    until(&mut a, "it is copied", |_| copied().len() > had);
    assert!(newest().0.bgra == now.bgra);
    gone(&mut a);
    a.run_for(300);
    assert_eq!((files(&dir).len(), copied().len(), shots(&a).len()), (0, had + 1, 1));
    assert!(there(&shots(&a)[0]));
}

#[test]
#[ignore = "needs a desktop"]
fn saved_twice_it_is_one_file_and_what_is_covered_is_nowhere() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    // Covered before it is saved for the first time.
    let old = taken(&mut a).unwrap();
    covers(&mut a);
    assert!(files(&dir).is_empty(), "it is a file though nobody has saved it");
    does(&mut a, Part::Pin);
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    does(&mut a, Part::Save);
    a.run_for(300);
    assert_eq!(files(&dir).len(), 1);
    assert!(read(&files(&dir)[0]) == newest().0.bgra && !there(&old));
    // And once more after that: it takes the place of the one from before.
    let first = newest().0;
    opened(&mut a);
    press(&mut a, 0, Act::Shoot(Shooting::Pen(Pen::Blur)));
    draws(&mut a, (FROM.0 + 60, FROM.1 + 100), (FROM.0 + 300, FROM.1 + 170));
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    lands(&mut a);
    until(&mut a, "it is the new one", |_| read(&files(&dir)[0]) == newest().0.bgra);
    does(&mut a, Part::Save);
    a.run_for(300);
    assert!(files(&dir).len() == 1 && newest().0.bgra != first.bgra && shots(&a).len() == 1);
    assert!(last(&a).pinned && last(&a).saved);
}

/// What Windows would have taken: never the same twice.
fn snip(n: u8) -> Pixels {
    let (w, h) = (400u32, 240u32);
    let bgra = (0..w * h).flat_map(|i| [(i % w) as u8, (i / w) as u8, n.wrapping_mul(37), 255]).collect();
    Pixels { w, h, bgra }
}
/// It comes from the clipboard of Windows, as the thread that listens to it hands it over.
fn snipped(a: &mut App, p: &Pixels) {
    crate::jobs::keep_snip(&a.link, p.clone(), None, SystemTime::now(), || None);
    a.turn();
}
/// The same up to where it is shown, and what is still to do then.
fn shown(a: &mut App, p: &Pixels) -> Keeps {
    let keeps = Shot::shown(&a.link, Arc::new(p.clone()), Snip::new(SystemTime::now(), p));
    a.turn();
    keeps
}
/// Says which file there is of it in the list.
fn kept(link: &crate::jobs::Link, keeps: Keeps, p: &Pixels) -> String {
    let png = image::png(p).unwrap();
    let c = crate::jobs::keep_shot(p, &png).unwrap();
    let smooth_core::stash::StashKind::Image(file) = c.kind.clone() else { unreachable!() };
    keeps.done(link, Some(png), Some(c));
    file
}
/// It is there before it is packed. Whatever somebody does with it meanwhile works at the first click, and promises nothing that is not so.
#[test]
#[ignore = "needs a desktop"]
fn a_snip_can_be_used_before_it_is_kept() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let link = a.link.clone();
    // Saved: it says so only once there is a file, and it is in the list as well.
    let p = snip(50);
    let keeps = shown(&mut a, &p);
    lands(&mut a);
    assert!(shots(&a).is_empty() && a.float_kept(last(&a).id).bgra == p.bgra);
    does(&mut a, Part::Save);
    a.run_for(400);
    assert!(!last(&a).saved && files(&dir).is_empty());
    let file = kept(&link, keeps, &p);
    until(&mut a, "it is listed", |a| shots(a) == [file.clone()]);
    later(&mut a, "it is saved", |a| last(a).saved);
    assert!(files(&dir).len() == 1 && read(&files(&dir)[0]) == p.bgra && there(&file));
    gone(&mut a);
    assert_eq!(shots(&a), [file]);

    // Copied and deleted: it is copied at once, and it leaves once that is so.
    let p = snip(51);
    let (keeps, had) = (shown(&mut a, &p), copied().len());
    lands(&mut a);
    does(&mut a, Part::Remove);
    until(&mut a, "it is copied", |_| copied().len() == had + 1);
    a.run_for(300);
    assert!(newest().0.bgra == p.bgra && !last(&a).leaves);
    kept(&link, keeps, &p);
    gone(&mut a);
    a.run_for(200);
    assert_eq!((shots(&a).len(), files(&dir).len()), (2, 1));

    // The clipboard is taken: nothing is deleted, neither before it is packed nor after.
    let p = snip(52);
    let theirs = writes(&dir, "a.png", &p);
    let keeps = shown(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Pin);
    clipboard::REFUSES.store(true, Relaxed);
    does(&mut a, Part::Remove);
    until(&mut a, "it says so", |a| matches!(a.st.shoot.said, Some(Said::Trouble("Ça n’a pas été copié", _))));
    clipboard::REFUSES.store(false, Relaxed);
    let file = kept(&link, keeps, &p);
    until(&mut a, "it is listed", |a| shots(a).len() == 3);
    a.run_for(300);
    assert!(!last(&a).leaves && theirs.exists() && there(&file) && binned().is_empty());
    does(&mut a, Part::Close);
    gone(&mut a);

    // Closed: it is no file, and in the list all the same.
    let p = snip(53);
    let keeps = shown(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Close);
    gone(&mut a);
    let file = kept(&link, keeps, &p);
    until(&mut a, "it is listed", |a| shots(a).contains(&file));
    a.run_for(200);
    assert_eq!((shots(&a).len(), files(&dir).len()), (4, 2));
}
#[test]
#[ignore = "needs a desktop"]
fn a_blur_on_a_snip_that_is_not_kept_yet_leaves_no_original() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let link = a.link.clone();
    for late in [false, true] {
        let p = snip(54 + late as u8);
        let keeps = shown(&mut a, &p);
        lands(&mut a);
        does(&mut a, Part::Pin);
        covers(&mut a);
        if late {
            // And saved after that.
            off(&mut a);
            does(&mut a, Part::Save);
        }
        assert!(newest().0.bgra != p.bgra);
        let file = kept(&link, keeps, &p);
        until(&mut a, "it is listed", |a| shots(a).len() == 1 + late as usize);
        a.run_for(300);
        assert!(shots(&a).len() == 1 + late as usize && !shots(&a).contains(&file) && !there(&file), "the original is still there");
        assert!(image::decode(&crate::pictures::ours().read(&shots(&a)[0]).unwrap(), 0).unwrap().bgra == newest().0.bgra);
        assert!(a.float_kept(last(&a).id).bgra == newest().0.bgra, "the original comes back on the screen");
    }
    later(&mut a, "it is saved", |a| last(a).saved);
    assert!(files(&dir).len() == 1 && read(&files(&dir)[0]) == newest().0.bgra);
}
/// The program ends between the two.
#[test]
#[ignore = "needs a desktop"]
fn a_snip_that_is_not_kept_yet_is_saved_at_the_end() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let p = snip(56);
    let keeps = shown(&mut a, &p);
    lands(&mut a);
    let (link, q) = (a.link.clone(), p.clone());
    let packs = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        kept(&link, keeps, &q);
    });
    a.save_shots();
    a.shots_saved(Duration::from_millis(2500));
    packs.join().unwrap();
    assert!(files(&dir).len() == 1 && read(&files(&dir)[0]) == p.bgra);
}
/// Windows tells of the same one twice, and somebody takes two in a row.
#[test]
#[ignore = "needs a desktop"]
fn snips_come_once_and_in_their_order() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let link = a.link.clone();
    let (p, q) = (snip(57), snip(58));
    let (one, again) = (shown(&mut a, &p), shown(&mut a, &p));
    assert_eq!(a.floating().len(), 1);
    let first = kept(&link, one, &p);
    kept(&link, again, &p);
    a.run_for(100);
    assert_eq!((a.floating().len(), shots(&a)), (1, vec![first.clone()]));
    let two = shown(&mut a, &q);
    let second = kept(&link, two, &q);
    a.run_for(300);
    lands(&mut a);
    let all = a.floating();
    assert!(all.len() == 2 && a.float_kept(all[0].id).bgra == p.bgra && a.float_kept(all[1].id).bgra == q.bgra);
    assert_eq!(shots(&a), [second, first]);
}
/// One of ours that is saved before it is packed stays in the list.
#[test]
#[ignore = "needs a desktop"]
fn one_of_ours_saved_at_once_is_listed() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    clipboard::SLOW.store(1500, Relaxed);
    begin_tool(&mut a, 0, Tool::Shot);
    drag(&mut a, 0, FROM, (FROM.0 + 300, FROM.1 + 200));
    lands(&mut a);
    does(&mut a, Part::Save);
    assert!(copied().is_empty() && shots(&a).is_empty(), "the clipboard was too quick for this");
    clipboard::SLOW.store(0, Relaxed);
    later(&mut a, "it is saved", |a| last(a).saved);
    a.run_for(200);
    assert_eq!((copied().len(), shots(&a).len(), files(&dir).len()), (1, 1, 1));
    assert!(there(&shots(&a)[0]));
}
fn binned() -> Vec<PathBuf> {
    BINNED.lock().unwrap().clone()
}
/// Their file goes only once no second one can come any more.
fn later(a: &mut App, what: &str, mut f: impl FnMut(&mut App) -> bool) {
    let since = Instant::now();
    while !f(a) {
        assert!(since.elapsed() < Duration::from_secs(14), "{what} never happens");
        a.run_for(20);
    }
}
fn writes(dir: &Path, name: &str, p: &Pixels) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let f = dir.join(name);
    std::fs::write(&f, image::png(p).unwrap()).unwrap();
    f
}
#[test]
#[ignore = "needs a desktop"]
fn a_snip_of_windows_is_saved_once() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    // Windows has saved it: before that, or a little late. Then once is enough.
    for late in [false, true] {
        let p = snip(1 + late as u8);
        if !late {
            writes(&dir, "a.png", &p);
        }
        snipped(&mut a, &p);
        lands(&mut a);
        assert!(last(&a).shows && last(&a).counts);
        assert!(a.float_kept(last(&a).id).bgra == p.bgra, "not in all its size");
        does(&mut a, Part::Save);
        if late {
            a.run_for(900);
            assert!(!last(&a).saved);
            writes(&dir, "b.png", &p);
        }
        until(&mut a, "it is saved", |a| last(a).saved);
        gone(&mut a);
        assert_eq!(files(&dir).len(), 1 + late as usize);
    }
    // One pixel is another one, or there is none: then it is ours to save.
    for n in [3, 4] {
        let p = snip(n);
        if n == 3 {
            let mut other = snip(n);
            other.bgra[4 * 777] ^= 1;
            writes(&dir, "c.png", &other);
        }
        let had = files(&dir);
        snipped(&mut a, &p);
        lands(&mut a);
        does(&mut a, Part::Save);
        a.run_for(300);
        until(&mut a, "it is saved", |a| last(a).saved);
        let new: Vec<_> = files(&dir).into_iter().filter(|f| !had.contains(f)).collect();
        assert!(new.len() == 1 && read(&new[0]) == p.bgra, "{new:?}");
        gone(&mut a);
    }
    assert!(BINNED.lock().unwrap().is_empty());
}

#[test]
#[ignore = "needs a desktop"]
fn a_snip_of_windows_goes_only_if_it_is_that_one() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let p = snip(10);
    let mut other = snip(10);
    other.bgra[4 * 777] ^= 1;
    let (theirs, near) = (writes(&dir, "a.png", &p), writes(&dir, "b.png", &other));
    snipped(&mut a, &p);
    lands(&mut a);
    let had = copied().len();
    does(&mut a, Part::Remove);
    gone(&mut a);
    assert!(binned().is_empty(), "another one may still come");
    later(&mut a, "it goes into the bin", |_| binned() == [theirs.clone()]);
    assert!(near.exists() && copied().len() == had + 1 && newest().0.bgra == p.bgra && shots(&a).len() == 1);
    // Nobody knows which of two it was.
    let p = snip(11);
    writes(&dir, "c.png", &p);
    writes(&dir, "d.png", &p);
    snipped(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Remove);
    gone(&mut a);
    a.run_for(9000);
    assert_eq!(binned().len(), 1);
    // Something on it is covered: what Windows has saved shows it, so that does not stay there.
    let p = snip(12);
    let theirs = writes(&dir, "e.png", &p);
    snipped(&mut a, &p);
    lands(&mut a);
    let old = shots(&a)[0].clone();
    covers(&mut a);
    later(&mut a, "the original goes into the bin", |_| binned().last() == Some(&theirs));
    until(&mut a, "and out of the list", |a| !there(&old) && !shots(a).contains(&old));
    // What is drawn on is never theirs, so it is saved as ours.
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    assert!(files(&dir).iter().any(|f| read(f) == newest().0.bgra));
}

/// Windows had saved it, and that counted. With something covered it is a file of ours first, and only then theirs goes.
#[test]
#[ignore = "needs a desktop"]
fn a_blur_on_a_saved_snip_is_saved_as_well() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let p = snip(40);
    let theirs = writes(&dir, "a.png", &p);
    snipped(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Pin);
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    assert_eq!(files(&dir), std::slice::from_ref(&theirs));
    covers(&mut a);
    until(&mut a, "it is saved as it is now", |_| files(&dir).iter().any(|f| *f != theirs && read(f) == newest().0.bgra));
    assert!(binned().is_empty() && last(&a).saved);
    later(&mut a, "theirs goes", |_| binned() == [theirs.clone()]);

    // Ours cannot be written: then theirs is all there is, and stays.
    let p = snip(41);
    writes(&dir, "b.png", &p);
    snipped(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Pin);
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    let nowhere = dir.join("a.png").join("no folder");
    a.set(|c| c.tools.folder = nowhere.to_string_lossy().into_owned());
    covers(&mut a);
    a.run_for(9000);
    assert!(!last(&a).saved && binned().len() == 1);
}
/// Another program has theirs open when the blur is kept. Whoever closes the picture tries it again.
#[test]
#[ignore = "needs a desktop"]
fn an_original_that_stays_is_not_forgotten() {
    use std::os::windows::fs::OpenOptionsExt;
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let p = snip(42);
    let theirs = writes(&dir, "a.png", &p);
    let holds = std::fs::OpenOptions::new().read(true).share_mode(0).open(&theirs).unwrap();
    snipped(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Pin);
    covers(&mut a);
    let says = tr("The unblurred original is still in the Screenshots folder.");
    later(&mut a, "it is told", |a| matches!(&a.st.shoot.said, Some(Said::Trouble(t, _)) if *t == says));
    drop(holds);
    assert!(binned().is_empty());
    does(&mut a, Part::Close);
    until(&mut a, "it goes", |_| binned() == [theirs.clone()]);
}
/// There is no time to wait for a file of Windows any more: then it is ours, and soon.
#[test]
#[ignore = "needs a desktop"]
fn the_end_does_not_wait_for_windows() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let p = snip(43);
    snipped(&mut a, &p);
    lands(&mut a);
    does(&mut a, Part::Save);
    a.run_for(300);
    assert!(files(&dir).is_empty());
    let since = Instant::now();
    a.save_shots();
    a.shots_saved(Duration::from_millis(2500));
    assert!(since.elapsed() < Duration::from_millis(2000), "{:?}", since.elapsed());
    assert!(files(&dir).len() == 1 && read(&files(&dir)[0]) == p.bgra);
}
/// The search for a file takes seconds. The clipboard does not wait for that, and what somebody copies meanwhile stays there.
#[test]
#[ignore = "needs a desktop"]
fn a_late_copy_never_takes_the_place_of_a_newer_one() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    snipped(&mut a, &snip(44));
    lands(&mut a);
    does(&mut a, Part::Save);
    let had = copied().len();
    does(&mut a, Part::Remove);
    a.run_for(500);
    assert_eq!(copied().len(), had + 1, "it waits for the file");
    gone(&mut a);
    // The clipboard is slow, and somebody copies something else before it is this one's turn.
    snipped(&mut a, &snip(45));
    lands(&mut a);
    clipboard::SLOW.store(500, Relaxed);
    does(&mut a, Part::Remove);
    clipboard::SLOW.store(0, Relaxed);
    let _ = clipboard::write(0, clipboard::Clip::Text("newer".into()));
    a.run_for(1500);
    assert!(matches!(copied().last(), Some(Kept::Other(clipboard::Clip::Text(t)) | Kept::Text(t)) if t == "newer"), "{:?}", copied().last());
    assert_eq!(a.floating().len(), 1);
}
/// The disk is full, so it is in no list. It floats all the same.
#[test]
#[ignore = "needs a desktop"]
fn a_snip_that_cannot_be_listed_floats() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let to = crate::pictures::ours().folder();
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(&to, b"no folder").unwrap();
    let p = snip(46);
    snipped(&mut a, &p);
    until(&mut a, "it floats", |a| !a.floating().is_empty());
    lands(&mut a);
    assert!(a.float_kept(last(&a).id).bgra == p.bgra && shots(&a).is_empty());
}

#[test]
#[ignore = "needs a desktop"]
fn a_snip_of_windows_keeps_out_of_the_way() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let mut n = 20;
    let mut comes = |a: &mut App| {
        n += 1;
        snipped(a, &snip(n));
        let is = !a.floating().is_empty();
        a.floating().iter().for_each(|f| presses(a, f.id, Part::Close, Button::Left));
        a.run_for(300);
        is
    };
    assert!(comes(&mut a));
    a.game = true;
    assert!(!comes(&mut a), "in a game");
    (a.game, a.covered) = (false, vec![1]);
    assert!(!comes(&mut a), "over a film");
    a.covered = vec![];
    a.set(|c| c.alerts.shots = false);
    assert!(!comes(&mut a), "though nobody wants it");
    assert_eq!(shots(&a).len(), 4);
}

#[test]
#[ignore = "needs a desktop"]
fn whatever_is_not_saved_yet_is_when_the_program_ends() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    // One that stays and one that is new, one that is a file already, and one that is being drawn on.
    taken(&mut a);
    does(&mut a, Part::Pin);
    taken(&mut a);
    does(&mut a, Part::Pin);
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    taken(&mut a);
    taken(&mut a);
    opened(&mut a);
    a.save_shots();
    a.shots_saved(Duration::from_secs(5));
    assert_eq!(files(&dir).len(), 4);
    let ours: Vec<Vec<u8>> = files(&dir).iter().map(|f| read(f)).collect();
    for k in copied() {
        let Kept::Picture(p, _) = k else { continue };
        assert_eq!(ours.iter().filter(|b| **b == p.bgra).count(), 1);
    }
    a.run_for(300);
    // Whoever wants no files gets none then either.
    a.set(|c| c.tools.save = false);
    taken(&mut a);
    a.save_shots();
    a.shots_saved(Duration::from_secs(5));
    assert_eq!(files(&dir).len(), 4);
}

#[test]
#[ignore = "needs a desktop"]
fn two_in_a_row_are_both_there() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let m = a.screens[0].m.clone();
    taken(&mut a);
    let alone = last(&a);
    taken(&mut a);
    a.run_for(600);
    lands(&mut a);
    let all = a.floating();
    let (old, new) = (&all[0], &all[1]);
    let apart = |a: smooth_core::Rect, b: smooth_core::Rect| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y;
    assert!(near(new.there.bottom(), alone.there.bottom()) && old.there.y < alone.there.y, "{old:?} {new:?}");
    for (p, q) in [(old.there, new.there), (old.row, new.there), (old.there, new.row), (old.row, new.row)] {
        assert!(apart(p, q), "{p:?} lies on {q:?}");
    }
    for s in [old, new] {
        assert!(s.shows && s.row.x >= m.x as f32 && s.row.right() <= (m.x + m.w) as f32 && s.row.bottom() <= (m.y + m.h) as f32);
        for p in [Part::Edit, Part::Remove, Part::Save, Part::Pin, Part::Close] {
            let at = a.float_part(s.id, p);
            assert!(win::takes(s.input, at), "{p:?}");
        }
    }
    // The first one is closed, and the gap with it: the other one stays where it is.
    let (old, new) = (old.id, new.id);
    presses(&mut a, new, Part::Close, Button::Left);
    a.run_for(600);
    assert_eq!(last(&a).id, old);
    // A little one, and a wide one: all its buttons are on the screen, and can be pressed.
    for to in [(FROM.0 + 40, FROM.1 + 16), (FROM.0 + 900, FROM.1 + 30)] {
        begin_tool(&mut a, 0, Tool::Shot);
        drag(&mut a, 0, FROM, to);
        lands(&mut a);
        a.run_for(600);
        let s = last(&a);
        assert!(s.row.right() <= (m.x + m.w) as f32 && s.there.right() <= (m.x + m.w) as f32, "{s:?}");
        for p in [Part::Edit, Part::Remove, Part::Save, Part::Pin, Part::Close] {
            let at = a.float_part(s.id, p);
            assert!(win::takes(s.input, at), "{p:?}");
        }
        does(&mut a, Part::Close);
    }
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 2.0
}

#[test]
#[ignore = "needs a desktop"]
fn a_pinned_one_stays() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    taken(&mut a);
    // Only the first one ever says that it can be moved.
    assert!(a.float_hint() && a.st.cfg.tools.hinted);
    does(&mut a, Part::Pin);
    let s = last(&a);
    assert!(s.pinned && !s.shows && left(&a).is_none(), "{s:?}");
    does(&mut a, Part::Save);
    until(&mut a, "it is saved", |a| last(a).saved);
    a.run_for(2500);
    assert!(last(&a).pinned && left(&a).is_none() && files(&dir).len() == 1);
    // Its buttons come with the pointer, and one more of them.
    let (x, y) = middle(&s);
    win::push(Ev::Move(s.input, x, y));
    a.run_for(50);
    assert!(last(&a).shows && last(&a).row.w > s.row.w - 1.0);
    // Not any more: it goes like any other that is saved.
    does(&mut a, Part::Pin);
    assert!(!last(&a).pinned && left(&a).is_some_and(|t| t < 1.5));
    gone(&mut a);
    taken(&mut a);
    assert!(!a.float_hint());
}

/// One click takes it along, and the next one says where it goes.
#[test]
#[ignore = "needs a desktop"]
fn it_is_pasted_with_two_clicks() {
    use giving::Step;
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    taken(&mut a);
    does(&mut a, Part::Pin);
    let m = a.screens[0].m.clone();
    let field = smooth_core::capture::Area::new(m.x + 200, m.y + 200, 500, 60);
    let (on, beside) = ((field.x + 100, field.y + 30), (field.x + 100, field.y + 300));
    FIELD.set(Some(giving::Field { at: field, window: 1, point: (0, 0) }));
    let given = || GIVEN.with_borrow(|g| g.len());
    let id = last(&a).id;
    for (n, (at, what, pastes)) in [(on, Step::Clicks, 1), (beside, Step::Clicks, 1), (on, Step::Ends, 1), (on, Step::Clicks, 2)].into_iter().enumerate() {
        presses(&mut a, id, Part::Give, Button::Left);
        let drag = n as u64 + 1;
        a.float_strolls(drag, beside, Step::Goes);
        a.float_strolls(drag, on, Step::Goes);
        // One of an earlier time is not meant.
        a.float_strolls(drag - 1, on, Step::Clicks);
        a.run_for(50);
        assert!(given() <= pastes);
        a.float_strolls(drag, at, what);
        a.run_for(500);
        assert_eq!(given(), pastes, "{n}");
        // It is over, whatever the pointer does then.
        a.float_strolls(drag, on, Step::Clicks);
        a.run_for(50);
        assert_eq!((given(), a.floating().len()), (pastes, 1), "{n}");
    }
    // It ends by itself: after a while, when the computer is locked, and when something takes all of a screen.
    for n in 0..3 {
        presses(&mut a, id, Part::Give, Button::Left);
        assert!(!a.float_gives_nothing());
        match n {
            0 => a.float_strolled(),
            1 => win::push(Ev::Locked(true)),
            _ => a.covered = vec![1],
        }
        a.run_for(150);
        assert!(a.float_gives_nothing(), "{n}");
        win::push(Ev::Locked(false));
        a.covered = vec![];
        a.floats_aside();
        a.run_for(500);
    }
    assert_eq!(given(), 2);
}
