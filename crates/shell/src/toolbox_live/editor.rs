// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Words on a picture, things that are taken again, and how fast all of it follows the hand.
use super::safe::{draws, lands, last, newest, one, opened, sheet, shift, taken, FROM, TO};
use super::*;
use crate::state::Field;
use smooth_core::edit::TextBox;
use smooth_core::sketch::{Desk, Pen};
use smooth_platform::ocr;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Win32::UI::WindowsAndMessaging::*;

fn pen(a: &mut App, p: Pen) {
    press(a, 0, Act::Shoot(Shooting::Pen(p)));
}
pub fn types(a: &mut App, s: &str) {
    for c in s.chars() {
        // As Windows tells of it: first the key, then what comes of it.
        win::push(Ev::Key(c.to_ascii_uppercase() as u16 & 0xff));
        win::push(Ev::Char(c));
    }
    a.run_for(20);
}
fn desk(a: &App) -> &Desk {
    a.work.desk().expect("nobody draws")
}
fn text(a: &App) -> String {
    let all = &desk(a).history.now.things;
    all.iter().filter_map(|t| t.words.as_ref()).map(|w| w.text.clone()).collect::<Vec<_>>().join("|")
}
fn tap(a: &mut App, x: i32, y: i32) {
    draws(a, (FROM.0 + x, FROM.1 + y), (FROM.0 + x, FROM.1 + y));
}

#[test]
#[ignore = "needs a desktop"]
fn words_are_written_on_a_picture() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    let first = newest().0;
    opened(&mut a);
    pen(&mut a, Pen::Text);
    // Nothing written is nothing at all.
    tap(&mut a, 40, 40);
    assert!(a.writes() && a.st.field == Some(Field::Caption));
    key(&mut a, VK_ESCAPE);
    assert!(!a.writes() && a.st.field.is_none() && !a.st.shoot.undo && a.work.view().is_some());
    // Every letter is only a letter, with an accent or without, and one from the panel of Windows, which comes in two halves elsewhere.
    tap(&mut a, 40, 40);
    types(&mut a, "zyvp où ça ? ïñß");
    win::push(Ev::Ime(win::Ime::Preedit("´".into(), 1)));
    a.run_for(20);
    assert_eq!(desk(&a).selected().map(|t| t.words.as_ref().unwrap().text.clone()).as_deref(), Some("zyvp où ça ? ïñß´"), "what is on its way is seen");
    win::push(Ev::Ime(win::Ime::Commit("é🧈".into())));
    win::push(Ev::Ime(win::Ime::End));
    key(&mut a, VK_RETURN);
    types(&mut a, "deux");
    assert_eq!(a.st.shoot.pen, Pen::Text);
    // Another colour and size, and it goes on.
    press(&mut a, 0, Act::Shoot(Shooting::Ink(2)));
    press(&mut a, 0, Act::Shoot(Shooting::Size(2)));
    assert!(a.writes());
    types(&mut a, "x");
    key(&mut a, VK_BACK);
    types(&mut a, " ok");
    let whole = "zyvp où ça ? ïñßé🧈\ndeux ok";
    // The caret goes up and down with the lines, and a word is taken with Shift.
    key(&mut a, VK_HOME);
    key(&mut a, VK_UP);
    assert_eq!(a.st.drafts[&Field::Caption].caret, 0);
    key(&mut a, VK_END);
    assert_eq!(a.st.drafts[&Field::Caption].caret, whole.chars().position(|c| c == '\n').unwrap());
    // Somebody is called away in the middle of it.
    win::push(Ev::Locked(true));
    a.run_for(30);
    assert!(a.work.windows().is_empty() && a.st.field.is_none() && !a.st.drafts.contains_key(&Field::Caption));
    assert!(last(&a).waits);
    win::push(Ev::Locked(false));
    lands(&mut a);
    opened(&mut a);
    assert_eq!(text(&a), whole);
    let look = desk(&a).history.now.things[0].look;
    assert_eq!((look.ink, look.size), (2, 2));
    // A click takes it up again. Another beside it ends it, and begins nothing new.
    pen(&mut a, Pen::Text);
    tap(&mut a, 60, 40);
    assert!(a.writes() && a.st.drafts[&Field::Caption].text == whole);
    key(&mut a, VK_END);
    types(&mut a, "!");
    tap(&mut a, 420, 170);
    assert!(!a.writes() && desk(&a).selected().is_none());
    assert_eq!(text(&a), "zyvp où ça ? ïñßé🧈!\ndeux ok");
    press(&mut a, 0, Act::Shoot(Shooting::Undo));
    assert_eq!(text(&a), whole);
    // It is moved like all else.
    pen(&mut a, Pen::Take);
    tap(&mut a, 60, 40);
    let was = desk(&a).handles().unwrap().frame.unwrap();
    draws(&mut a, (FROM.0 + 60, FROM.1 + 40), (FROM.0 + 90, FROM.1 + 70));
    let now = desk(&a).handles().unwrap().frame.unwrap();
    assert!((now.x - was.x - 30.0).abs() < 1.1 && (now.y - was.y - 30.0).abs() < 1.1, "{was:?} {now:?}");
    // While it is being written it is on the picture that is kept, too.
    pen(&mut a, Pen::Text);
    tap(&mut a, 330, 16);
    types(&mut a, "fin");
    let had = copied().len();
    press(&mut a, 0, Act::Shoot(Shooting::Keep));
    until(&mut a, "it is copied", |_| copied().len() > had);
    let p = newest().0;
    let differ = |y: std::ops::Range<u32>| p.bgra.chunks(4).zip(first.bgra.chunks(4)).enumerate().filter(|(i, (a, b))| y.contains(&(*i as u32 / p.w)) && a != b).count();
    assert!((p.w, p.h) == (first.w, first.h) && differ(0..125) > 500 && differ(125..p.h) > 100);
    lands(&mut a);
    // And what is kept can be opened and written on once more.
    opened(&mut a);
    assert!(text(&a).ends_with("|fin") && a.st.shoot.undo, "{:?} {}", text(&a), a.st.shoot.undo);
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    assert!(a.st.drafts.get(&Field::Caption).is_none_or(TextBox::is_empty));
}

