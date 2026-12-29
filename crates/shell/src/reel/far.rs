// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The line under an icon while an app says how far it is.
use super::news::{bar, raw_of};
use super::*;
use smooth_core::progress::{Kind, Load};

/// A copy that goes well, one that waits in between, one that fails, and something of which nobody knows how long it takes.
/// `SMOOTH_FILM=<folder> cargo test -p smooth-shell how_far_apps_are -- --ignored`.
#[test]
#[ignore = "needs a desktop; writes films"]
fn how_far_apps_are() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    for dark in [true, false] {
        const K: f32 = 1.5;
        let mut st = bar(dark);
        // Nothing else that changes.
        st.events.clear();
        let w: Vec<isize> = st.tasks.iter().filter_map(|t| t.windows.first().copied()).collect();
        assert!(w.len() >= 4);
        let high = (90.0 * K).floor();
        let mut set = Set::part(st, K, SCREEN, rect(0.0, SCREEN.1 as f32 - high, SCREEN.0 as f32, high)).unwrap();
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        let mut film = vec![];
        set.roll(700, &mut film).unwrap();
        film.drain(..film.len() - 1);
        let id = set.st.tasks.iter().find(|t| t.windows.contains(&w[0])).unwrap().id.clone();
        let painted = || smooth_compose::tally::sums()[0];
        let before = painted();
        let mut turn = |ms: u64, f: &dyn Fn(&mut State)| {
            f(&mut set.st);
            set.o.progress(&set.st, set.motion).unwrap();
            set.roll(ms, &mut film).unwrap();
        };
        let say = |w: isize, kind: Kind, percent: u8| move |st: &mut State| _ = st.loads.insert(w, Load { kind, percent });
        for i in 0..=20u8 {
            turn(0, &say(w[0], Kind::Running, i * 5));
            match i {
                1..=13 => turn(0, &say(w[1], if i > 8 { Kind::Paused } else { Kind::Running }, i.min(8) * 7)),
                14..=20 => turn(0, &say(w[1], Kind::Running, 56 + (i - 14) * 5)),
                _ => {}
            }
            match i {
                3..=10 => turn(0, &say(w[2], Kind::Running, (i - 2) * 6)),
                11 => turn(0, &say(w[2], Kind::Failed, 48)),
                _ => {}
            }
            if i == 2 {
                turn(0, &say(w[3], Kind::Busy, 0));
            }
            turn(250, &|_| ());
        }
        turn(900, &|st| {
            st.loads.remove(&w[0]);
            st.finished.insert(id.clone(), Instant::now() + Duration::from_secs(9));
        });
        turn(900, &|st| st.finished.clear());
        turn(1500, &|st| st.loads.clear());
        assert_eq!(painted(), before, "the compositor does all of it");
        // Nothing moves any more, so there are no more pictures.
        let mut rest = vec![];
        set.roll(500, &mut rest).unwrap();
        assert!(rest.is_empty(), "{} pictures while nothing goes on", rest.len());
        raw_of(if dark { "far-dark" } else { "far-light" }, &film, (SCREEN.0, high as i32));
        println!("{} pictures in {:.0} ms", film.len(), film.last().unwrap().ms - film[1].ms);
    }
}
