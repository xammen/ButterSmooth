// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What must never happen to a picture of the screen, or to whoever takes one.
use super::*;
use crate::shoot::{Part, Seen};
use smooth_core::stash::StashKind;
use smooth_platform::image::Pixels;
use smooth_platform::{clipboard, ocr, screen};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

pub const FROM: (i32, i32) = (75, 312);
pub const TO: (i32, i32) = (525, 500);

pub fn folder() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("SMOOTH_HOME")?).join("Mes captures"))
}
/// One screen is enough here.
pub fn one(set: impl FnOnce(&mut Config)) -> (App, impl Sized) {
    begin(three()[..1].to_vec(), |c| {
        c.tools.folder = folder().unwrap().to_string_lossy().into_owned();
        c.feeds.clipboard = true;
        set(c);
    })
}
/// The newest of those that float.
pub fn last(a: &App) -> Seen {
    a.floating().last().expect("nothing floats").clone()
}
pub fn lands(a: &mut App) {
    until(a, "it lands", |a| a.floating().last().is_some_and(|f| !f.away && !f.blank && f.now == f.there) && a.work.is_empty());
}
pub fn middle(s: &Seen) -> (i32, i32) {
    (s.there.cx() as i32, s.there.cy() as i32)
}
/// The pointer goes to a part of it, and presses that.
pub fn presses(a: &mut App, id: u64, p: Part, b: Button) {
    let s = a.floating().into_iter().find(|f| f.id == id).unwrap();
    let (x, y) = middle(&s);
    win::push(Ev::Move(s.input, x, y));
    a.run_for(20);
    let (x, y) = if p == Part::Picture { (x, y) } else { a.float_part(id, p) };
    win::push(Ev::Move(s.input, x, y));
    a.run_for(20);
    assert_eq!(a.floating().iter().find(|f| f.id == id).unwrap().over, Some(p));
    win::push(Ev::Press(s.input, b, x, y));
    win::push(Ev::Release(s.input, b, x, y));
    a.run_for(20);
}
/// The pointer is on none of them any more.
pub fn off(a: &mut App) {
    for f in a.floating().iter().filter(|f| f.over.is_some()) {
        win::push(Ev::Leave(f.input));
    }
    a.run_for(20);
}
/// How far the picture that is drawn on lies from where it was taken.
pub fn shift(a: &App) -> (i32, i32) {
    let v = a.work.view().expect("nobody draws").0;
    (v.x.round() as i32 - FROM.0, v.y.round() as i32 - FROM.1)
}
/// As on the page it was taken from, wherever it lies now.
pub fn draws(a: &mut App, from: (i32, i32), to: (i32, i32)) {
    let by = shift(a);
    drag(a, 0, (from.0 + by.0, from.1 + by.1), (to.0 + by.0, to.1 + by.1));
}
pub fn shots(a: &App) -> Vec<String> {
    a.st.stash.items.iter().filter(|i| i.shot()).filter_map(|i| if let StashKind::Image(f) = &i.kind { Some(f.clone()) } else { None }).collect()
}
pub fn there(f: &str) -> bool {
    smooth_platform::util::data_dir().exists() && crate::pictures::ours().exists(Path::new(f))
}
/// A picture, taken and landed; which file there is of it in the list, if it is listed.
pub fn taken(a: &mut App) -> Option<String> {
    // Never the same twice, or it would be the same entry of the list.
    static N: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    let had = shots(a);
    begin_tool(a, 0, Tool::Shot);
    drag(a, 0, FROM, (TO.0 + 4 * N.fetch_add(1, Relaxed), TO.1));
    lands(a);
    if a.st.cfg.feeds.clipboard {
        until(a, "it is listed", |a| shots(a).iter().any(|s| !had.contains(s)));
    }
    shots(a).into_iter().find(|s| !had.contains(s))
}
pub fn opened(a: &mut App) {
    a.run_for(100);
    let id = last(a).id;
    presses(a, id, Part::Picture, Button::Left);
    until(a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
}
pub fn sheet(a: &App) -> isize {
    a.work.windows()[0].1
}
/// The hand goes down and on, and stays down.
pub fn holds(a: &mut App, pen: Pen, from: (i32, i32), to: (i32, i32)) {
    press(a, 0, Act::Shoot(Shooting::Pen(pen)));
    let (w, m, by) = (sheet(a), a.screens[0].m.clone(), shift(a));
    let (from, to) = ((from.0 + by.0, from.1 + by.1), (to.0 + by.0, to.1 + by.1));
    win::push(Ev::Press(w, Button::Left, m.x + from.0, m.y + from.1));
    win::push(Ev::Move(w, m.x + to.0, m.y + to.1));
    a.run_for(40);
}
pub fn newest() -> (Pixels, bool) {
    let Some(Kept::Picture(p, secret)) = copied().last().cloned() else { panic!("no picture is copied") };
    (p, secret)
}
pub fn covers(a: &mut App) {
    opened(a);
    press(a, 0, Act::Shoot(Shooting::Pen(Pen::Blur)));
    draws(a, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
    let had = copied().len();
    key(a, VK_RETURN);
    until(a, "it is copied", |_| copied().len() > had);
    lands(a);
}

#[test]
#[ignore = "needs a desktop"]
fn a_blur_still_in_the_hand_is_on_the_picture() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    // A wide one, and one so small that letting go of it would be a slip.
    for wide in [300, 5] {
        taken(&mut a);
        let (first, had) = (newest().0, copied().len());
        opened(&mut a);
        // Something is written there: not all of it is of one colour.
        let plain = |x: i32| (52..98).all(|y| (0..5).all(|n| first.bgra[((y * first.w as i32 + x + n) * 4) as usize..][..3] == first.bgra[((50 * first.w as i32 + x) * 4) as usize..][..3]));
        let x = (30..200).find(|x| !plain(*x)).expect("nothing is written there");
        let from = (FROM.0 + x, FROM.1 + 50);
        holds(&mut a, Pen::Blur, from, (from.0 + wide, from.1 + 50));
        key(&mut a, VK_RETURN);
        until(&mut a, "it is copied", |_| copied().len() > had);
        let (p, secret) = newest();
        assert_ne!(first.bgra, p.bgra, "what was covered on the screen is there to be seen");
        assert!(secret, "Windows may keep it");
        lands(&mut a);
        a.run_for(300);
    }
    a.save_shots();
    a.shots_saved(Duration::from_secs(5));
    let covered: Vec<_> = copied().iter().filter_map(|k| if let Kept::Picture(p, _) = k { Some(p.bgra.clone()) } else { None }).collect();
    let saved: Vec<_> = files(&dir).iter().map(|f| smooth_platform::image::decode(&std::fs::read(f).unwrap(), 0).unwrap().bgra).collect();
    assert!(saved.len() == 2 && [1, 3].iter().all(|n| saved.contains(&covered[*n])), "what is saved is not what was seen");
}

/// The lines of text are known only when the hand is already at it: that changes nothing any more.
#[test]
#[ignore = "needs a desktop"]
fn what_is_covered_is_what_was_seen() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    ocr::SLOW.store(1500, Relaxed);
    taken(&mut a);
    let first = newest().0;
    opened(&mut a);
    let had = copied().len();
    holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 60), (FROM.0 + 330, FROM.1 + 74));
    // A line that is partly under the hand, and mostly above it.
    a.lines_read(vec![smooth_core::rect(0.0, 40.0, 400.0, 24.0)]);
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    let (p, row) = (newest().0, first.w as usize * 4);
    let other: Vec<usize> = (0..first.h as usize).filter(|y| first.bgra[y * row..][..row] != p.bgra[y * row..][..row]).collect();
    assert!(!other.is_empty() && other.iter().all(|y| (60..74).contains(y)), "{other:?}");
    ocr::SLOW.store(0, Relaxed);
}

