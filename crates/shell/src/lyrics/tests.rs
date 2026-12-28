use super::*;
use crate::app::Run;
use smooth_core::config::{Config, Glass};
use std::sync::mpsc::Receiver;
use windows::Win32::System::WinRT::*;

fn sung(at: f64) -> Lyrics {
    let mut l = Lyrics::default();
    l.know(lyrics::lrc("[00:01.00]One boat\n[00:03.00]Two boats that sail a very long way round the island\n[00:09.00]\n[00:20.00]Three"), 0);
    l.hear(at);
    l
}
/// As if every letter were ten wide.
fn wide(s: &str) -> f32 {
    s.chars().count() as f32 * 10.0
}

#[test]
fn a_line_that_is_there_does_not_go_for_a_small_step_back() {
    let mut l = sung(3.1);
    assert_eq!(l.at, Some(1));
    assert!(!l.hear(2.9), "the player only told it a little less exactly");
    assert!(l.hear(1.5), "somebody went back");
    assert_eq!(l.at, Some(0));
}
#[test]
fn the_bar_says_a_long_line_in_pieces_and_nothing_in_a_break() {
    let l = sung(1.2);
    assert_eq!(l.said(200.0, &wide).unwrap(), Said { text: "One boat".into(), id: 0, until: None });
    let first = sung(3.1).said(200.0, &wide).unwrap();
    assert!(wide(&first.text) <= 200.0);
    let next = sung(first.until.unwrap() + 0.01).said(200.0, &wide).unwrap();
    assert!(next.id > first.id && next.text != first.text);
    assert_eq!(sung(12.0).said(200.0, &wide), None);
    assert_eq!(sung(0.2).said(200.0, &wide), None, "nobody sings yet");
}
#[test]
fn what_is_later_by_hand_comes_later() {
    let mut l = sung(1.2);
    l.shift = 500;
    let mut st = crate::render::demo(true, None, None);
    let t = st.track.as_mut().unwrap();
    (t.position, t.playing) = (3.2, false);
    let now = l.now(t);
    assert!((now - 2.7).abs() < 1e-6);
    l.at = None;
    l.hear(now);
    assert_eq!(l.at, Some(0));
}
#[test]
fn the_plan_puts_the_line_where_one_looks_and_leaves_no_word_alone() {
    let gfx = smooth_compose::Gfx::fonts().unwrap();
    let l = sung(3.1);
    let p = l.plan(&gfx, 384.0, 440.0);
    assert!(p.rows.windows(2).all(|r| (r[0].0 + r[0].1 - r[1].0).abs() < 0.01), "one after the other");
    for (i, (y, h)) in p.rows.iter().enumerate() {
        assert!((y + h / 2.0 - p.scroll(i) - 440.0 * EYE).abs() <= 1.0, "also the first and the last");
    }
    let (text, room) = &p.texts[1];
    assert!(text.contains('\n') || *room < 384.0, "{text}");
    assert!(Rc::ptr_eq(&p, &l.plan(&gfx, 384.0, 440.0)) && Rc::ptr_eq(&p, &l.planned().unwrap()));
    let none = Lyrics::default().plan(&gfx, 384.0, 440.0);
    assert_eq!((none.scroll(0), none.rows.len()), (0.0, 0));
}