#[test]
#[ignore = "needs a desktop"]
fn what_was_drawn_is_taken_again() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    opened(&mut a);
    pen(&mut a, Pen::Ring);
    draws(&mut a, (FROM.0 + 60, FROM.1 + 50), (FROM.0 + 200, FROM.1 + 120));
    assert!(a.st.shoot.held);
    // The mouse lets go outside, or somebody else takes it: what it was at is there, and nothing else ends by that.
    win::push(Ev::Lost);
    a.run_for(20);
    assert!(a.st.shoot.held);
    press(&mut a, 0, Act::Shoot(Shooting::Ink(3)));
    assert_eq!(desk(&a).selected().unwrap().look.ink, 3);
    key(&mut a, VK_DELETE);
    assert!(desk(&a).history.now.is_empty() && !a.st.shoot.held);
    press(&mut a, 0, Act::Shoot(Shooting::Undo));
    press(&mut a, 0, Act::Shoot(Shooting::Undo));
    assert!(a.st.shoot.redo && a.st.shoot.undo);
    press(&mut a, 0, Act::Shoot(Shooting::Redo));
    assert_eq!(desk(&a).history.now.things[0].look.ink, 3);
    // Escape goes back step by step: what is in the hand, what is selected, and then all of it.
    pen(&mut a, Pen::Take);
    tap(&mut a, 60, 85);
    let (w, mut m, by) = (sheet(&a), a.screens[0].m.clone(), shift(&a));
    (m.x, m.y) = (m.x + by.0, m.y + by.1);
    win::push(Ev::Press(w, Button::Left, m.x + FROM.0 + 60, m.y + FROM.1 + 85));
    win::push(Ev::Move(w, m.x + FROM.0 + 160, m.y + FROM.1 + 85));
    a.run_for(30);
    let was = desk(&a).history.now.clone();
    key(&mut a, VK_ESCAPE);
    win::push(Ev::Release(w, Button::Left, m.x + FROM.0 + 160, m.y + FROM.1 + 85));
    a.run_for(30);
    assert!(a.st.shoot.held && desk(&a).history.now == was);
    key(&mut a, VK_ESCAPE);
    assert!(!a.st.shoot.held && a.work.view().is_some());
    // A line that is on its way to being straight is there when it is kept.
    pen(&mut a, Pen::Marker);
    draws(&mut a, (FROM.0 + 30, FROM.1 + 140), (FROM.0 + 300, FROM.1 + 142));
    let had = copied().len();
    key(&mut a, VK_RETURN);
    until(&mut a, "it is copied", |_| copied().len() > had);
    lands(&mut a);
    opened(&mut a);
    assert_eq!(desk(&a).history.now.things.len(), 2);
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
}

