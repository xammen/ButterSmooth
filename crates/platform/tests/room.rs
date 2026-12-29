//! The room for the bar with a pretended Explorer that behaves like the real one at its worst: on all screens but the first it
//! goes on counting its own taskbar for a while after that has begun to hide itself, and a strip put there is empty.
//! In a process of its own, because the stage is the same for all of it. Nothing of Windows is touched.
use smooth_platform::{keeper, room, stage, taskbar};
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};
use taskbar::Strip;

const WHOLE: [(i32, i32); 3] = [(0, 42); 3];
fn rooms() -> [(i32, i32); 3] {
    [1, 2, 3].map(|n| stage::work(n).unwrap())
}
fn places() -> impl Iterator<Item = taskbar::Place> {
    (100..).zip(stage::monitors().unwrap()).map(|(n, m)| taskbar::place(n, &m, false, 42))
}
fn strips() -> Vec<Strip> {
    places().map(|p| Strip::new(p, 1)).collect()
}
/// As at the start: the taskbar is hidden, and right after that the strips are asked for.
fn start(counts: u64) -> Vec<Strip> {
    stage::counts(counts);
    let mut all = strips();
    taskbar::hide(vec![], Duration::ZERO, || {});
    room::reserve(all.iter_mut().zip(places()).filter_map(|(s, p)| s.moved(p)).collect());
    all
}
fn end(all: Vec<Strip>) {
    drop(all);
    taskbar::restore();
    assert!(taskbar::finish(Duration::from_secs(5)));
    assert_eq!(rooms(), [(0, 48); 3], "the taskbar of Windows is back, and nothing of ours is left");
}
fn until(ms: u64, what: impl Fn() -> bool) -> Duration {
    let since = Instant::now();
    while !what() {
        assert!(since.elapsed() < Duration::from_millis(ms), "not after {ms} ms: {:?}", rooms());
        std::thread::sleep(Duration::from_millis(5));
    }
    since.elapsed()
}

#[test]
fn every_screen_gets_its_room_whatever_explorer_says() {
    let home = std::env::temp_dir().join(format!("buttersmooth-room-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    // Before anything else runs in this process.
    unsafe {
        std::env::set_var("SMOOTH_HOME", &home);
        std::env::set_var("SMOOTH_STAGE", "2560x1440 2560x1440 1440x2560");
        std::env::set_var("SMOOTH_STAGE_EXPLORER", "4");
    }
    let moves = || stage::MOVES.swap(0, SeqCst);

    // Explorer makes way at once: every strip is put down once, and never again.
    let all = start(0);
    assert!(room::finish(Duration::from_secs(3)));
    assert_eq!((rooms(), moves()), (WHOLE, 3));
    room::look();
    room::again();
    assert!(taskbar::finish(Duration::from_secs(3)) && room::finish(Duration::from_secs(3)));
    assert_eq!(moves(), 0, "looking moves nothing");

    // Lost, and nobody says so.
    stage::lose(false);
    assert_eq!(rooms(), [(0, 0); 3]);
    room::look();
    assert!((100..103).all(room::lacks));
    until(1500, || rooms() == WHOLE);
    assert!(room::finish(Duration::from_secs(1)) && !room::lacks(100));
    assert_eq!(moves(), 3);
    // Again right after that, and this time Explorer believes it still has them. It takes longer, so that windows do not jump.
    stage::lose(true);
    room::look();
    assert!(until(4000, || rooms() == WHOLE) > Duration::from_millis(900));
    end(all);

    // The one that was seen in life: more than half a second.
    moves();
    let all = start(700);
    assert!(room::finish(Duration::from_secs(4)));
    assert_eq!(rooms(), WHOLE);
    // One straight try is among them, which moves nothing, as the room is the same.
    assert!(moves() <= 6);
    end(all);

    // A stubborn one. Windows are kept off the bar before it gives in, and in the end they are where they belong.
    moves();
    let all = start(5000);
    until(3500, || rooms() == [(0, 42), (0, 49), (0, 49)]);
    assert!(!room::lacks(100) && room::lacks(101) && room::lacks(102), "it goes on asking");
    until(9500, || rooms() == WHOLE);
    assert!(moves() <= 14);
    end(all);
    // An earlier version goes, and takes its strips along: it had nobody to keep them.
    let old = start(0);
    assert!(room::finish(Duration::from_secs(3)));
    let kept = taskbar::kept_now();
    assert_eq!(kept.iter().map(|p| p[1..].to_vec()).collect::<Vec<_>>(), places().map(|p| p[1..].to_vec()).collect::<Vec<_>>());
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    let (tx, ready) = std::sync::mpsc::channel();
    let keeper = std::thread::spawn(move || {
        let k = keeper::Keeper::new().unwrap();
        tx.send(()).unwrap();
        while stopped.try_recv().is_err() {
            k.wait(&[], Some(Duration::from_millis(5)));
        }
    });
    ready.recv().unwrap();
    keeper::expect();
    drop(old);
    assert!(taskbar::finish(Duration::from_secs(3)));
    assert_eq!(rooms(), [(0, 0); 3]);
    moves();
    // The next one has no windows yet, and windows are kept off its places all the same.
    taskbar::keep_early(kept, 1);
    until(1500, || rooms() == WHOLE);
    assert!(room::finish(Duration::from_secs(1)));
    assert_eq!(moves(), 3);
    // Then its bars come, and nothing moves for them.
    let mut all = strips();
    taskbar::clear_kept_strips();
    room::reserve(all.iter_mut().zip(places()).filter_map(|(s, p)| s.moved(p)).collect());
    assert!(room::finish(Duration::from_secs(1)));
    assert_eq!((rooms(), moves()), (WHOLE, 0));
    end(all);
    stop.send(()).unwrap();
    keeper.join().unwrap();
    let _ = std::fs::remove_dir_all(home);
}
