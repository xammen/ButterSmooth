// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What takes the place of the music for a while: the question after a restart, how far it is, and the music again. And the
//! panel with the workspaces.
//!
//! `SMOOTH_FILM=<folder> SMOOTH_FILM_LANG=fr cargo test -p smooth-shell reel::guest::the_question -- --ignored --nocapture`
use super::*;
use crate::overlay::Panel;
use crate::resume::{Asked, Work};
use crate::sample;
use smooth_core::edit::TextBox;
use smooth_core::guest::Steps;

fn language() {
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
}
/// A made-up bar with the icons of apps that every Windows has.
fn bar() -> State {
    let mut st = scene();
    sample::pick(&mut st, "resume-offer").unwrap();
    st.guests = Default::default();
    st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::Status];
    st.cfg.look.glass = smooth_core::config::Glass::Solid;
    for a in &st.apps {
        let i = crate::icons::load(&a.id, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
        st.icons.borrow_mut().insert(a.id.clone(), i);
    }
    st
}
fn to(ms: u64, what: &'static str) -> Cue {
    (ms, topic::PILL, Box::new(move |st| _ = sample::state(st, what)))
}
/// The question comes, and what joins it does so step by step, as the program does it.
fn asks(ms: u64, what: &'static str) -> Vec<Cue> {
    let mut all: Vec<Cue> = vec![(
        ms,
        topic::PILL,
        Box::new(move |st| {
            sample::state(st, what);
            st.guests.offer.iter_mut().for_each(|a| a.steps = Steps::default());
        }),
    )];
    let mut st = bar();
    sample::state(&mut st, what);
    let n = crate::views::resume::pictures(st.guests.offer.as_ref().unwrap().apps.len());
    let (mut wait, mut steps) = (Some(Steps::begins()), Steps::default());
    while let Some(w) = wait {
        wait = steps.next(n);
        let now = steps;
        all.push((w, topic::PILL, Box::new(move |st: &mut State| st.guests.offer.iter_mut().for_each(|a: &mut Asked| a.steps = now))));
    }
    all
}
fn far(ms: u64, done: usize, opening: Option<usize>) -> Cue {
    (
        ms,
        topic::PILL,
        Box::new(move |st| {
            let opening = opening.map(|i| st.apps[i].name.clone());
            st.guests = Default::default();
            st.guests.work = Some(Work { done, of: 4, opening, ..Default::default() });
        }),
    )
}
fn music(ms: u64) -> Cue {
    (ms, topic::PILL, Box::new(|st| st.guests = Default::default()))
}
/// The largest part of all change that happens from one picture to the next.
fn jump(film: &[Frame]) -> f32 {
    let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32;
    let steps: Vec<f32> = film.windows(2).map(|f| far(&f[0], &f[1])).collect();
    steps.iter().copied().fold(0.0, f32::max) / steps.iter().sum::<f32>().max(1.0)
}
fn write_dark(name: &str, size: (usize, usize), film: &[Frame]) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let mut all = [size.0 as u32, size.1 as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for f in film {
        all.extend(f.ms.max(0.0).to_le_bytes());
        all.extend(&f.px);
    }
    let path = std::path::Path::new(&dir).join(name);
    std::fs::write(path.with_extension("raw"), all).unwrap();
    std::fs::write(path.with_extension("json"), "{\"light\":false,\"ground\":[9,9,11],\"taskbar\":[[0,0]],\"room\":[[0,0]]}").unwrap();
}

/// From the music to the question, to how far it is, to the tick, and to the music.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_question() {
    on_stage();
    language();
    let mut s = Set::close(bar(), 1.5).unwrap();
    let mut cues = asks(500, "offer");
    cues.extend([far(1400, 0, None), far(350, 0, Some(3)), far(800, 1, Some(2)), far(800, 2, Some(0)), far(700, 3, Some(1)), far(700, 4, Some(1)), to(320, "done"), music(1500)]);
    let film = s.play(&cues).unwrap();
    println!("{} pictures, the largest step {:.3}", film.len(), jump(&film));
    write_dark("question", s.camera.size, &film);
    let (first, last) = (&film[0], film.last().unwrap());
    let other = first.px.iter().zip(&last.px).filter(|(a, b)| a.abs_diff(**b) > 24).count();
    assert!(other < 60, "the music is not as it was: {other}");
    // One app is not there any more, and somebody says No to the next question.
    let mut s = Set::close(bar(), 1.5).unwrap();
    let mut cues = vec![far(300, 2, Some(3)), to(900, "failed"), music(1500)];
    cues.extend(asks(700, "crash"));
    cues.push(music(1300));
    let film = s.play(&cues).unwrap();
    write_dark("failed", s.camera.size, &film);
}