/// `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 cargo test --release -p smooth-shell how_fast_it_follows -- --ignored --nocapture`: a screen of
/// 3840 by 2160 at 200 %, and a mouse that tells where it is a thousand times a second.
#[test]
#[ignore = "needs a desktop; measures"]
fn how_fast_it_follows_the_hand() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let m = Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 3840, h: 2160, scale: 2.0, primary: true };
    let (mut a, _queue) = begin(vec![m.clone()], |c| c.tools.save = false);
    begin_tool(&mut a, 0, Tool::Shot);
    drag(&mut a, 0, (4, 4), (3836, 2040));
    lands(&mut a);
    opened(&mut a);
    a.run_for(1500);
    // `way`: from 0 to 1, in pixels of the screen.
    let trial = |a: &mut App, name: &str, p: Pen, secs: f32, way: &dyn Fn(f32) -> (f32, f32)| {
        pen(a, p);
        let w = sheet(a);
        let at = |u: f32| (m.x + way(u).0 as i32, m.y + way(u).1 as i32);
        win::push(Ev::Move(w, at(0.0).0, at(0.0).1));
        a.run_for(30);
        win::push(Ev::Press(w, Button::Left, at(0.0).0, at(0.0).1));
        a.turn();
        a.settle();
        crate::shoot::PACE.lock().unwrap().clear();
        let sums = smooth_compose::tally::sums();
        let (begun, mut told, mut busy, mut turns) = (Instant::now(), 0, Duration::ZERO, 0);
        while begun.elapsed().as_secs_f32() < secs {
            let ms = begun.elapsed().as_millis();
            if ms == told {
                std::hint::spin_loop();
            }
            let since = Instant::now();
            let news = ms > told;
            if news {
                told = ms;
                let p = at(ms as f32 / 1000.0 / secs);
                win::push(Ev::Move(w, p.0, p.1));
            }
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    win::dispatch(&m, &mut || {});
                }
            }
            let had = crate::shoot::PACE.lock().unwrap().len();
            a.turn();
            a.settle();
            if news || crate::shoot::PACE.lock().unwrap().len() > had {
                busy += since.elapsed();
                turns += 1;
            }
        }
        let p = at(1.0);
        win::push(Ev::Release(w, Button::Left, p.0, p.1));
        a.run_for(300);
        let sums = [smooth_compose::tally::What::Pixels as usize].map(|i| smooth_compose::tally::sums()[i] - sums[i]);
        let all = std::mem::take(&mut *crate::shoot::PACE.lock().unwrap());
        let of = |f: fn(&(f32, f32, f32, f32)) -> f32, q: f32| {
            let mut v: Vec<f32> = all.iter().map(f).collect();
            v.sort_by(f32::total_cmp);
            v[((v.len() - 1) as f32 * q) as usize]
        };
        let last = &all[all.len() * 9 / 10..];
        println!(
            "{name:<26}{:>5.0} pictures a second | from the pointer to the picture {:.2} ms, 99 of 100 within {:.2} | work for one {:.2} ms, 99 of 100 {:.2}, at its end {:.2} | {:.1} % of one core | {:.1} million pixels a second",
            all.len() as f32 / secs, of(|p| p.0, 0.5), of(|p| p.0, 0.99), of(|p| p.1, 0.5), of(|p| p.1, 0.99),
            last.iter().map(|p| p.1).sum::<f32>() / last.len() as f32, busy.as_secs_f32() / secs * 100.0, sums[0] as f32 / secs / 1e6
        );
        println!("{:<26} painted here {:.2} ms, 99 of 100 {:.2} | handed over {:.2} ms, 99 of 100 {:.2}", "", of(|p| p.2, 0.5), of(|p| p.2, 0.99), of(|p| p.3, 0.5), of(|p| p.3, 0.99));
        let _ = turns;
    };
    let round = |u: f32| (1900.0 + 1500.0 * (u * 40.0).cos() * (0.3 + u * 0.7), 1000.0 + 850.0 * (u * 37.0).sin() * (0.3 + u * 0.7));
    let long = std::env::var_os("TELL").is_none();
    let covers = std::env::var_os("COVERS").is_some();
    if long && !covers {
        trial(&mut a, "a pen, quickly", Pen::Free, 2.0, &|u| (400.0 + 2800.0 * u, 900.0 + 500.0 * (u * 25.0).sin()));
        trial(&mut a, "a pen, for half a minute", Pen::Free, 20.0, &round);
        trial(&mut a, "a highlighter over words", Pen::Marker, 3.0, &|u| (300.0 + 1500.0 * u, 760.0 + 3.0 * (u * 30.0).sin()));
        trial(&mut a, "a highlighter, for long", Pen::Marker, 8.0, &round);
    }
    if !covers {
        trial(&mut a, "an arrow", Pen::Arrow, 3.0, &|u| (500.0 + 2500.0 * u, 300.0 + 1500.0 * u));
        trial(&mut a, "a box", Pen::Box, 3.0, &|u| (500.0 + 1500.0 * u, 300.0 + 900.0 * u));
        trial(&mut a, "a ring", Pen::Ring, 3.0, &|u| (500.0 + 1500.0 * u, 300.0 + 900.0 * u));
    }
    trial(&mut a, "a blur of 800 by 200", Pen::Blur, 3.0, &|u| (300.0 + 800.0 * u, 700.0 + 200.0 * u));
    trial(&mut a, "a blur of 2000 by 1200", Pen::Blur, 3.0, &|u| (300.0 + 2000.0 * u, 700.0 + 1200.0 * u));
    // As large as that from the first moment on, and it is moved, and then made larger and smaller by its corner.
    trial(&mut a, "the same, moved", Pen::Take, 3.0, &|u| (1300.0 + 150.0 * (u * 20.0).sin(), 1300.0 + 120.0 * (u * 17.0).sin()));
    let ((view, zoom), Some(frame)) = (a.work.view().unwrap(), desk(&a).handles().and_then(|h| h.frame)) else { panic!("nothing is selected") };
    let to = (view.x + frame.right() * zoom, view.y + frame.bottom() * zoom);
    trial(&mut a, "the same, pulled", Pen::Take, 3.0, &|u| (to.0 - 200.0 * (u * 20.0).sin().abs(), to.1 - 150.0 * (u * 17.0).sin().abs()));
    // A highlighter lies along its upper edge, and takes its brightness from there.
    let (l, y) = (view.x + frame.x * zoom, view.y + frame.y * zoom - 14.0);
    trial(&mut a, "a highlighter beside it", Pen::Marker, 1.0, &|u| (l + 100.0 + 1700.0 * u, y));
    trial(&mut a, "and the cover, moved", Pen::Take, 3.0, &|u| (1300.0 + 60.0 * (u * 20.0).sin(), 1300.0 + 60.0 * (u * 17.0).sin()));
    // Now the hand rests, and nothing is done.
    static N: AtomicUsize = AtomicUsize::new(0);
    let sums = smooth_compose::tally::sums();
    crate::shoot::PACE.lock().unwrap().clear();
    a.run_for(2000);
    N.store(crate::shoot::PACE.lock().unwrap().len(), Relaxed);
    let new: Vec<u64> = smooth_compose::tally::sums().iter().zip(sums).map(|(a, b)| a - b).collect();
    println!("at rest for two seconds: {} pictures, {new:?}", N.load(Relaxed));
    assert!(N.load(Relaxed) == 0 && !a.beating);
    let begun = Instant::now();
    key(&mut a, VK_ESCAPE);
    key(&mut a, VK_RETURN);
    println!("kept after {:?} at the most", begun.elapsed());
    let _ = TO;
}

