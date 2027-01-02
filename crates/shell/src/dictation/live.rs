// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The dictation in the whole program, on a desktop nobody sees, out of a recording. The microphone of this computer is never opened:
//! without `SMOOTH_VOICE` these tests do nothing.
//! `SMOOTH_HOME=<new folder> SMOOTH_GUEST=1 SMOOTH_MODELS=<files> SMOOTH_VOICE=<wav> cargo test -p smooth-shell dictation::live -- --ignored --nocapture`,
//! one test at a time.
use super::*;
use crate::overlay::Slot;
use crate::toolbox::Tool;
use crate::toolbox_live::{begin, press};
use std::time::Duration;

fn ready() -> bool {
    ["SMOOTH_HOME", "SMOOTH_MODELS", "SMOOTH_VOICE"].iter().all(|n| std::env::var_os(n).is_some())
}
/// The files of the engine where the program looks for them.
pub fn bring_files() {
    let from = std::path::PathBuf::from(std::env::var_os("SMOOTH_MODELS").unwrap());
    let to = fetch::folder();
    std::fs::create_dir_all(&to).unwrap();
    for n in ["silero_vad.onnx", "fr-de.tzf"] {
        std::fs::copy(from.join(n), to.join(n)).unwrap();
    }
}
fn until(a: &mut App, ms: u64, is: impl Fn(&App) -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if is(a) {
            return true;
        }
        a.run_for(20);
    }
    is(a)
}
fn face(a: &App) -> Option<Face> {
    a.voice_face().map(|f| f.1)
}

#[test]
#[ignore = "needs a desktop, the files of the engine and a recording"]
fn from_the_click_to_the_text() {
    if !ready() {
        return;
    }
    let (mut a, _queue) = begin(crate::toolbox_live::three(), |_| {});
    // Nothing is there yet, and nothing is fetched before somebody says so.
    press(&mut a, 0, Act::Toolbox);
    a.run_for(300);
    press(&mut a, 0, Act::Use(Tool::Dictate));
    assert_eq!(face(&a), Some(Face::Offer));
    assert_eq!(a.st.voice.mb, 34);
    assert!(!fetch::folder().exists() && a.speech.fetch.is_none() && a.speech.talk.is_none());
    press(&mut a, 0, Act::Speak(Speak::Cancel));
    assert_eq!(a.st.guise, None);
    a.run_for(500);

    bring_files();
    press(&mut a, 0, Act::Toolbox);
    a.run_for(300);
    let t = Instant::now();
    press(&mut a, 0, Act::Use(Tool::Dictate));
    assert_eq!(face(&a), Some(Face::Talk));
    assert!(until(&mut a, 2000, |a| a.st.voice.live));
    println!("it listens {:?} after the click", t.elapsed());
    assert!(until(&mut a, 6000, |a| !a.st.voice.text.is_empty()));
    println!("the first words {:?} after the click: {}", t.elapsed(), a.st.voice.text);
    a.run_for(4000);
    assert!(a.st.voice.live && !a.st.voice.text.is_empty());
    // Nobody has the keyboard on this desktop: the text stays, and can be copied.
    let t = Instant::now();
    press(&mut a, 0, Act::Speak(Speak::Write));
    assert!(until(&mut a, 4000, |a| face(a) == Some(Face::Kept)), "{:?}", face(&a));
    println!("the end took {:?}: {}", t.elapsed(), a.st.voice.text);
    assert_eq!(a.st.voice.then, Some(Speak::Copy));
    a.run_for(400);
    let said = a.st.voice.text.clone();
    press(&mut a, 0, Act::Speak(Speak::Copy));
    assert!(until(&mut a, 1000, |a| face(a) == Some(Face::Say)));
    // Windows is asked to keep it nowhere and to send it to nobody.
    let copied = clipboard::KEPT.lock().unwrap().last().cloned();
    assert!(matches!(copied, Some(clipboard::Kept::Secret(t)) if t == said));
    assert!(until(&mut a, 3000, |a| a.st.guise.is_none()));
    assert!(a.st.voice.text.is_empty(), "nothing of it is kept");
    a.run_for(600);
    assert!(a.screens[0].surface(Slot::Guise).is_none());

    // The cross: at once, and nothing more is heard.
    a.begin_dictation(1);
    assert!(until(&mut a, 6000, |a| !a.st.voice.text.is_empty()));
    press(&mut a, 0, Act::Speak(Speak::Cancel));
    assert!(a.st.guise.is_none() && a.speech.talk.is_none() && a.st.voice.text.is_empty());
    a.run_for(800);
    assert!(a.st.voice.text.is_empty());

    // The clipboard did not take it: nobody says it did, and the text is still there.
    a.begin_dictation(1);
    assert!(until(&mut a, 6000, |a| !a.st.voice.text.is_empty()));
    press(&mut a, 0, Act::Speak(Speak::Write));
    assert!(until(&mut a, 4000, |a| face(a) == Some(Face::Kept)));
    a.voice_copied(a.speech.number, false);
    assert!(face(&a) == Some(Face::Kept) && !a.st.voice.text.is_empty() && a.st.voice.then == Some(Speak::Copy));
    a.voice_copied(a.speech.number, true);
    assert!(face(&a) == Some(Face::Say) && a.st.voice.text.is_empty());
    a.end_dictation();
    a.run_for(400);

    // The session is locked, the PC or the screen goes to sleep, or another program is in front: the microphone closes, and the words are
    // still there afterwards.
    use crate::win::Ev;
    for how in [Some(Ev::Locked(true)), Some(Ev::Away), Some(Ev::Visible(false)), None] {
        a.begin_dictation(1);
        assert!(until(&mut a, 6000, |a| !a.st.voice.text.is_empty()));
        // Our own bar is not another program, and neither is nothing at all.
        a.voice_front(a.screens[0].input);
        a.voice_front(0);
        a.run_for(100);
        assert!(a.st.voice.live);
        match how {
            Some(e) => crate::win::push(e),
            None => a.voice_front(1),
        }
        assert!(until(&mut a, 3000, |a| a.speech.talk.is_none()));
        assert!(!a.st.voice.live && a.st.voice.over && !a.st.voice.text.is_empty() && face(&a) == Some(Face::Talk));
        a.end_dictation();
        [Ev::Locked(false), Ev::Visible(true)].into_iter().for_each(crate::win::push);
        a.run_for(300);
    }
    a.run_for(500);

    // With a key: the first time it listens, the second time it writes. A screenshot waits until that is over.
    let key = Tool::ALL.iter().position(|t| *t == Tool::Dictate).unwrap();
    a.tool_called(key);
    assert_eq!(face(&a), Some(Face::Talk));
    assert!(until(&mut a, 6000, |a| !a.st.voice.text.is_empty()));
    a.tool_called(0);
    assert!(face(&a) == Some(Face::Talk) && a.speech.talk.is_some());
    a.tool_called(key);
    assert!(until(&mut a, 4000, |a| face(a) == Some(Face::Kept)));
    a.end_dictation();
    a.run_for(400);
    // Whatever takes the bar all the same: nobody goes on listening behind it.
    a.begin_dictation(1);
    assert!(until(&mut a, 3000, |a| a.st.voice.live));
    a.turn_into(1, Some(crate::guise::Guise::Say));
    assert!(a.speech.talk.is_none() && !a.st.voice.live && !keys::ESCAPE.load(Relaxed));
    a.turn_into(1, None);
    a.run_for(800);
    assert!(!keys::ESCAPE.load(Relaxed));
    assert!(a.waiting(Tick::Minute) || a.timers.len() <= 2, "nothing goes on afterwards");
}