/// Its text is still being read when something on it is covered, or when it is put away and taken up once more.
#[test]
#[ignore = "needs a desktop"]
fn a_text_from_before_the_cover_is_not_copied() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let texts = || copied().iter().filter(|k| matches!(k, Kept::Text(_))).count();
    for closes in [false, true] {
        taken(&mut a);
        opened(&mut a);
        ocr::SLOW.store(900, Relaxed);
        press(&mut a, 0, Act::Shoot(Shooting::Copy));
        holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
        if closes {
            key(&mut a, VK_RETURN);
            lands(&mut a);
            opened(&mut a);
        }
        a.run_for(1300);
        assert_eq!(texts(), 0, "what is covered can be pasted");
        ocr::SLOW.store(0, Relaxed);
        // One step back for what is in the hand, and one to leave.
        while a.work.view().is_some() {
            key(&mut a, VK_ESCAPE);
        }
        lands(&mut a);
        a.run_for(300);
    }
}

/// Also when it is copied from our own list.
#[test]
#[ignore = "needs a desktop"]
fn windows_keeps_none_of_them() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    opened(&mut a);
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    lands(&mut a);
    a.run.hands_off = false;
    a.copy_item(a.st.stash.items[0].id);
    a.run.hands_off = true;
    assert_eq!(copied().len(), had + 2);
    assert!(copied().iter().all(|k| matches!(k, Kept::Picture(_, true))), "Windows may keep one");
}