/// A text that is still being read belongs to the picture as it was. Whatever is done to that, it is not copied any more.
#[test]
#[ignore = "needs a desktop"]
fn a_text_goes_with_the_picture_it_was_read_from() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let texts = || copied().iter().filter(|k| matches!(k, Kept::Text(_))).count();
    taken(&mut a);
    opened(&mut a);
    pen(&mut a, Pen::Ring);
    draws(&mut a, (FROM.0 + 60, FROM.1 + 50), (FROM.0 + 200, FROM.1 + 120));
    ocr::SLOW.store(400, Relaxed);
    let by = |a: &mut App, from: (i32, i32), to: (i32, i32)| draws(a, (FROM.0 + from.0, FROM.1 + from.1), (FROM.0 + to.0, FROM.1 + to.1));
    let selects = |a: &mut App| {
        pen(a, Pen::Take);
        if desk(a).selected().is_none() {
            tap(a, 60, 85);
        }
        assert!(desk(a).selected().is_some());
    };
    type Does<'a> = (&'static str, &'a dyn Fn(&mut App));
    let all: [Does; 11] = [
        ("moved", &|a| by(a, (60, 85), (68, 85))),
        ("made larger", &|a| {
            let g = desk(a).handles().unwrap().points[0].0;
            by(a, (g.0.round() as i32, g.1.round() as i32), (g.0 as i32 - 12, g.1 as i32 - 9));
        }),
        ("another colour", &|a| press(a, 0, Act::Shoot(Shooting::Ink(3)))),
        ("another size", &|a| press(a, 0, Act::Shoot(Shooting::Size(2)))),
        ("taken back", &|a| press(a, 0, Act::Shoot(Shooting::Undo))),
        ("done again", &|a| press(a, 0, Act::Shoot(Shooting::Redo))),
        ("a letter", &|a| {
            pen(a, Pen::Text);
            tap(a, 300, 60);
            types(a, "x");
        }),
        ("only a part", &|a| {
            pen(a, Pen::Crop);
            by(a, (30, 30), (380, 160));
        }),
        ("all of it", &|a| press(a, 0, Act::Shoot(Shooting::Undo))),
        ("covered", &|a| {
            pen(a, Pen::Blur);
            by(a, (240, 90), (330, 140));
        }),
        ("gone", &|a| key(a, VK_DELETE)),
    ];
    for (what, does) in all {
        if !matches!(what, "gone" | "taken back" | "done again" | "all of it") {
            selects(&mut a);
        }
        press(&mut a, 0, Act::Shoot(Shooting::Copy));
        does(&mut a);
        a.run_for(650);
        assert_eq!(texts(), 0, "{what}: the text from before is copied");
    }
    // What is only looked at stays what it is.
    press(&mut a, 0, Act::Shoot(Shooting::Copy));
    pen(&mut a, Pen::Take);
    tap(&mut a, 60, 85);
    until(&mut a, "its text is copied", |_| texts() == 1);
    ocr::SLOW.store(0, Relaxed);
}

