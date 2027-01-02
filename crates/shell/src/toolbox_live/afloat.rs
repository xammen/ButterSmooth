// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A picture that floats, carried over screens nobody sees.
use super::safe::{covers, folder, holds, lands, last, middle, newest, opened, presses, shots, taken, there, FROM};
use super::*;
use crate::jobs::Msg;
use crate::shoot::{Part, Seen, BREAKS, FIELD, GIVEN, LATE};
use smooth_compose::tally;
use smooth_core::capture::Area;
use smooth_platform::{clipboard, giving};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Three screens, and pictures that are listed.
fn all(set: impl FnOnce(&mut Config)) -> (App, impl Sized) {
    begin(three(), |c| {
        c.tools.folder = folder().unwrap().to_string_lossy().into_owned();
        c.feeds.clipboard = true;
        set(c);
    })
}
fn one(a: &App) -> Seen {
    a.floating()[0].clone()
}
/// The hand goes there in small steps, and what it holds stays with it on the way.
pub fn goes(a: &mut App, from: (i32, i32), to: (i32, i32), steps: i32) {
    for i in 1..=steps {
        win::push(Ev::Move(0, from.0 + (to.0 - from.0) * i / steps, from.1 + (to.1 - from.1) * i / steps));
        a.run_for(4);
    }
}
/// The newest one, out of its corner and up to there. It is still in the hand.
pub fn pulled(a: &mut App, to: (i32, i32)) -> u64 {
    let s = last(a);
    let (h, (x, y)) = (s.input, middle(&s));
    win::push(Ev::Move(h, x, y));
    a.run_for(20);
    win::push(Ev::Press(h, Button::Left, x, y));
    for i in 1..=20 {
        win::push(Ev::Move(h, x + (to.0 - x) * i / 20, y + (to.1 - y) * i / 20));
        a.run_for(4);
    }
    s.id
}
/// It rests in the hand before that, so it is not thrown.
pub fn put(a: &mut App, at: (i32, i32)) {
    a.run_for(120);
    win::push(Ev::Release(0, Button::Left, at.0, at.1));
    a.run_for(20);
}
pub fn rests(a: &mut App) {
    // The pointer is somewhere else.
    for f in a.floating() {
        if f.over.is_some() {
            win::push(Ev::Leave(f.input));
        }
    }
    let sharp = |f: &Seen| f.away || f.shown == (f.there.w as u32, f.there.h as u32);
    until(a, "it rests", |a| a.floats_are_still() && a.floating().iter().all(sharp) && !a.waiting(Tick::Float) && !a.waiting(Tick::FloatKey));
}
fn put_there(a: &mut App, at: (i32, i32)) -> u64 {
    let id = pulled(a, at);
    put(a, at);
    rests(a);
    id
}
fn on(m: &Monitor, x: f32, y: f32) -> (i32, i32) {
    (m.x + (m.w as f32 * x) as i32, m.y + (m.h as f32 * y) as i32)
}
fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

#[test]
#[ignore = "needs a desktop"]
fn it_is_carried_over_the_screens() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let mut at = on(&m[0], 0.5, 0.5);
    pulled(&mut a, at);
    assert_eq!(a.floating().len(), 1);
    assert_eq!(a.float_views().len(), 3, "it is not ready for all screens");
    a.run_for(400);
    let held = |s: &Seen, at: (i32, i32)| ((at.0 as f32 - s.now.x) / s.now.w, (at.1 as f32 - s.now.y) / s.now.h);
    let spot = held(&one(&a), at);
    let mut worst = 0f32;
    // From the first to the second and over to the third, whose units have other sizes.
    for to in [on(&m[1], 0.5, 0.4), on(&m[0], 0.4, 0.6), on(&m[2], 0.5, 0.5)] {
        let mut was = one(&a);
        for i in 1..=60 {
            let p = (at.0 + (to.0 - at.0) * i / 60, at.1 + (to.1 - at.1) * i / 60);
            // Handed over directly: a queue may not have come to it yet when it is looked at.
            a.over_float(&Ev::Move(0, p.0, p.1));
            let s = one(&a);
            a.run_for(2);
            let h = held(&s, p);
            // The hand is on the same point of it, and it grows from the size it has and never at once.
            assert!(near(h.0, spot.0, 0.02) && near(h.1, spot.1, 0.03), "{h:?} and not {spot:?}");
            assert!(s.on.len() == 3, "it is missing on a screen");
            worst = worst.max((s.now.w / was.now.w - 1.0).abs());
            assert!(m.iter().find(|m| Area::new(m.x, m.y, m.w, m.h).contains(p.0, p.1)).is_none_or(|m| m.id == s.screen));
            was = s;
        }
        at = to;
        a.run_for(400);
        let s = one(&a);
        assert!(near(s.now.w, s.wide * s.k, 2.0), "as many units wide as anywhere");
    }
    println!("grows {:.1} % between two moves at most", worst * 100.0);
    assert!(worst < 0.2, "it jumps");
    put(&mut a, at);
    rests(&mut a);
    let s = one(&a);
    assert_eq!((s.screen, &s.on[..], s.k), (3, &[3][..], a.screen(3).unwrap().scale));
    assert_eq!(a.float_views().len(), 1);
    assert_eq!((s.there.w as u32, s.there.h as u32), s.shown, "not sharp");
    assert!([s.there.x, s.there.y, s.there.w, s.there.h].iter().all(|v| v.fract() == 0.0), "between the pixels");
    assert!(!s.whole);
    // Over the edge between two of them it is seen on both, and nothing of it is missing.
    let id = s.id;
    let edge = (m[1].x, m[1].y + 500);
    let from = middle(&s);
    win::push(Ev::Move(s.input, from.0, from.1));
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    goes(&mut a, from, edge, 40);
    put(&mut a, edge);
    rests(&mut a);
    let mut on = one(&a).on;
    on.sort();
    assert_eq!((on, one(&a).id), (vec![1, 2], id));
}