fn play(a: &mut App, on: bool) {
    let t = a.st.track.as_mut().unwrap();
    (t.position, t.at, t.playing) = (t.now(), Instant::now(), on);
}
/// The whole program with a player that is made up. It asks nobody. `SMOOTH_HOME=<new folder> cargo test -p smooth-shell
/// the_words_go_along -- --ignored`.
#[test]
#[ignore = "needs a desktop"]
fn the_words_go_along() {
    if std::env::var_os("SMOOTH_HOME").is_none() {
        return;
    }
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    let mut cfg = Config::default();
    (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
    cfg.look.glass = Glass::Solid;
    cfg.bar.order = vec![Island::Music, Island::Status];
    cfg.save(&crate::app::file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    let (tx, told): (_, Receiver<media::Cmd>) = channel();
    a.to.media = tx;
    a.run_for(300);
    a.st.track = crate::render::demo(true, None, None).track;
    a.words_follow();
    a.dirty |= topic::MEDIA;
    a.run_for(400);
    assert_eq!(a.st.lyrics.stage, Stage::Before, "they are off, so nobody looks");
    let bar = |a: &App| a.screens[0].island(Island::Music).unwrap();

    // The panel offers them, and somebody accepts.
    a.act(Act::Lyrics(Lyric::Open(true)), a.keyboard());
    a.run_for(300);
    assert!(a.words_in_panel() && a.st.lyrics.stage == Stage::Before);
    a.act(Act::Lyrics(Lyric::Allow), a.keyboard());
    a.run_for(500);
    // A page without a cover might be anything, so nobody is asked. Then the cover comes.
    assert!(a.st.lyrics.stage == Stage::Known && a.st.lyrics.words == Words::None);
    a.st.cover = crate::render::demo(true, None, None).cover;
    a.words_follow();
    a.dirty |= topic::MEDIA;
    a.run_for(400);
    assert_eq!(a.st.lyrics.stage, Stage::Looking);
    a.run_for(1200);
    assert_eq!(a.st.lyrics.stage, Stage::Long);
    let room = bar(&a);
    let turn = a.st.lyrics.turn;
    let words = || lyrics::lrc("[00:01.00]One boat\n[00:01.60]Two boats\n[00:02.20]Three boats that go round the island\n[00:03.00]\n[00:10.00]Four\n[00:12.00]Five");
    a.words_came(turn - 1, Found::Here(words(), 0));
    assert_eq!(a.st.lyrics.stage, Stage::Long, "those of another song");
    a.seek_to(0.0);
    a.words_came(turn, Found::Here(words(), 0));

    // They come when they are sung, and nothing beside them moves.
    let mut seen: Vec<(usize, f64)> = vec![];
    let before = smooth_compose::tally::sums();
    let end = Instant::now() + Duration::from_millis(3600);
    while Instant::now() < end {
        a.run_for(4);
        if let Some(i) = a.st.lyrics.at.filter(|i| seen.last().is_none_or(|s| s.0 != *i)) {
            seen.push((i, a.st.track.as_ref().unwrap().now()));
        }
        assert_eq!(bar(&a), room);
    }
    let paints = smooth_compose::tally::sums()[0] - before[0];
    println!("lines and when they came: {seen:.3?}, {paints} layers painted");
    assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
    for (i, t) in &seen {
        assert!((t - a.st.lyrics.verses[*i].at).abs() < 0.1, "{i} came at {t}");
    }
    // In the break nothing happens until it is over.
    assert!(a.waiting(Tick::Verse));

    // A click on a line, and one on pause.
    a.act(Act::Lyrics(Lyric::Go(4)), a.keyboard());
    assert_eq!(a.st.lyrics.at, Some(4));
    let last = told.try_iter().filter_map(|c| if let media::Cmd::Seek(t) = c { Some(t) } else { None }).last();
    assert!(last.is_some_and(|t| (t - 10.0).abs() < 0.05), "{last:?}");
    play(&mut a, false);
    a.dirty |= topic::MEDIA;
    a.run_for(100);
    assert!(!a.waiting(Tick::Verse), "nothing goes on, so nobody waits");

    // By hand, and back once it plays again.
    play(&mut a, true);
    a.dirty |= topic::MEDIA;
    a.run_for(50);
    a.words_by_hand();
    assert!(a.st.lyrics.by_hand && a.waiting(Tick::Return));
    a.run_for(RETURN + 200);
    assert!(!a.st.lyrics.by_hand);

    // Another song has none of it, and switching them off forgets.
    a.st.track.as_mut().unwrap().title = "Another".into();
    a.words_follow();
    assert!(a.st.lyrics.verses.is_empty() && a.st.lyrics.stage == Stage::Before);
    a.set(|c| c.music.lyrics = false);
    a.run_for(300);
    assert!(a.st.lyrics.stage == Stage::Before && !a.waiting(Tick::Words));
}

/// Asks LRCLIB for real, and says only what kind of answer came. `cargo test -p smooth-shell lrclib_answers -- --ignored --nocapture`.
#[test]
#[ignore = "asks a service on the internet"]
fn lrclib_answers() {
    let ask = |title: &str, artist: &str, duration, video| {
        let song = Song { title: title.into(), artist: artist.into(), album: String::new(), duration, video };
        let begun = Instant::now();
        let kind = match look(&song, &mut Rest::default(), &|| true) {
            Ok(Words::Timed(l)) => format!("{} timed lines", l.len()),
            Ok(Words::Plain(l)) => format!("{} lines without times", l.len()),
            Ok(w) => format!("{w:?}"),
            Err(()) => "nothing: it could not be asked".into(),
        };
        println!("{title}: {kind}, after {:.1} s", begun.elapsed().as_secs_f32());
        kind
    };
    assert_eq!(ask("Zzyzx Made Up Harbour Song 4711", "Nobody At All", 200.0, false), "None");
    std::thread::sleep(ask::PAUSE);
    ask("Amazing Grace", "Judy Collins", 0.0, false);
    // Any other one, "title|artist|seconds".
    if let Some([title, artist, time]) = std::env::var("SMOOTH_SONG").ok().as_deref().map(|s| s.split('|').collect::<Vec<_>>()).as_deref() {
        std::thread::sleep(ask::PAUSE);
        ask(title, artist, time.parse().unwrap(), false);
    }
}