#[test]
#[ignore = "needs a desktop"]
fn the_original_is_in_no_list_any_more() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    // Kept by somebody.
    let old = taken(&mut a).unwrap();
    let id = a.st.stash.items[0].id;
    a.st.stash.items[0].pinned = true;
    covers(&mut a);
    until(&mut a, "the covered one has its place", |a| shots(a).first().is_some_and(|s| *s != old));
    a.run_for(100);
    assert_eq!((shots(&a).len(), a.st.stash.items[0].pinned, a.st.stash.items[0].id), (1, true, id));
    assert!(!there(&old) && there(&shots(&a)[0]));
    // Kept, and since then nothing is listed any more.
    let old = taken(&mut a).unwrap();
    a.st.stash.items[0].pinned = true;
    a.st.cfg.feeds.clipboard = false;
    covers(&mut a);
    until(&mut a, "it is gone", |_| !there(&old));
    assert!(!shots(&a).contains(&old) && a.st.stash.items.iter().all(|i| i.pinned) && shots(&a).len() == 2);
    a.st.cfg.feeds.clipboard = true;
    // Deleted a moment ago, and brought back.
    let old = taken(&mut a).unwrap();
    a.delete(&[a.st.stash.items[0].id]);
    covers(&mut a);
    until(&mut a, "it is gone", |_| !there(&old));
    a.undo_delete();
    a.run_for(100);
    assert!(!shots(&a).contains(&old), "it can be brought back");
    assert!(shots(&a).iter().all(|s| there(s)));
}

/// What came of an older one is heard after what came of the newest.
#[test]
#[ignore = "needs a desktop"]
fn a_late_answer_does_not_bring_the_original_back() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let old = taken(&mut a).unwrap();
    let first = newest().0;
    covers(&mut a);
    until(&mut a, "the covered one has its place", |a| shots(a).first().is_some_and(|s| *s != old));
    let now = shots(&a);
    let file = a.late_answer(&first);
    a.run_for(100);
    assert_eq!(shots(&a), now);
    assert!(!there(&file), "its file is left");
    opened(&mut a);
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    assert_ne!(newest().0.bgra, first.bgra, "what lies under the marks is the original again");
}

