// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The language of the keyboard beside the clock: it comes with the second language, changes, and goes with it.
use super::*;

#[test]
#[ignore = "needs a desktop; writes films"]
fn the_language_of_the_keyboard() {
    on_stage();
    let row = [("a0", color(0)), ("a7", color(7)), ("cover", rgb(0xc84060))];
    let begin = |which: &[&str]| {
        let mut st = scene();
        st.cfg.bar.order.insert(4, Island::Keyboard);
        crate::keyboard::sample(&mut st, which, 0);
        st
    };
    let to = |ms: u64, which: &'static [&'static str], now: usize| -> Cue { (ms, topic::KEYBOARD, Box::new(move |st: &mut State| crate::keyboard::sample(st, which, now))) };
    let run = |name: &str, first: &[&str], cues: &[Cue]| {
        let film = Set::new(begin(first)).unwrap().play(cues).unwrap();
        show(name, &film, &row);
        sheet(&format!("{name} close"), &moving(&film), rect(780.0, 0.0, 540.0, TALL as f32), 2);
        film
    };
    let two: &[&str] = &["fr", "en"];
    let f = run("a second language", &["fr"], &[to(30, &["fr", "en"], 0)]);
    one_movement("a second language", &f, &row);
    assert_ne!(f[0].edges(), f.last().unwrap().edges(), "there is room for it now");
    let f = run("another language", two, &[to(30, &["fr", "en"], 1)]);
    assert_eq!(f[0].edges(), f.last().unwrap().edges(), "the bar stays as it is");
    assert!(f[0].px != f.last().unwrap().px, "it says another one");
    let f = run("the second one goes", two, &[to(30, &["fr"], 0)]);
    one_movement("the second one goes", &f, &row);
}