#[test]
#[ignore = "needs a desktop"]
fn it_never_leaves_the_screens() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let inside = |a: &App| {
        let s = one(a);
        let (x, y) = middle(&s);
        assert!(m.iter().any(|m| Area::new(m.x, m.y, m.w, m.h).contains(x, y)), "{s:?}");
        s
    };
    taken(&mut a);
    let mut at = on(&m[0], 0.5, 0.5);
    pulled(&mut a, at);
    // Thrown: it goes on by itself, slower and slower, and stays.
    goes(&mut a, at, (at.0 - 300, at.1), 12);
    at.0 -= 300;
    win::push(Ev::Release(0, Button::Left, at.0, at.1));
    a.run_for(4);
    let first = one(&a);
    assert!(first.there.x < first.now.x - 30.0, "it is not thrown");
    rests(&mut a);
    inside(&a);
    // Over each edge there is, and as hard as can be. A last one far below.
    for to in [on(&m[1], 1.0, 0.5), on(&m[2], 0.0, 0.2), on(&m[0], 0.5, 1.0), on(&m[1], 0.5, 1.0), on(&m[2], 0.5, 0.0), (m[1].x + 900, m[1].y + 3000)] {
        let s = one(&a);
        let from = middle(&s);
        win::push(Ev::Move(s.input, from.0, from.1));
        win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
        goes(&mut a, from, to, 10);
        win::push(Ev::Release(0, Button::Left, to.0, to.1));
        a.run_for(20);
        rests(&mut a);
        let s = inside(&a);
        // Nor does it lie under what the bar shows.
        let b = a.screen(s.screen).unwrap();
        for i in Island::ALL.iter().filter(|i| b.shows(**i)) {
            if let Some(r) = b.island(*i) {
                let r = smooth_core::rect(b.m.x as f32 + r.x * b.scale, b.m.y as f32 + r.y * b.scale, r.w * b.scale, r.h * b.scale);
                assert!(r.x >= s.there.right() || r.right() <= s.there.x || r.y >= s.there.bottom() || r.bottom() <= s.there.y, "under {i:?}");
            }
        }
    }
    // Larger and smaller with the wheel, around the pointer, and within limits.
    let s = one(&a);
    let p = (s.there.x + s.there.w * 0.25, s.there.y + s.there.h * 0.5);
    win::push(Ev::Move(s.input, p.0 as i32, p.1 as i32));
    win::push(Ev::Wheel(s.input, -240, p.0 as i32, p.1 as i32));
    a.run_for(20);
    rests(&mut a);
    let t = one(&a);
    assert!(t.there.w < s.there.w && near((p.0 - t.there.x) / t.there.w, 0.25, 0.01) && t.shown.0 == t.there.w as u32, "{s:?} {t:?}");
    for d in [12000, -12000] {
        win::push(Ev::Wheel(s.input, d, p.0 as i32, p.1 as i32));
        a.run_for(400);
        let t = one(&a);
        assert!(t.there.w >= 95.0 * t.k && t.there.w <= 0.89 * m[1].w as f32, "{t:?}");
    }
    rests(&mut a);
}

#[test]
#[ignore = "needs a desktop"]
fn several_float_and_each_is_closed() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let mut ids = vec![];
    for n in 0..4 {
        taken(&mut a);
        ids.push(put_there(&mut a, on(&m[n % 3], 0.35 + 0.1 * n as f32, 0.5)));
    }
    assert_eq!(a.floating().iter().map(|f| f.id).collect::<Vec<_>>(), ids);
    // Whoever carries one somewhere wants it there: none of them goes by itself, and no timer waits for that.
    a.run_for(200);
    assert!(a.floating().iter().all(|f| f.pinned && !f.counts) && !a.waiting(Tick::Shot(crate::shoot::Due::Leaves)));
    presses(&mut a, ids[0], Part::Save, Button::Left);
    until(&mut a, "it is saved", |_| files(&dir).len() == 1);
    presses(&mut a, ids[1], Part::Picture, Button::Middle);
    presses(&mut a, ids[2], Part::Close, Button::Left);
    assert_eq!(a.floating().iter().map(|f| f.id).collect::<Vec<_>>(), [ids[0], ids[3]]);
    // Escape while one is carried: it is where it was.
    let s = one(&a);
    let from = middle(&s);
    win::push(Ev::Move(s.input, from.0, from.1));
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    goes(&mut a, from, on(&m[2], 0.5, 0.5), 20);
    assert_eq!(one(&a).screen, 3);
    key(&mut a, VK_ESCAPE);
    rests(&mut a);
    assert_eq!((one(&a).there, one(&a).screen), (s.there, s.screen));
    // And one that has just come out of its corner is there again, and goes by itself as before.
    taken(&mut a);
    let corner = last(&a).there;
    let new = pulled(&mut a, on(&m[0], 0.5, 0.5));
    assert!(last(&a).pinned);
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    rests(&mut a);
    let s = last(&a);
    assert!(s.there == corner && !s.pinned && s.counts, "{s:?}");
    for id in [ids[0], ids[3], new] {
        presses(&mut a, id, Part::Close, Button::Left);
    }
    rests(&mut a);
    assert!(a.floating().is_empty() && a.float_views().is_empty());
    assert_eq!((files(&dir).len(), shots(&a).len()), (1, 5), "closing one takes nothing away, and saves nothing");
}

/// All of them are closed.
fn presses_away(a: &mut App) {
    for f in a.floating() {
        presses(a, f.id, Part::Close, Button::Left);
    }
    rests(a);
}
/// One with marks on it that nobody has kept.
fn drawn_on(a: &mut App) {
    opened(a);
    holds(a, Pen::Blur, (FROM.0 + 30, FROM.1 + 40), (FROM.0 + 330, FROM.1 + 140));
    win::push(Ev::Away);
    a.run_for(100);
    until(a, "it is given back", |a| a.work.is_empty());
}
#[test]
#[ignore = "needs a desktop"]
fn marks_nobody_kept_are_not_lost() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    // Two of them: each waits with its entry of the list.
    let mut files = vec![];
    for s in &m[..2] {
        files.push(taken(&mut a).unwrap());
        drawn_on(&mut a);
        let id = put_there(&mut a, on(s, 0.5, 0.5));
        assert!(one(&a).waits);
        presses(&mut a, id, Part::Close, Button::Left);
        rests(&mut a);
    }
    assert_eq!(a.st.shoot.drafts.iter().map(|d| d.0.clone()).collect::<Vec<_>>(), files);
    // One of the entries is deleted. As long as that can be undone it waits, and then it goes.
    let entry = |a: &App, f: &str| a.st.stash.items.iter().find(|i| matches!(&i.kind, smooth_core::stash::StashKind::Image(p) if p == f)).unwrap().id;
    let e = entry(&a, &files[0]);
    a.delete(&[e]);
    a.run_for(50);
    a.undo_delete();
    a.run_for(50);
    assert_eq!(a.st.shoot.drafts.len(), 2, "undone, and what was drawn is lost");
    a.delete(&[e]);
    a.run_for(50);
    a.forget_deleted();
    a.run_for(200);
    assert_eq!(a.st.shoot.drafts.iter().map(|d| &d.0).collect::<Vec<_>>(), [&files[1]]);
    assert!(!there(&files[0]));
    // The other one is gone on with.
    let id = a.st.shoot.drafts[0].1;
    a.shoot(Shooting::Resume(id), 1);
    until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
    assert!(a.st.shoot.undo && a.st.shoot.drafts.is_empty());
    key(&mut a, VK_ESCAPE);
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    // Without a list there is no other place for them, so it is not closed.
    a.st.cfg.feeds.clipboard = false;
    for i in shots(&a) {
        let e = entry(&a, &i);
        a.delete(&[e]);
    }
    a.forget_deleted();
    presses_away(&mut a);
    taken(&mut a);
    drawn_on(&mut a);
    let id = put_there(&mut a, on(&m[1], 0.5, 0.5));
    presses(&mut a, id, Part::Close, Button::Left);
    a.run_for(50);
    assert_eq!(a.floating().len(), 1, "what was drawn is lost");
    assert!(matches!(a.st.shoot.said, Some(Said::Trouble("Pas encore fermée", _))), "{:?}", a.st.shoot.said);
}