#[test]
#[ignore = "needs a desktop"]
fn no_message_takes_the_place_of_a_choice() {
    let Some(_) = folder() else { return };
    // The folder is a file, so nothing can be saved there.
    let no = Path::new(&std::env::var_os("SMOOTH_HOME").unwrap()).join("no folder");
    std::fs::write(&no, b"").unwrap();
    let (mut a, _queue) = one(|c| c.tools.folder = no.to_string_lossy().into_owned());
    let trouble = |a: &App| matches!((&a.st.guise, &a.st.shoot.said), (Some((_, Guise::Say)), Some(Said::Trouble(..))));
    // The next one is chosen while the first is still being written.
    begin_tool(&mut a, 0, Tool::Shot);
    drag(&mut a, 0, (10, 10), (2500, 1300));
    lands(&mut a);
    let id = last(&a).id;
    presses(&mut a, id, Part::Save, Button::Left);
    a.use_tool(Tool::Shot, 1);
    for _ in 0..30 {
        a.run_for(50);
        assert!(matches!(a.st.guise, Some((_, Guise::Pick))), "{:?} has taken its place", a.st.guise);
    }
    assert_eq!(a.work.windows().len(), 1);
    key(&mut a, VK_ESCAPE);
    until(&mut a, "now it is said", |a| trouble(a));
    assert!(a.work.windows().is_empty());
    until(&mut a, "that has been read", |a| a.st.guise.is_none() && a.st.shoot.said.is_none());
    // And while somebody draws.
    taken(&mut a);
    let id = last(&a).id;
    presses(&mut a, id, Part::Save, Button::Left);
    until(&mut a, "that is not saved either", |a| trouble(a));
    // It is nowhere else, so it stays.
    assert!(!last(&a).saved && !last(&a).counts);
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    opened(&mut a);
    let (id, turn) = a.last_shot();
    a.shot_copied(id, turn, false);
    a.run_for(200);
    assert!(matches!(a.st.guise, Some((_, Guise::Edit))) && a.work.view().is_some());
    key(&mut a, VK_ESCAPE);
    until(&mut a, "now it is said", |a| trouble(a));
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    // Whatever else goes wrong: nothing lies over a screen that nobody can get rid of.
    for _ in 0..2 {
        begin_tool(&mut a, 0, Tool::Shot);
        a.turn_into(1, None);
        until(&mut a, "the screen is itself again", |a| a.work.windows().is_empty() && a.work.is_empty());
    }
}

#[test]
#[ignore = "needs a desktop"]
fn a_covered_window_is_never_taken_with_another_on_it() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let m = a.screens[0].m.clone();
    let panes = screen::panes(&[], std::slice::from_ref(&m));
    let (chat, page) = (panes[0], panes[1]);
    // On the page, right of its middle, is where the chat lies over it.
    let clean = |p: &Pixels| p.bgra[((p.h / 2 * p.w + p.w - 20) * 4) as usize..][..3] == [0xf2, 0xf6, 0xf7];
    let on = |a: &mut App, x: i32, y: i32| drag(a, 0, (x - m.x, y - m.y), (x - m.x, y - m.y));
    // Something comes up over the chat while the screens are taken, and lets clicks through.
    let had = copied().len();
    screen::COMES.lock().unwrap().push(smooth_core::capture::Pane { win: 7, at: chat.at, small: true });
    begin_tool(&mut a, 0, Tool::Shot);
    on(&mut a, chat.at.x + chat.at.w / 2, chat.at.y + chat.at.h / 2);
    until(&mut a, "it is copied", |_| copied().len() > had);
    assert_eq!((newest().0.w as i32, newest().0.h as i32), (chat.at.w, chat.at.h));
    let came = newest().0.bgra.as_chunks::<4>().0.iter().filter(|q| q[..3] == [0x78, 0x2a, 0x1a]).count() as i32;
    assert!(came < chat.at.w * chat.at.h / 4, "what came up is on it");
    lands(&mut a);
    a.run_for(300);
    // Clicked before its program has answered, by the mouse and by the keys.
    for by_keys in [false, true] {
        let had = copied().len();
        begin_tool(&mut a, 0, Tool::Shot);
        screen::HANGS.store(200, Relaxed);
        if by_keys {
            a.before = page.win;
            a.focus = None;
            key(&mut a, VK_RETURN);
        } else {
            on(&mut a, page.at.x + 30, page.at.y + page.at.h / 2);
        }
        until(&mut a, "it is copied", |_| copied().len() > had);
        let p = newest().0;
        assert_eq!((p.w as i32, p.h as i32), (page.at.w, page.at.h));
        assert!(clean(&p), "another window is on it");
        lands(&mut a);
        a.run_for(300);
    }
    // Its program does not answer at all. What nothing covers can be taken all the same.
    screen::HANGS.store(-30, Relaxed);
    let had = copied().len();
    begin_tool(&mut a, 0, Tool::Shot);
    on(&mut a, page.at.x + 30, page.at.y + page.at.h / 2);
    until(&mut a, "it says so", |a| matches!(a.st.shoot.said, Some(Said::Trouble(..))));
    assert_eq!(copied().len(), had);
    until(&mut a, "that has been read", |a| a.st.guise.is_none() && a.work.is_empty());
    begin_tool(&mut a, 0, Tool::Shot);
    on(&mut a, chat.at.x + chat.at.w / 2, chat.at.y + chat.at.h / 2);
    until(&mut a, "it is copied", |_| copied().len() > had);
    screen::HANGS.store(0, Relaxed);
}