/// It is in the clipboard and in our own list, and stays there when the picture is kept, or closed while it is still being read.
#[test]
#[ignore = "needs a desktop"]
fn a_text_that_was_copied_stays_copied() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    let text = |k: Option<&Kept>| matches!(k, Some(Kept::Text(t)) if t.contains("km"));
    let listed = |a: &App| a.st.stash.items.iter().filter(|i| matches!(&i.kind, smooth_core::stash::StashKind::Text(t) if t.contains("km"))).count();
    let shots = |a: &App| a.st.stash.items.iter().filter(|i| i.shot()).count();
    for (slow, end) in [(0, VK_RETURN), (0, VK_ESCAPE), (400, VK_RETURN), (400, VK_ESCAPE)] {
        a.st.stash.items.clear();
        taken(&mut a);
        opened(&mut a);
        // With a mark that is there already.
        pen(&mut a, Pen::Ring);
        draws(&mut a, (FROM.0 + 60, FROM.1 + 50), (FROM.0 + 200, FROM.1 + 120));
        ocr::SLOW.store(slow, Relaxed);
        press(&mut a, 0, Act::Shoot(Shooting::Copy));
        if slow == 0 {
            until(&mut a, "its text is copied", |_| text(copied().last()));
            a.run_for(100);
            assert_eq!(listed(&a), 1, "it is not in the list");
        }
        while a.work.view().is_some() {
            key(&mut a, end);
        }
        super::safe::lands(&mut a);
        a.run_for(1000);
        assert!(text(copied().last()), "{slow} {end:?}: {:?}", copied().last().map(|k| matches!(k, Kept::Picture(..))));
        assert_eq!((listed(&a), shots(&a)), (1, 1), "{slow} {end:?}");
        until(&mut a, "that has been read", |a| a.st.guise.is_none());
        ocr::SLOW.store(0, Relaxed);
    }
    // Something is drawn after that: then the picture is what was wanted last.
    opened(&mut a);
    press(&mut a, 0, Act::Shoot(Shooting::Copy));
    a.run_for(600);
    pen(&mut a, Pen::Ring);
    draws(&mut a, (FROM.0 + 80, FROM.1 + 60), (FROM.0 + 220, FROM.1 + 130));
    key(&mut a, VK_RETURN);
    until(&mut a, "the picture is copied", |_| matches!(copied().last(), Some(Kept::Picture(..))));
}