#[test]
#[ignore = "needs a desktop"]
fn it_is_drawn_on_and_goes_back() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    for n in [1, 2] {
        taken(&mut a);
        let id = put_there(&mut a, on(&m[n], 0.5, 0.5));
        // Another one is in the corner meanwhile, and stays there.
        taken(&mut a);
        let other = last(&a);
        presses(&mut a, other.id, Part::Pin, Button::Left);
        a.run_for(100);
        for keeps in [true, false] {
            let s = a.floating().into_iter().find(|f| f.id == id).unwrap();
            let had = copied().len();
            presses(&mut a, id, Part::Picture, Button::Left);
            until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
            assert!(a.floating().iter().find(|f| f.id == id).unwrap().away);
            let at = a.work.windows().into_iter().find(|w| w.0 == m[n].id).expect("it is drawn on on its own screen").1;
            let (v, _) = a.work.view().unwrap();
            press(&mut a, n, Act::Shoot(Shooting::Pen(Pen::Blur)));
            let p = |x: f32, y: f32| (m[n].x + (v.x + x) as i32, m[n].y + (v.y + y) as i32);
            let (from, to) = (p(30.0, 40.0), p(300.0, 130.0));
            win::push(Ev::Press(at, Button::Left, from.0, from.1));
            win::push(Ev::Move(at, to.0, to.1));
            win::push(Ev::Release(at, Button::Left, to.0, to.1));
            a.run_for(50);
            assert!(a.st.shoot.undo);
            if keeps {
                key(&mut a, VK_RETURN);
                until(&mut a, "it is copied", |_| copied().len() > had);
            } else {
                key(&mut a, VK_ESCAPE);
                key(&mut a, VK_ESCAPE);
            }
            until(&mut a, "it is given back", |a| a.work.is_empty());
            rests(&mut a);
            let t = a.floating().into_iter().find(|f| f.id == id).unwrap();
            assert_eq!((t.there, t.away, t.waits, t.screen), (s.there, false, false, s.screen));
            assert_eq!(copied().len(), had + keeps as usize);
            assert_eq!(seen(&a, other.id).there, other.there);
        }
        // Called away: it is where it was, and what was drawn waits on it.
        presses(&mut a, id, Part::Picture, Button::Left);
        until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
        press(&mut a, n, Act::Shoot(Shooting::Pen(Pen::Free)));
        let at = a.work.windows().into_iter().find(|w| w.0 == m[n].id).unwrap().1;
        let (v, _) = a.work.view().unwrap();
        let (x, y) = (m[n].x + v.x as i32 + 40, m[n].y + v.y as i32 + 40);
        win::push(Ev::Press(at, Button::Left, x, y));
        win::push(Ev::Move(at, x + 60, y + 50));
        win::push(Ev::Release(at, Button::Left, x + 60, y + 50));
        a.run_for(50);
        win::push(Ev::Away);
        a.run_for(100);
        rests(&mut a);
        let t = a.floating().into_iter().find(|f| f.id == id).unwrap();
        assert!(t.waits && !t.away);
        presses(&mut a, id, Part::Close, Button::Left);
        presses(&mut a, other.id, Part::Close, Button::Left);
        rests(&mut a);
        assert_eq!(a.st.shoot.drafts.len(), n);
    }
}

#[test]
#[ignore = "needs a desktop"]
fn it_is_given_only_by_its_handle_and_to_a_field() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let id = put_there(&mut a, on(&m[0], 0.4, 0.4));
    let given = || GIVEN.with_borrow(|g| g.len());
    let field = Area::new(m[1].x + 200, m[1].y + 600, 700, 60);
    let on_it = (field.x + 300, field.y + 30);
    FIELD.set(Some(giving::Field { at: field, window: 1, point: (0, 0) }));
    // Carried there it only lies there.
    let s = one(&a);
    let from = middle(&s);
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    goes(&mut a, from, on_it, 20);
    put(&mut a, on_it);
    rests(&mut a);
    assert_eq!((given(), one(&a).screen), (0, 2));
    let s = one(&a);
    let had = copied().len();
    for (to, n) in [(on(&m[0], 0.5, 0.5), 0), (on_it, 1), (on(&m[2], 0.5, 0.5), 1)] {
        let (x, y) = middle(&s);
        win::push(Ev::Move(s.input, x, y));
        a.run_for(20);
        let h = a.float_part(id, Part::Give);
        win::push(Ev::Move(s.input, h.0, h.1));
        win::push(Ev::Press(s.input, Button::Left, h.0, h.1));
        goes(&mut a, h, to, 20);
        put(&mut a, to);
        assert_eq!(given(), n);
        rests(&mut a);
        assert_eq!((one(&a).there, a.floating().len()), (s.there, 1), "it has gone with it");
    }
    // Over the field, and then Escape.
    let h = a.float_part(id, Part::Give);
    win::push(Ev::Move(s.input, h.0, h.1));
    a.run_for(20);
    win::push(Ev::Press(s.input, Button::Left, h.0, h.1));
    goes(&mut a, h, on_it, 20);
    key(&mut a, VK_ESCAPE);
    rests(&mut a);
    assert_eq!((given(), copied().len()), (1, had));
    assert_eq!(GIVEN.with_borrow(|g| g[0].point), on_it);
}