/// Locked, asleep, somebody else at the computer, or in another window: nothing lies over the screen, and nothing is lost.
#[test]
#[ignore = "needs a desktop"]
fn whoever_is_called_away_finds_their_marks_again() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    taken(&mut a);
    let input = a.screens[0].input;
    let had = copied().len();
    for (n, e) in [Ev::Locked(true), Ev::Visible(false), Ev::Away, Ev::Resumed, Ev::Active(input, false)].into_iter().enumerate() {
        println!("{n}");
        opened(&mut a);
        // One from before, one now, and one still in the hand.
        assert_eq!(a.st.shoot.undo, n > 0, "what was drawn before is lost");
        holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40 + 9 * n as i32), (FROM.0 + 330, FROM.1 + 80));
        win::push(e);
        a.run_for(30);
        assert!(a.work.windows().is_empty() && a.st.guise.is_none(), "it still lies there");
        win::push(Ev::Locked(false));
        win::push(Ev::Visible(true));
        until(&mut a, "all of it is given back", |a| a.work.is_empty());
        let t = last(&a);
        assert!(!t.away && t.waits && !t.counts, "{t:?}");
        assert_eq!(copied().len(), had, "something nobody has kept is copied");
    }
    // Another window of ours has lost the keyboard: that is not about this one.
    opened(&mut a);
    win::push(Ev::Active(input + 1, false));
    a.run_for(50);
    assert!(a.work.view().is_some());
    for _ in 0..5 {
        assert!(a.st.shoot.undo);
        press(&mut a, 0, Act::Shoot(Shooting::Undo));
    }
    assert!(!a.st.shoot.undo, "more than was drawn");
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    // It locks while the picture is still on its way there: that comes too late.
    let id = last(&a).id;
    presses(&mut a, id, Part::Picture, Button::Left);
    win::push(Ev::Locked(true));
    a.run_for(600);
    assert!(a.work.windows().is_empty() && a.st.guise.is_none() && a.work.is_empty());
    win::push(Ev::Locked(false));
    // While something is chosen there is nothing to keep.
    begin_tool(&mut a, 0, Tool::Shot);
    win::push(Ev::Away);
    until(&mut a, "all of it is given back", |a| a.work.is_empty() && a.st.guise.is_none());
}