/// What it costs to ask and to count, and that nothing goes on while a question or a ring just stands there.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_a_question_costs() {
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    on_stage();
    let busy = || unsafe {
        let mut t = [Default::default(); 4];
        let [a, b, c, d] = &mut t;
        GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap();
        t[2..].iter().map(|t| t.dwLowDateTime as f64 / 1e4).sum::<f64>()
    };
    let mut set = Set::new(bar()).unwrap();
    set.play(&[]).unwrap();
    for (name, what) in [("question", "offer"), ("on its way", "opening"), ("done", "done")] {
        let from = Instant::now();
        sample::state(&mut set.st, what);
        set.o.refresh(&set.st, Motion::default(), &Shown::default(), topic::PILL).unwrap();
        println!("{name}: {:.2} ms to paint", from.elapsed().as_secs_f64() * 1e3);
        set.roll(1500, &mut vec![]).unwrap();
        let (from, mut still) = (busy(), vec![]);
        set.roll(3000, &mut still).unwrap();
        println!("{name}: {} pictures in 3 s at rest, {:.1} ms of processor (with the camera looking)", still.len(), busy() - from);
        assert!(still.is_empty(), "nothing moves, nothing is drawn");
    }
}

fn shown() -> Shown {
    Shown { panel: Some(Panel { what: crate::spaces::PANEL, monitor: 1, from: rect(600.0, 750.0, 200.0, 48.0) }), ..Default::default() }
}
/// The list, a name for a new one, and back; one is deleted and comes back.
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_workspaces() {
    on_stage();
    language();
    let mut st = bar();
    st.cfg.bar.order = vec![Island::Status];
    sample::pick(&mut st, "spaces").unwrap();
    let mut named = bar();
    sample::pick(&mut named, "spaces-name").unwrap();
    let new = st.spaces.all.remove(1);
    let gfx = Gfx::new().unwrap();
    let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1400, h: 800, scale: 1.0, primary: true };
    let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
    let motion = Motion::default();
    o.refresh(&st, motion, &shown(), topic::ALL).unwrap();
    let at = |o: &Overlay| [Slot::Sheet, Slot::Pop].iter().find_map(|s| o.surface(*s).filter(|f| f.what == crate::spaces::PANEL).map(|f| f.rect)).expect("no panel");
    let r = at(&o);
    let size = ((r.w + 28.0) as usize, 520);
    let stage = gfx.compositor.CreateContainerVisual().unwrap();
    stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
    stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    root.SetOffset(Vector3 { X: -(r.x - 14.0).round(), Y: -(r.bottom() + 14.0 - size.1 as f32).round(), Z: 0.0 }).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    let (camera, mut film) = (Camera::new(stage).unwrap(), vec![]);
    camera.roll(1200, &mut film, || _ = o.tick(Instant::now())).unwrap();
    film.drain(..film.len().saturating_sub(1));
    let mut then = |time: u64, f: &mut dyn FnMut(&mut State)| {
        f(&mut st);
        let from = film.len().saturating_sub(1);
        o.refresh(&st, motion, &shown(), topic::VIEW | topic::LISTS | topic::EDIT).unwrap();
        camera.roll(time, &mut film, || _ = o.tick(Instant::now())).unwrap();
        println!("{} pictures, the largest step {:.3}", film.len() - from, jump(&film[from..]));
    };
    then(500, &mut |_| {});
    then(1300, &mut |st| {
        st.naming = named.naming.take();
        st.field = Some(Field::Space);
        st.drafts.insert(Field::Space, TextBox::new(&new.name));
    });
    then(700, &mut |st| st.naming.iter_mut().for_each(|n| n.sign = 7));
    then(1300, &mut |st| {
        (st.naming, st.field) = (None, None);
        st.spaces.put_back((1, new.clone()));
        st.spaces.here = Some(new.id);
    });
    then(1300, &mut |st| {
        let (at, space) = st.spaces.delete(1).unwrap();
        st.gone_space = Some(crate::spaces::Before { at: Some(at), space });
    });
    then(1300, &mut |st| {
        let b = st.gone_space.take().unwrap();
        st.spaces.put_back((b.at.unwrap(), b.space));
    });
    let start = film.get(1).map_or(0.0, |f| f.ms);
    film.iter_mut().for_each(|f| f.ms -= start);
    write_dark("workspaces", size, &film);
}