/// Full screen, a game, and screens that come, go and change.
#[test]
#[ignore = "needs a desktop"]
fn it_keeps_out_of_the_way_and_on_the_screens() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let mut ids = vec![];
    for s in &m {
        taken(&mut a);
        ids.push(put_there(&mut a, on(s, 0.6, 0.6)));
    }
    let hwnd = |h: isize| windows::Win32::Foundation::HWND(h as _);
    let shown = |h: isize| unsafe { IsWindowVisible(hwnd(h)).as_bool() };
    let seen = |a: &App| -> Vec<(isize, bool, bool)> {
        let mut v: Vec<_> = a.floating().iter().map(|f| (f.screen, shown(f.input), a.float_views().iter().any(|v| v.0 == f.screen && shown(v.1)))).collect();
        v.sort();
        v
    };
    // They never have the keyboard, are in no list of windows, and clicks go through what they are seen in.
    for h in a.floating().iter().map(|f| f.input).chain(a.float_views().iter().map(|v| v.1)) {
        let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE) } as u32);
        assert!(ex.contains(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) && !ex.contains(WS_EX_APPWINDOW), "{ex:?}");
        assert!(!a.st.wins.iter().any(|w| w.hwnd == h));
        assert_ne!(unsafe { GetForegroundWindow() }, hwnd(h));
    }
    for v in a.float_views() {
        let ex = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(hwnd(v.1), GWL_EXSTYLE) } as u32);
        assert!(ex.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED), "{ex:?}");
    }
    // A film on one of them.
    until(&mut a, "it makes room for the film", |a| {
        // Every now and then the program looks for itself, and there is no film.
        a.covered = vec![2];
        a.floats_aside();
        seen(a) == [(1, true, true), (2, false, false), (3, true, true)]
    });
    a.covered = vec![];
    a.floats_aside();
    a.run_for(50);
    assert_eq!(seen(&a), [(1, true, true), (2, true, true), (3, true, true)]);
    // A game: at once.
    (a.game, a.covered) = (true, vec![1]);
    a.floats_aside();
    assert!(!seen(&a)[0].1 && !seen(&a)[0].2);
    (a.game, a.covered) = (false, vec![]);
    a.floats_aside();
    a.run_for(600);
    rests(&mut a);
    // One is pulled out, with one of them in the hand.
    let s = a.floating()[1].clone();
    let from = middle(&s);
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    goes(&mut a, from, (from.0 + 60, from.1), 10);
    a.pretend = vec![m[0].clone(), m[2].clone()];
    win::push(Ev::Display);
    a.run_for(600);
    rests(&mut a);
    let inside = |a: &App, all: &[Monitor]| {
        for s in a.floating() {
            let m = all.iter().find(|m| m.id == s.screen).expect("on no screen");
            let (x, y) = middle(&s);
            assert!(Area::new(m.x, m.y, m.w, m.h).contains(x, y), "{s:?}");
            assert!(s.on.contains(&m.id) && s.shown == (s.there.w as u32, s.there.h as u32) && s.k == a.screen(m.id).unwrap().scale, "{s:?}");
        }
        assert!(a.float_views().iter().all(|v| all.iter().any(|m| m.id == v.0) && shown(v.1)));
    };
    assert_eq!(a.floating().len(), 3);
    inside(&a, &[m[0].clone(), m[2].clone()]);
    // It is there again, another one has other units, and one is turned.
    let mut new = m.clone();
    (new[0].scale, new[2].w, new[2].h) = (2.0, 2560, 1440);
    a.pretend = new.clone();
    win::push(Ev::Display);
    a.run_for(600);
    rests(&mut a);
    inside(&a, &new);
    // The bar is made anew, and the graphics card is another one.
    let there: Vec<_> = a.floating().iter().map(|f| f.there).collect();
    a.start_over();
    a.run_for(300);
    rests(&mut a);
    let new_one = smooth_compose::gfx::Gfx::begin();
    until(&mut a, "there is another device", |_| new_one.is_ready());
    a.go_on_with(new_one);
    a.run_for(600);
    rests(&mut a);
    assert_eq!(a.floating().iter().map(|f| f.there).collect::<Vec<_>>(), there);
    inside(&a, &new);
    // And nothing is left on any screen at the end.
    let all: Vec<isize> = a.floating().iter().map(|f| f.input).chain(a.float_views().iter().map(|v| v.1)).collect();
    drop(a);
    assert!(all.iter().all(|h| unsafe { !IsWindow(Some(hwnd(*h))).as_bool() }));
}

#[test]
#[ignore = "needs a desktop"]
fn whoever_wants_less_motion_has_none() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    a.motion.reduced = true;
    let mut at = on(&m[0], 0.5, 0.5);
    pulled(&mut a, at);
    let s = one(&a);
    assert_eq!(s.now, s.there, "it grows");
    goes(&mut a, at, (at.0 + 400, at.1), 10);
    at.0 += 400;
    win::push(Ev::Release(0, Button::Left, at.0, at.1));
    a.run_for(5);
    let s = one(&a);
    assert!(s.now == s.there && s.there.contains(at.0 as f32, at.1 as f32), "it is thrown");
    rests(&mut a);
}