/// What was read is said when it is copied, and not known any more after that. What did not work is said as it is.
#[test]
#[ignore = "needs a desktop"]
fn it_says_what_is_so() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    assert_eq!(a.st.toolbox.folder, "", "nobody has asked for the folder");
    let trouble = |a: &App| if let Some(Said::Trouble(t, _)) = &a.st.shoot.said { Some(*t) } else { None };
    let page = |a: &mut App| {
        begin_tool(a, 0, Tool::Read);
        drag(a, 0, (110, 365), (600, 470));
    };
    page(&mut a);
    until(&mut a, "it says so", |a| matches!(&a.st.shoot.said, Some(Said::Text(t)) if t.contains("km")));
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    a.run_for(50);
    assert_eq!(a.st.shoot.said, None);
    // Another program keeps the clipboard to itself: a text, a colour, and a text from the picture somebody draws on.
    let had = copied().len();
    clipboard::REFUSES.store(true, Relaxed);
    page(&mut a);
    until(&mut a, "it says so", |a| trouble(a) == Some("Ça n’a pas été copié"));
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    begin_tool(&mut a, 0, Tool::Shot);
    press(&mut a, 0, Act::Shoot(Shooting::Aim(Aim::Color)));
    drag(&mut a, 0, (30, 1290), (30, 1290));
    until(&mut a, "it says so", |a| trouble(a) == Some("Ça n’a pas été copié"));
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    assert_eq!(copied().len(), had);
    // A picture, with a place for it on the bar and without.
    for button in [true, false] {
        if !button {
            a.set(|c| c.bar.order.retain(|i| *i != smooth_core::config::Island::Toolbox));
            a.run_for(400);
        }
        a.begin_shot(Aim::Area, 1);
        until(&mut a, "the screen stands still", |a| a.work.windows().len() == 1);
        // Not as large as the others here, or it would be the same entry of the list.
        drag(&mut a, 0, FROM, (TO.0 - 50, TO.1));
        until(&mut a, "it says so", |a| {
            assert!(!a.float_tells(), "it says that it is copied");
            trouble(a) == Some("Ça n’a pas été copié")
        });
        until(&mut a, "that has been read", |a| a.st.guise.is_none());
        assert!(!a.float_tells());
    }
    a.set(|c| c.bar.order.push(smooth_core::config::Island::Toolbox));
    a.run_for(400);
    clipboard::REFUSES.store(false, Relaxed);
    // Windows has nothing to read with.
    ocr::BLIND.store(true, Relaxed);
    page(&mut a);
    until(&mut a, "it says so", |a| trouble(a) == Some("Windows ne sait pas encore lire"));
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    ocr::BLIND.store(false, Relaxed);
    // Beside the button, and whoever draws goes on.
    taken(&mut a);
    opened(&mut a);
    press(&mut a, 0, Act::Shoot(Shooting::Copy));
    let tip = |a: &App| if let Some(crate::state::What::Tip(t)) = a.shown.tip.as_ref().map(|p| &p.what) { Some(t.clone()) } else { None };
    until(&mut a, "it says so", |a| tip(a).is_some_and(|t| t.starts_with("Texte copié")));
    assert!(matches!(a.st.guise, Some((_, Guise::Edit))));
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    // The page that shows the folder.
    a.open(crate::state::What::Settings(crate::state::Page::Bar), None, None);
    until(&mut a, "the folder is there", |a| a.st.toolbox.folder.ends_with("Mes captures"));
    a.set(|c| c.tools.folder.clear());
    until(&mut a, "the usual one", |a| a.st.toolbox.folder.ends_with("Screenshots"));
    assert!(!Path::new(&a.st.toolbox.folder).exists(), "it is made without anything to put into it");
}

/// The clipboard is slow, and its text is copied twice before something on it is covered.
#[test]
#[ignore = "needs a desktop"]
fn no_text_is_left_on_its_way() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let texts = || copied().iter().filter(|k| matches!(k, Kept::Text(_))).count();
    taken(&mut a);
    opened(&mut a);
    // Both have been read, and wait for the clipboard.
    clipboard::SLOW.store(2500, Relaxed);
    for n in [1, 2] {
        press(&mut a, 0, Act::Shoot(Shooting::Copy));
        until(&mut a, "it has been read", |a| a.texts_copied() == n);
    }
    holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
    a.run_for(3000);
    assert_eq!(texts(), 0, "what is covered can be pasted");
    clipboard::SLOW.store(0, Relaxed);
}