/// Whatever comes in between: the microphone closes, the text is written once at most, and nothing is taken for something else.
#[test]
#[ignore = "needs a desktop, the files of the engine and a recording"]
fn what_comes_in_between() {
    use crate::win::Ev;
    if !ready() {
        return;
    }
    let (mut a, _queue) = begin(crate::toolbox_live::three(), |_| {});
    bring_files();
    let talk = |a: &mut App, m: isize| {
        a.begin_dictation(m);
        assert!(until(a, 6000, |a| !a.st.voice.text.is_empty()));
    };
    let left = |why, rest: &str| Err(Left { why, rest: rest.into() });

    // The session goes to another screen or to somebody else, or Windows ends.
    for e in [Ev::Away, Ev::Ending] {
        talk(&mut a, 1);
        crate::win::push(e);
        assert!(until(&mut a, 3000, |a| a.speech.talk.is_none()));
        assert!(!a.st.voice.live && a.st.voice.over && !a.st.voice.text.is_empty());
        a.end_dictation();
        a.run_for(300);
    }

    // Another tool has something to say: it waits until the words are done, and neither takes the place of the other.
    talk(&mut a, 1);
    a.tell(crate::shoot::Said::Color("#1A2A78".into()));
    a.run_for(200);
    assert!(face(&a) == Some(Face::Talk) && a.speech.talk.is_some() && a.st.voice.live);
    a.end_dictation();
    assert!(until(&mut a, 1000, |a| matches!(a.st.guise, Some((_, Guise::Say)))));
    a.said();
    a.run_for(400);

    // The text is on its way. The key is pressed again and again, "Copy" as well: it stays the same one.
    talk(&mut a, 1);
    a.stop_listening();
    assert!(until(&mut a, 3000, |a| a.speech.talk.is_none()));
    let stop = Arc::new(AtomicBool::new(false));
    a.speech.way = Some(stop.clone());
    let had = clipboard::KEPT.lock().unwrap().len();
    for _ in 0..5 {
        a.speak(Speak::Write, 1);
        a.speak(Speak::Copy, 1);
        a.use_tool(Tool::Dictate, 1);
    }
    a.run_for(200);
    assert!(face(&a) == Some(Face::Talk) && a.speech.way.as_ref().is_some_and(|w| Arc::ptr_eq(w, &stop)));
    assert!(clipboard::KEPT.lock().unwrap().len() == had && !stop.load(SeqCst));
    // Escape while it waits for a key to be let go of: it is called back, and what it still had to say is not heard.
    let n = a.speech.number;
    a.speak(Speak::Cancel, 1);
    assert!(stop.load(SeqCst) && a.speech.way.is_none() && a.st.voice.text.is_empty());
    a.voice_landed(n, left(Stays::Changed, "late"));
    assert!(a.st.guise.is_none() && a.st.voice.text.is_empty() && !a.speech.here);
    a.run_for(400);

    // It is there, and its letters lift off. The key does not write it once more.
    talk(&mut a, 1);
    a.stop_listening();
    assert!(until(&mut a, 3000, |a| a.speech.talk.is_none()));
    a.speech.way = Some(Arc::new(AtomicBool::new(false)));
    a.voice_landed(a.speech.number, Ok(()));
    a.use_tool(Tool::Dictate, 1);
    a.speak(Speak::Write, 1);
    assert_eq!(face(&a), Some(Face::Talk));
    assert!(until(&mut a, 1000, |a| a.st.guise.is_none()));
    a.run_for(400);

    // Another field: the text stays, and only the next click means that one. Then only what is missing.
    talk(&mut a, 1);
    a.stop_listening();
    assert!(until(&mut a, 3000, |a| a.speech.talk.is_none()));
    let text = a.st.voice.text.clone();
    a.voice_landed(a.speech.number, left(Stays::Changed, &text));
    assert!(face(&a) == Some(Face::Kept) && a.st.voice.then == Some(Speak::Write) && a.speech.here && a.st.voice.text == text);
    a.voice_landed(a.speech.number, left(Stays::Halfway, "the rest"));
    assert!(a.st.voice.then == Some(Speak::Write) && !a.speech.here && a.st.voice.text == "the rest");
    a.voice_landed(a.speech.number, left(Stays::Rights, "the rest"));
    assert_eq!(a.st.voice.then, Some(Speak::Copy));
    a.end_dictation();
    a.run_for(400);

    // A file is not what it was: it says so, and offers to fetch it again.
    smooth_platform::dictate::let_go();
    let ear = fetch::folder().join("silero_vad.onnx");
    let right = std::fs::read(&ear).unwrap();
    std::fs::write(&ear, vec![7; right.len()]).unwrap();
    assert_eq!(fetch::missing(&fetch::folder(), "fr"), 0);
    a.begin_dictation(1);
    assert!(until(&mut a, 4000, |a| face(a) == Some(Face::Say)), "{:?}", face(&a));
    assert!(a.st.voice.then == Some(Speak::Anew) && a.speech.talk.is_none());
    std::fs::write(&ear, right).unwrap();
    a.end_dictation();
    a.run_for(400);

    // Two downloads: what the first one still had to say is not taken for the second. Everything is there, so none asks anybody.
    a.speak(Speak::Fetch, 1);
    let first = a.speech.fetches;
    a.speak(Speak::Cancel, 1);
    a.speak(Speak::Fetch, 1);
    a.voice_step(first, Step::Here);
    assert!(face(&a) == Some(Face::Fetch) && a.speech.fetch.is_some());
    assert!(until(&mut a, 5000, |a| face(a) == Some(Face::Ready)));
    a.end_dictation();
    a.run_for(400);

    // Its screen is unplugged.
    talk(&mut a, 2);
    a.pretend.truncate(1);
    a.after(Tick::Display, 0);
    assert!(until(&mut a, 3000, |a| a.screens.len() == 1));
    assert!(a.st.guise.is_none() && a.speech.talk.is_none() && a.st.voice.text.is_empty());
    a.run_for(400);

    // And the program ends: before anything else is done.
    talk(&mut a, 1);
    let n = a.speech.number;
    a.quit();
    assert!(a.speech.talk.is_none());
    a.voice_heard(n, Tell::Done("late".into()));
    assert_ne!(a.st.voice.text, "late");
}