/// How long this program has used a processor.
fn worked() -> Duration {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut t = [FILETIME::default(); 4];
    let [a, b, k, u] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, k, u) }.unwrap();
    let of = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Duration::from_nanos(100 * (of(t[2]) + of(t[3])))
}
/// What it costs: nothing while they lie there, and little in the hand.
#[test]
#[ignore = "needs a desktop"]
fn what_they_cost() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|c| c.tools.save = false);
    let m = three();
    // All of a screen, which is as large as pictures get, and never the same twice.
    let mut many = 0;
    let mut takes = |a: &mut App| {
        many += 1;
        begin_tool(a, 0, Tool::Shot);
        drag(a, 0, (0, 0), (m[0].w - many, m[0].h - 1));
        lands(a);
        // What a test has in the place of the clipboard keeps them all.
        KEPT.lock().unwrap().clear();
    };
    let memory = |a: &mut App| {
        a.run_for(1600);
        a.gfx.trim();
        smooth_platform::report::memory() as f64 / 1048576.0
    };
    // Whatever is made once is there before anything is counted.
    takes(&mut a);
    let id = put_there(&mut a, on(&m[0], 0.5, 0.5));
    presses(&mut a, id, Part::Close, Button::Left);
    rests(&mut a);
    let none = memory(&mut a);
    let mut was = none;
    let quiet = |a: &mut App| {
        // The minute may change once.
        let all: Vec<_> = (0..3)
            .map(|_| {
                let (sums, cpu) = (tally::sums(), worked());
                a.run_for(1500);
                (tally::sums().iter().zip(sums).map(|(a, b)| a - b).sum::<u64>(), worked() - cpu)
            })
            .collect();
        *all.iter().min_by_key(|q| q.0).unwrap()
    };
    let base = quiet(&mut a);
    println!("none: {none:.1} MB, at rest {} paints and moves, {:?} of a processor in 1.5 s", base.0, base.1);
    for n in 1..=5 {
        takes(&mut a);
        put_there(&mut a, on(&m[n % 3], 0.3 + 0.08 * n as f32, 0.45));
        if n == 1 || n == 5 {
            let q = quiet(&mut a);
            let now = memory(&mut a);
            let px: f64 = a.floating().iter().map(|f| f.shown.0 as f64 * f.shown.1 as f64 * 4.0 / 1048576.0).sum();
            println!(
                "{n}: {now:.1} MB, {:.2} MB each ({px:.2} MB of pixels in all), at rest {} paints and moves, {:?} of a processor, timers {:?}",
                (now - none) / n as f64,
                q.0,
                q.1,
                a.timers.iter().map(|t| t.0).collect::<Vec<_>>()
            );
            assert_eq!(q.0, 0, "something goes on");
            assert!(!a.timers.iter().any(|t| matches!(t.0, Tick::Float | Tick::FloatKey | Tick::Shot(_))));
            was = now;
        }
    }
    let _ = was;
    // In the hand: a move for each picture of a screen with 360 of them in a second, over all three.
    let s = one(&a);
    let from = middle(&s);
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    a.run_for(60);
    let begun = Instant::now();
    a.over_float(&Ev::Move(0, from.0 + 8, from.1));
    println!("lifted in {:?}", begun.elapsed());
    let mut times = vec![];
    for i in 0..1440 {
        let t = i as f32 / 1440.0 * std::f32::consts::TAU * 2.0;
        let p = (from.0 + 8 + (2500.0 * t.sin()) as i32, from.1 + (300.0 * (t * 1.7).sin()) as i32);
        let begun = Instant::now();
        a.over_float(&Ev::Move(0, p.0, p.1));
        times.push(begun.elapsed().as_secs_f64() * 1000.0);
        a.run_for(1);
    }
    times.sort_by(f64::total_cmp);
    println!("a move takes {:.3} ms in the middle, {:.3} ms for 99 of 100, {:.3} ms at most, of 2.78", times[720], times[1425], times[1439]);
    put(&mut a, from);
    rests(&mut a);
    takes(&mut a);
    a.run_for(200);
    // A new one waits in its corner: with one timer, and nothing else goes on.
    rests(&mut a);
    let q = quiet(&mut a);
    println!("a new one: at rest {} paints and moves, {:?} of a processor, timers {:?}", q.0, q.1, a.timers.iter().map(|t| t.0).collect::<Vec<_>>());
    assert_eq!(q.0, 0, "something goes on");
    assert_eq!(a.timers.iter().filter(|t| matches!(t.0, Tick::Float | Tick::FloatKey | Tick::Shot(_))).count(), 1);
    for f in a.floating() {
        presses(&mut a, f.id, Part::Close, Button::Left);
    }
    rests(&mut a);
    let left = memory(&mut a);
    println!("all closed: {:+.1} MB", left - none);
    assert!(left - none < 12.0);
    // They come and go, and nothing gathers: one of them has 14 MB of pixels. The graphics device may be another one by then, and the
    // one before not gone yet.
    for _ in 0..6 {
        takes(&mut a);
        let id = put_there(&mut a, on(&m[1], 0.5, 0.5));
        presses(&mut a, id, Part::Close, Button::Left);
        rests(&mut a);
    }
    let then = memory(&mut a);
    println!("after six more: {:+.1} MB", then - left);
    assert!(then - left < 20.0);
}