/// Marks that nobody has kept: they wait on the picture, and once that is closed with its entry of the list.
#[test]
#[ignore = "needs a desktop"]
fn a_draft_is_found_in_the_list() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    let old = taken(&mut a).unwrap();
    opened(&mut a);
    holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
    win::push(Ev::Away);
    a.run_for(100);
    until(&mut a, "it is given back", |a| a.work.is_empty());
    lands(&mut a);
    let f = last(&a);
    assert!(f.waits && !f.counts, "{f:?}");
    presses(&mut a, f.id, Part::Close, Button::Left);
    assert!(a.floating().is_empty() && a.st.shoot.drafts.len() == 1 && a.st.shoot.drafts[0].0 == old);
    a.shoot(Shooting::Resume(a.st.shoot.drafts[0].1), 1);
    until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
    assert!(a.st.shoot.undo && a.st.shoot.drafts.is_empty(), "what was drawn is lost");
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    until(&mut a, "the original is gone", |a| !there(&old) && !shots(a).contains(&old));
    lands(&mut a);
}
/// What did not work is said also when the picture is closed before that is known, and what it takes to try again is there.
#[test]
#[ignore = "needs a desktop"]
fn an_original_that_stays_is_told_after_the_picture_is_sent_away() {
    use std::os::windows::fs::OpenOptionsExt;
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = one(|_| {});
    taken(&mut a);
    let id = last(&a).id;
    presses(&mut a, id, Part::Pin, Button::Left);
    presses(&mut a, id, Part::Save, Button::Left);
    until(&mut a, "it is saved", |a| files(&dir).len() == 1 && last(a).saved);
    a.run_for(300);
    let holds_it = std::fs::OpenOptions::new().read(true).share_mode(0).open(&files(&dir)[0]).unwrap();
    opened(&mut a);
    holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
    key(&mut a, VK_RETURN);
    until(&mut a, "it is back", |a| a.floating().iter().any(|f| !f.away) && a.work.windows().is_empty());
    presses(&mut a, id, Part::Close, Button::Left);
    assert!(a.floating().is_empty());
    until(&mut a, "it says so", |a| matches!(a.st.shoot.said, Some(Said::Trouble("L’original est encore dans le dossier", _))));
    lands(&mut a);
    assert!(!last(&a).counts, "it leaves by itself, and nobody can try it again");
    drop(holds_it);
    until(&mut a, "that has been read", |a| a.st.guise.is_none());
    opened(&mut a);
    key(&mut a, VK_RETURN);
    lands(&mut a);
    a.run_for(300);
    // It goes like any other that is saved, and what is in the folder has the cover.
    assert_eq!(files(&dir).len(), 1);
    let covered = newest().0;
    assert!(smooth_platform::image::decode(&std::fs::read(&files(&dir)[0]).unwrap(), 0).unwrap().bgra == covered.bgra);
    off(&mut a);
    until(&mut a, "it goes", |a| a.floating().is_empty());
}

fn waits_there(a: &mut App) {
    until(a, "it is given back", |a| a.work.is_empty() && a.work.windows().is_empty());
    let t = last(a);
    assert!(!t.away && t.waits, "{t:?}");
    assert!(matches!(a.st.shoot.said, Some(Said::Trouble(t, _)) if t == "L’image n’a pas pu s’afficher"), "{:?}", a.st.shoot.said);
    until(a, "that has been read", |a| a.st.guise.is_none());
}
/// What was drawn does not get to the screen, once or not at all.
#[test]
#[ignore = "needs a desktop"]
fn nothing_is_kept_that_was_not_shown() {
    use smooth_compose::{tally, FAILS};
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let pixels = || tally::sums()[tally::What::Pixels as usize];
    taken(&mut a);
    let first = newest().0;
    let all = first.w as u64 * first.h as u64;
    opened(&mut a);
    a.run_for(100);
    // Once: then all of it goes there, and not only what is new by then.
    FAILS.store(true, Relaxed);
    holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 130, FROM.1 + 80));
    a.run_for(100);
    assert!(!a.shows_all());
    let had = pixels();
    FAILS.store(false, Relaxed);
    until(&mut a, "it is tried again", |a| a.shows_all());
    assert!(pixels() - had >= all, "only {} of {all} pixels", pixels() - had);
    // Not at all: nothing is copied by any way, and what was drawn is not lost.
    for way in 0..3 {
        FAILS.store(true, Relaxed);
        let had = copied().len();
        if way > 0 {
            holds(&mut a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40 + 9 * way), (FROM.0 + 330, FROM.1 + 140));
        } else {
            // Something has to be new.
            win::push(Ev::Move(sheet(&a), a.screens[0].m.x + FROM.0 + 200 + shift(&a).0, a.screens[0].m.y + FROM.1 + 100 + shift(&a).1));
            a.run_for(40);
        }
        match way {
            0 => key(&mut a, VK_RETURN),
            1 => press(&mut a, 0, Act::Shoot(Shooting::Copy)),
            _ => {}
        }
        waits_there(&mut a);
        assert_eq!(copied().len(), had, "it is copied though nobody has seen it");
        FAILS.store(false, Relaxed);
        opened(&mut a);
        assert!(a.shows_all() && a.st.shoot.undo);
    }
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    assert_ne!(newest().0.bgra, first.bgra);
    lands(&mut a);
}