/// The tools, and what can be seen of the picture, in pixels of the screen.
fn tools(a: &App, n: usize) -> smooth_core::Rect {
    crate::surface::px(a.screens[n].surface(Slot::Guise).expect("there are no tools").rect, a.screens[n].scale)
}
fn right_below(a: &App, n: usize, p: smooth_core::Rect) {
    let (t, k) = (tools(a, n), a.screens[n].scale);
    assert!((t.y - p.bottom() - crate::layout::BELOW * k).abs() <= 1.5 && (t.cx() - p.cx()).abs() <= 1.5, "{t:?} {p:?}");
}
/// They lie below the picture and go along with it. The bar is the bar all the time.
#[test]
#[ignore = "needs a desktop"]
fn the_tools_follow_the_picture() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    opened(&mut a);
    let whole = a.work.view().unwrap().0;
    right_below(&a, 0, whole);
    assert!(!a.screens[0].is_turned() && a.screens[0].surface(Slot::Bar(Island::Toolbox)).is_some());
    // Cut: the tools come up to what is left, and go back with it.
    pen(&mut a, Pen::Crop);
    let (w, h) = (whole.w as i32, whole.h as i32);
    draws(&mut a, (FROM.0 + w - 1, FROM.1 + h - 1), (FROM.0 + w / 2, FROM.1 + h / 2));
    a.run_for(60);
    right_below(&a, 0, whole);
    pen(&mut a, Pen::Take);
    a.run_for(60);
    let cut = tools(&a, 0);
    assert!(cut.y < whole.bottom() - h as f32 / 4.0, "{cut:?} {whole:?}");
    press(&mut a, 0, Act::Shoot(Shooting::Undo));
    a.run_for(60);
    right_below(&a, 0, whole);
    // What was copied is told below them.
    pen(&mut a, Pen::Ring);
    draws(&mut a, (FROM.0 + 60, FROM.1 + 50), (FROM.0 + 200, FROM.1 + 120));
    press(&mut a, 0, Act::Shoot(Shooting::Keep));
    lands(&mut a);
    a.run_for(600);
    assert!(a.screens[0].surface(Slot::Guise).is_none() && a.st.shoot.lies.is_none() && a.screens[0].leaving() == 0);
}
/// The bar can be used. Whatever opens from it puts the picture away first, with all that was drawn, and nothing else does.
#[test]
#[ignore = "needs a desktop"]
fn the_bar_takes_nothing_from_a_drawing() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (mut a, _queue) = one(|c| c.tools.save = false);
    taken(&mut a);
    let spot = |a: &App, is: &dyn Fn(&Act) -> bool| {
        let s = &a.screens[0];
        let all = s.bar.iter().flat_map(|b| b.1.page.order().into_iter().filter_map(|p| s.spot(Slot::Bar(b.0), p)).collect::<Vec<_>>());
        let r = all.into_iter().find(|x| is(&x.0.act)).expect("it is not in the bar").1;
        (s.input, s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
    };
    type Is<'a> = &'a dyn Fn(&Act) -> bool;
    let all: [(&str, Is); 3] =
        [("the toolbox", &|a| matches!(a, Act::Toolbox)), ("the calendar", &|a| matches!(a, Act::Toggle(crate::state::What::Home))), ("Start, with its key", &|a| matches!(a, Act::None))];
    for (n, (what, is)) in all.into_iter().enumerate() {
        opened(&mut a);
        pen(&mut a, Pen::Text);
        tap(&mut a, 40, 40 + 30 * n as i32);
        types(&mut a, "beurre");
        // Between the widgets there is nothing, and a colour is only a colour.
        press(&mut a, 0, Act::Shoot(Shooting::Ink(2)));
        assert!(a.writes(), "{what}");
        types(&mut a, " doux");
        if n == 2 {
            a.open(crate::state::What::Start, None, None);
            a.run_for(30);
        } else {
            let at = spot(&a, is);
            click(&mut a, at);
        }
        assert!(a.st.guise.is_none() && a.work.desk().is_none() && !a.writes(), "{what}");
        assert!(a.st.toolbox.open.is_some() || a.shown.panel.is_some(), "{what} did not open");
        a.fold_tools(false);
        a.close(false);
        lands(&mut a);
        assert!(last(&a).waits, "{what}");
        opened(&mut a);
        assert_eq!(text(&a).matches("beurre doux").count(), n + 1, "{what}");
        press(&mut a, 0, Act::Shoot(Shooting::Keep));
        lands(&mut a);
    }
    // A menu is only a menu.
    opened(&mut a);
    let (h, x, y) = spot(&a, &|a| matches!(a, Act::Toolbox));
    win::push(Ev::Move(h, x, y));
    win::push(Ev::Press(h, Button::Right, x, y));
    win::push(Ev::Release(h, Button::Right, x, y));
    a.run_for(200);
    assert!(a.shown.menu.is_some() && a.work.desk().is_some());
    key(&mut a, VK_ESCAPE);
    assert!(a.shown.menu.is_none() && a.work.desk().is_some());
    key(&mut a, VK_ESCAPE);
    assert!(a.work.desk().is_none());
}