fn seen(a: &App, id: u64) -> Seen {
    a.floating().into_iter().find(|f| f.id == id).unwrap()
}
/// It takes clicks where it is seen, all of it, and nowhere else.
fn agrees(a: &App, id: u64) {
    let (s, m) = (seen(a, id), three());
    let (all, sure) = (Area::around(s.there.inset(-80.0, -80.0)), s.there.inset(16.0, 16.0));
    for y in (all.y..all.bottom()).step_by(9) {
        for x in (all.x..all.right()).step_by(9) {
            let p = (x as f32, y as f32);
            let on = m.iter().any(|m| s.on.contains(&m.id) && Area::new(m.x, m.y, m.w, m.h).contains(x, y));
            let takes = crate::win::takes(s.input, (x, y));
            if sure.contains(p.0, p.1) {
                assert_eq!(takes, on, "at {x}, {y} of {s:?}");
            } else if !s.there.inset(-1.0, -1.0).contains(p.0, p.1) {
                assert!(!takes, "it catches a click at {x}, {y}, beside {s:?}");
            }
        }
    }
}
/// The button that gives it is in the hand.
fn gives(a: &mut App, id: u64) -> (i32, i32) {
    let s = seen(a, id);
    let (x, y) = middle(&s);
    win::push(Ev::Move(s.input, x, y));
    a.run_for(20);
    let h = a.float_part(id, Part::Give);
    win::push(Ev::Move(s.input, h.0, h.1));
    win::push(Ev::Press(s.input, Button::Left, h.0, h.1));
    a.run_for(20);
    h
}
/// A click, something on it is covered, and that is kept.
fn covers_it(a: &mut App, id: u64) {
    let had = copied().len();
    presses(a, id, Part::Picture, Button::Left);
    until(a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
    let (n, m) = three().into_iter().enumerate().find(|m| m.1.id == seen(a, id).screen).unwrap();
    let at = a.work.windows().into_iter().find(|w| w.0 == m.id).unwrap().1;
    let (v, _) = a.work.view().unwrap();
    press(a, n, Act::Shoot(Shooting::Pen(Pen::Blur)));
    let p = |x: f32, y: f32| (m.x + (v.x + x) as i32, m.y + (v.y + y) as i32);
    let (from, to) = (p(30.0, 40.0), p(300.0, 130.0));
    win::push(Ev::Press(at, Button::Left, from.0, from.1));
    win::push(Ev::Move(at, to.0, to.1));
    win::push(Ev::Release(at, Button::Left, to.0, to.1));
    a.run_for(50);
    key(a, VK_RETURN);
    until(a, "it is copied", |_| copied().len() > had);
    until(a, "it is given back", |a| a.work.is_empty());
}

#[test]
#[ignore = "needs a desktop"]
fn it_is_given_only_to_what_is_there_when_it_is_let_go() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let id = put_there(&mut a, on(&m[0], 0.4, 0.4));
    let field = |y: i32| giving::Field { at: Area::new(m[1].x + 200, m[1].y + y, 700, 60), window: 1, point: (0, 0) };
    let (one, two) = (field(300), field(600));
    let mid = |f: &giving::Field| (f.at.x + 300, f.at.y + 30);
    let (on_one, on_two, beside) = (mid(&one), mid(&two), on(&m[1], 0.7, 0.9));
    let given = || GIVEN.with_borrow(|g| g.iter().map(|f| f.point).collect::<Vec<_>>());
    let centre = middle(&seen(&a, id));
    LATE.set(true);
    let mut drag = 0;
    // Where it is let go, what is said about other places before and after that, and what is there.
    for (to, there, gets) in [(beside, None, false), (on_two, Some(two), true), (on_two, None, false), (on_one, Some(one), true)] {
        drag += 1;
        let had = given();
        let h = gives(&mut a, id);
        goes(&mut a, h, on_one, 5);
        a.float_answer(drag, on_one, Some(one));
        goes(&mut a, on_one, to, 5);
        // Of the last time, and only now.
        a.float_answer(drag - 1, to, Some(one));
        a.float_answer(drag - 1, to, Some(two));
        if to == on_one {
            // Known before it is let go.
            a.float_answer(drag, to, there);
        }
        win::push(Ev::Release(0, Button::Left, to.0, to.1));
        a.run_for(20);
        if to != on_one {
            a.float_answer(drag, on_one, Some(one));
            a.float_answer(drag - 1, to, Some(two));
            assert_eq!(given(), had, "it is given though nobody knows to what");
            assert!(!crate::win::takes(seen(&a, id).input, centre), "it is in the way of what is asked for");
            a.float_answer(drag, to, there);
        }
        a.run_for(20);
        assert_eq!(given().len(), had.len() + gets as usize, "let go at {to:?}");
        assert!(!gets || given().last() == Some(&to));
        rests(&mut a);
        agrees(&a, id);
    }
    // It was there before, left, and is back at the very same point.
    let had = given();
    let h = gives(&mut a, id);
    drag += 1;
    goes(&mut a, h, on_one, 5);
    a.float_answer(drag, on_one, Some(one));
    goes(&mut a, on_one, (on_one.0 + 9, on_one.1), 3);
    goes(&mut a, (on_one.0 + 9, on_one.1), on_one, 3);
    win::push(Ev::Release(0, Button::Left, on_one.0, on_one.1));
    a.run_for(20);
    a.float_answer(drag, on_one, None);
    rests(&mut a);
    assert_eq!(given(), had);
    // The answer comes in time, but the interface is held up and hears of it too late, before it looks at the clock.
    let had = given();
    let h = gives(&mut a, id);
    drag += 1;
    goes(&mut a, h, on_one, 5);
    win::push(Ev::Release(0, Button::Left, on_one.0, on_one.1));
    a.run_for(20);
    a.link.send(Msg::Then(Box::new(move |a: &mut App| a.float_answer(drag, on_one, Some(one)))));
    std::thread::sleep(Duration::from_millis(450));
    a.run_for(20);
    assert_eq!(given(), had, "it is given long after it was let go");
    rests(&mut a);
    // Nobody answers at all.
    let had = given();
    let h = gives(&mut a, id);
    goes(&mut a, h, on_one, 5);
    win::push(Ev::Release(0, Button::Left, on_one.0, on_one.1));
    rests(&mut a);
    a.float_answer(drag + 1, on_one, Some(one));
    a.run_for(20);
    assert_eq!(given(), had);
    agrees(&a, id);
}

#[test]
#[ignore = "needs a desktop"]
fn what_was_covered_is_gone_from_every_picture() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let is = |i: &smooth_core::stash::StashItem, f: &str| matches!(&i.kind, smooth_core::stash::StashKind::Image(p) if p == f);
    let gone = |a: &mut App, f: &str| {
        until(a, "the original goes", |_| !there(f));
        assert!(!a.st.stash.items.iter().any(|i| is(i, f)), "the original is still in the list");
        assert!(!a.st.deleted.iter().any(|r| r.has(|i| is(i, f))), "the original can be brought back");
    };
    // The one in the corner is covered last, first, or after its entry was deleted. Two were carried away.
    for case in 0..4 {
        let mut files = vec![taken(&mut a).unwrap()];
        let first = put_there(&mut a, on(&m[1], 0.4, 0.5));
        files.push(taken(&mut a).unwrap());
        let second = put_there(&mut a, on(&m[2], 0.5, 0.5));
        files.push(taken(&mut a).unwrap());
        let third = last(&a).id;
        if case == 2 {
            // It has been out, and is in its corner again.
            pulled(&mut a, on(&m[0], 0.5, 0.5));
            key(&mut a, VK_ESCAPE);
            lands(&mut a);
            rests(&mut a);
        }
        if case == 3 {
            let all: Vec<_> = files.iter().map(|f| a.st.stash.items.iter().find(|i| is(i, f)).unwrap().id).collect();
            a.delete(&all);
            a.run_for(50);
        }
        // Or it might go by itself meanwhile.
        presses(&mut a, third, Part::Pin, Button::Left);
        let mut order = vec![0, 1, 2];
        order.rotate_left(case % 3);
        for n in order {
            match n {
                0 => covers_it(&mut a, first),
                1 => covers_it(&mut a, second),
                _ => covers(&mut a),
            }
            gone(&mut a, &files[n]);
        }
        for f in &files {
            gone(&mut a, f);
        }
        for id in [first, second, third] {
            rests(&mut a);
            presses(&mut a, id, Part::Close, Button::Left);
        }
        rests(&mut a);
    }
}