#[test]
#[ignore = "needs a desktop"]
fn words_that_could_not_be_painted_are_not_lost() {
    use crate::shoot::MUTE;
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    let first = newest().0;
    opened(&mut a);
    let writes = |a: &mut App, y: i32| {
        press(a, 0, Act::Shoot(Shooting::Pen(Pen::Text)));
        draws(a, (FROM.0 + 60, FROM.1 + y), (FROM.0 + 60, FROM.1 + y));
        editor::types(a, "beurre");
    };
    MUTE.store(true, Relaxed);
    writes(&mut a, 40);
    assert!(!a.shows_all());
    MUTE.store(false, Relaxed);
    until(&mut a, "they are painted after all", |a| a.shows_all());
    key(&mut a, VK_ESCAPE);
    // For too long.
    MUTE.store(true, Relaxed);
    writes(&mut a, 120);
    let had = copied().len();
    key(&mut a, VK_ESCAPE);
    key(&mut a, VK_RETURN);
    waits_there(&mut a);
    assert_eq!(copied().len(), had, "it is copied without them");
    MUTE.store(false, Relaxed);
    opened(&mut a);
    assert!(a.shows_all());
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    let (p, row) = (newest().0, first.w as usize * 4);
    for y in [40, 120] {
        assert!((y - 10..y + 10).any(|y| first.bgra[y * row..][..row] != p.bgra[y * row..][..row]), "the words at {y} are missing");
    }
    lands(&mut a);
}

/// The program that has it answers only when somebody writes something else already.
#[test]
#[ignore = "needs a desktop"]
fn a_late_paste_is_for_the_caption_it_was_meant_for() {
    use crate::state::Field;
    let Some(_) = folder() else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    opened(&mut a);
    let begins = |a: &mut App, y: i32| {
        press(a, 0, Act::Shoot(Shooting::Pen(Pen::Text)));
        draws(a, (FROM.0 + 60, FROM.1 + y), (FROM.0 + 60, FROM.1 + y));
        assert!(a.writes());
    };
    let late = |ms| {
        move |_| {
            std::thread::sleep(Duration::from_millis(ms));
            Some("tard".to_string())
        }
    };
    begins(&mut a, 40);
    a.paste_with(Field::Caption, late(300));
    a.run_for(500);
    assert_eq!(a.st.draft(Field::Caption), "tard");
    a.paste_with(Field::Caption, late(900));
    key(&mut a, VK_ESCAPE);
    begins(&mut a, 120);
    editor::types(&mut a, "b");
    a.run_for(1200);
    assert_eq!(a.st.draft(Field::Caption), "b");
    // More than there is room for.
    a.pasted(Field::Caption, Some("beurre\n".repeat(5000)));
    a.run_for(100);
    assert!(a.shows_all());
    assert_eq!(a.st.draft(Field::Caption), "b");
}