#[test]
#[ignore = "needs a desktop"]
fn it_can_be_closed_though_its_handle_breaks() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let id = put_there(&mut a, on(&m[0], 0.5, 0.5));
    let left = |a: &App| a.float_views().iter().map(|v| v.3.Children().unwrap().Count().unwrap()).collect::<Vec<_>>();
    assert_eq!(left(&a), [1]);
    for n in 1..=5 {
        BREAKS.set(n);
        let h = gives(&mut a, id);
        let s = seen(&a, id);
        assert!(crate::win::takes(s.input, middle(&s)), "nobody can close it any more, as {n} failed");
        BREAKS.set(0);
        win::push(Ev::Release(s.input, Button::Left, h.0, h.1));
        a.run_for(20);
        rests(&mut a);
        agrees(&a, id);
        assert_eq!(left(&a), [1], "something of it is left");
    }
    presses(&mut a, id, Part::Close, Button::Left);
    rests(&mut a);
    assert!(a.floating().is_empty());
}

#[test]
#[ignore = "needs a desktop"]
fn what_was_begun_before_an_edit_is_not_shown_after_it() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let id = put_there(&mut a, on(&m[1], 0.5, 0.5));
    let first = newest().0;
    let to = seen(&a, id).shown;
    let (one, two, three) = (a.float_slowly(id, to), a.float_slowly(id, to), a.float_slowly(id, to));
    let old = |a: &mut App| a.float_pixels(id).is_some_and(|p| p.bgra == first.bgra);
    presses(&mut a, id, Part::Picture, Button::Left);
    until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
    // While it is drawn on.
    one(&mut a);
    assert!(!old(&mut a), "it is shown as it was before");
    key(&mut a, VK_ESCAPE);
    until(&mut a, "it is given back", |a| a.work.is_empty());
    rests(&mut a);
    covers_it(&mut a, id);
    two(&mut a);
    assert!(!old(&mut a), "what is covered is seen again");
    rests(&mut a);
    three(&mut a);
    assert!(!old(&mut a), "what is covered is seen again");
    rests(&mut a);
    // And copied it is covered as well.
    let had = copied().len();
    presses(&mut a, id, Part::Remove, Button::Left);
    until(&mut a, "it is copied", |_| copied().len() > had);
    assert_ne!(newest().0.bgra, first.bgra);
}

#[test]
#[ignore = "needs a desktop"]
fn it_takes_clicks_only_where_it_is_seen() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    // On the first, close to the edge of the second.
    let edge = m[1].x;
    let id = put_there(&mut a, on(&m[0], 0.5, 0.5));
    let s = seen(&a, id);
    let from = middle(&s);
    let to = (edge - (s.there.w / 2.0) as i32 - 60, from.1);
    win::push(Ev::Move(s.input, from.0, from.1));
    win::push(Ev::Press(s.input, Button::Left, from.0, from.1));
    goes(&mut a, from, to, 20);
    put(&mut a, to);
    rests(&mut a);
    assert_eq!(seen(&a, id).on, [1]);
    agrees(&a, id);
    // Smaller by the wheel while the button is down, and nothing else happens.
    let s = seen(&a, id);
    let p = middle(&s);
    win::push(Ev::Move(s.input, p.0, p.1));
    win::push(Ev::Press(s.input, Button::Left, p.0, p.1));
    win::push(Ev::Wheel(s.input, -360, p.0, p.1));
    a.run_for(300);
    win::push(Ev::Release(s.input, Button::Left, p.0, p.1));
    a.run_for(20);
    // With the pointer still on it.
    let was = (s.there.x as i32 + 4, p.1);
    assert!(seen(&a, id).there.x > s.there.x + 10.0 && !crate::win::takes(s.input, was), "it is as large as before for a click");
    win::push(Ev::Leave(s.input));
    a.run_for(20);
    assert!(seen(&a, id).there.w < s.there.w - 20.0);
    agrees(&a, id);
    rests(&mut a);
    agrees(&a, id);
    // Escape gives it its size back.
    let t = seen(&a, id);
    win::push(Ev::Move(t.input, p.0, p.1));
    win::push(Ev::Press(t.input, Button::Left, p.0, p.1));
    win::push(Ev::Wheel(t.input, 120, p.0, p.1));
    a.run_for(100);
    key(&mut a, VK_ESCAPE);
    rests(&mut a);
    assert_eq!(seen(&a, id).there, t.there);
    // Larger over the edge: by the wheel, and by its corner. It is seen there at once.
    win::push(Ev::Move(t.input, p.0, p.1));
    win::push(Ev::Wheel(t.input, 1080, p.0, p.1));
    win::push(Ev::Leave(t.input));
    a.run_for(20);
    let s = seen(&a, id);
    assert!(s.there.right() > edge as f32 + 60.0, "{s:?}");
    assert_eq!(s.on, [1, 2]);
    agrees(&a, id);
    rests(&mut a);
    agrees(&a, id);
    win::push(Ev::Move(s.input, p.0, p.1));
    win::push(Ev::Wheel(s.input, -1080, p.0, p.1));
    a.run_for(20);
    rests(&mut a);
    assert_eq!(seen(&a, id).on, [1]);
    let s = seen(&a, id);
    win::push(Ev::Move(s.input, p.0, p.1));
    a.run_for(20);
    let c = a.float_part(id, Part::Corner);
    // The window there cannot be made: then nothing invisible lies there, and it is tried again.
    BREAKS.set(1);
    win::push(Ev::Move(s.input, c.0, c.1));
    win::push(Ev::Press(s.input, Button::Left, c.0, c.1));
    goes(&mut a, c, (edge + 200, c.1), 20);
    win::push(Ev::Release(s.input, Button::Left, edge + 200, c.1));
    win::push(Ev::Leave(s.input));
    a.run_for(50);
    assert_eq!(seen(&a, id).on, [1]);
    agrees(&a, id);
    BREAKS.set(0);
    until(&mut a, "it is seen there", |a| seen(a, id).on == [1, 2]);
    rests(&mut a);
    agrees(&a, id);
    // And in the hand.
    let s = seen(&a, id);
    win::push(Ev::Move(s.input, p.0, p.1));
    a.run_for(20);
    let c = a.float_part(id, Part::Corner);
    win::push(Ev::Press(s.input, Button::Left, c.0, c.1));
    goes(&mut a, c, (edge - 100, c.1), 10);
    a.run_for(100);
    goes(&mut a, (edge - 100, c.1), (edge + 100, c.1), 10);
    assert_eq!(seen(&a, id).on, [1, 2]);
    win::push(Ev::Release(s.input, Button::Left, edge + 100, c.1));
    rests(&mut a);
    agrees(&a, id);
}

/// Back in its corner, covered there and out again it is another picture for whatever was begun before.
#[test]
#[ignore = "needs a desktop"]
fn nothing_from_before_a_cover_arrives_after_it() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let file = taken(&mut a).unwrap();
    let first = newest().0;
    let look = a.look_of(&file).unwrap();
    // Its pixels, begun while it was in the hand.
    let id = pulled(&mut a, on(&m[0], 0.5, 0.5));
    a.run_for(100);
    let s = seen(&a, id);
    let late = a.float_slowly(id, (s.there.w as u32, s.there.h as u32));
    key(&mut a, VK_ESCAPE);
    lands(&mut a);
    rests(&mut a);
    covers(&mut a);
    let covered = newest().0;
    assert!(covered.bgra != first.bgra && (covered.w, covered.h) == (first.w, first.h));
    assert!(!look.load(Relaxed), "a copy from the list still gets into the clipboard");
    assert_eq!(pulled(&mut a, on(&m[0], 0.5, 0.5)), id);
    late(&mut a);
    assert!(a.float_pixels(id).is_none_or(|p| p.bgra == covered.bgra), "what is covered is seen again");
    let at = on(&m[0], 0.5, 0.5);
    put(&mut a, at);
    rests(&mut a);
    // A copy that waits for the clipboard, while something more is covered.
    let had = copied().len();
    clipboard::SLOW.store(3500, Relaxed);
    presses(&mut a, id, Part::Picture, Button::Left);
    until(&mut a, "it lies there", |a| a.work.view().is_some() && !a.waiting(Tick::Shot(crate::shoot::Due::Homed)));
    holds(&mut a, Pen::Ring, (FROM.0 + 200, FROM.1 + 20), (FROM.0 + 300, FROM.1 + 90));
    key(&mut a, VK_RETURN);
    a.run_for(100);
    clipboard::SLOW.store(0, Relaxed);
    until(&mut a, "it is given back", |a| a.work.is_empty());
    let old = a.look_of(&shots(&a)[0]).unwrap();
    covers_it(&mut a, id);
    assert!(!old.load(Relaxed));
    a.run_for(4000);
    assert_eq!(copied().len(), had + 2);
    assert!(newest().0.bgra == a.float_kept(id).bgra && newest().0.bgra != covered.bgra, "the one from before has come after it");
    rests(&mut a);
}

#[test]
#[ignore = "needs a desktop"]
fn it_is_not_seen_before_it_shows_what_was_kept() {
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    taken(&mut a);
    let id = put_there(&mut a, on(&m[1], 0.5, 0.5));
    BREAKS.set(6);
    covers_it(&mut a, id);
    a.run_for(1500);
    let s = seen(&a, id);
    assert!(s.blank && !crate::win::takes(s.input, middle(&s)), "it is seen as it was before");
    BREAKS.set(0);
    until(&mut a, "it is seen again", |a| !seen(a, id).blank);
    rests(&mut a);
    agrees(&a, id);
}

/// One message that always brings the next.
#[test]
#[ignore = "needs a desktop"]
fn whoever_never_stops_talking_holds_up_nothing() {
    static TALKS: AtomicBool = AtomicBool::new(true);
    fn talk(a: &mut App) {
        if TALKS.load(Relaxed) {
            a.link.send(Msg::Then(Box::new(talk)));
        }
    }
    let Some(_) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    talk(&mut a);
    let begun = Instant::now();
    a.after(Tick::Float, 1);
    for _ in 0..3 {
        a.turn();
    }
    assert!(begun.elapsed() < Duration::from_secs(1) && !a.waiting(Tick::Float), "{:?}", begun.elapsed());
    // Nothing is lost, and all comes in its order.
    TALKS.store(false, Relaxed);
    let said = Arc::new(Mutex::new(vec![]));
    for n in 0..300 {
        let said = said.clone();
        a.link.send(Msg::Then(Box::new(move |_: &mut App| {
            said.lock().unwrap().push(n);
            std::thread::sleep(Duration::from_millis(1));
        })));
    }
    a.turn();
    assert!(said.lock().unwrap().len() < 300);
    a.run_for(2000);
    assert_eq!(*said.lock().unwrap(), (0..300).collect::<Vec<_>>());
}

/// Covered while it floats, it is covered in all that there is of it, and nothing without the cover is left.
#[test]
#[ignore = "needs a desktop"]
fn a_cover_on_a_floating_picture_is_everywhere() {
    let Some(dir) = folder() else { return };
    let (mut a, _queue) = all(|_| {});
    let m = three();
    let old = taken(&mut a).unwrap();
    let first = newest().0;
    let id = put_there(&mut a, on(&m[1], 0.5, 0.5));
    presses(&mut a, id, Part::Save, Button::Left);
    until(&mut a, "it is saved", |_| files(&dir).len() == 1);
    covers_it(&mut a, id);
    until(&mut a, "the original goes", |a| !there(&old) && !shots(a).contains(&old) && !shots(a).is_empty());
    rests(&mut a);
    let covered = newest().0;
    assert_eq!((covered.w, covered.h), (first.w, first.h));
    let other = |p: &smooth_platform::image::Pixels| p.bgra.as_chunks::<4>().0.iter().zip(first.bgra.as_chunks::<4>().0).filter(|(a, b)| a != b).count();
    assert!(other(&covered) > 2000 && other(&covered) < first.bgra.len() / 8, "{} pixels are other ones", other(&covered));
    // The copy is what they all have to be. The file, the entry of the list, and the float.
    let read = |b: Vec<u8>| smooth_platform::image::decode(&b, 0).unwrap().bgra;
    let saved = files(&dir);
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(read(std::fs::read(&saved[0]).unwrap()) == covered.bgra, "the file");
    let listed = shots(&a);
    assert_eq!(listed.len(), 1);
    assert!(read(crate::pictures::ours().read(&listed[0]).unwrap()) == covered.bgra, "the list");
    assert!(a.float_kept(id).bgra == covered.bgra, "the float");
    assert!(copied().iter().rev().take(1).all(|k| matches!(k, Kept::Picture(_, true))));
    // What it is seen as is made from the same, also when it gets another size.
    let s = seen(&a, id);
    let (x, y) = middle(&s);
    win::push(Ev::Move(s.input, x, y));
    win::push(Ev::Wheel(s.input, -120, x, y));
    until(&mut a, "it is made smaller", |a| a.float_pixels(id).is_some());
    assert!(a.float_pixels(id).unwrap().bgra == covered.bgra, "what is seen");
    rests(&mut a);
}
