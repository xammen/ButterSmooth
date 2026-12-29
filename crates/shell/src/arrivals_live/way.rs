// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The butter of a running download from close by: how it ends, whatever happens on the way, and films of it.
use super::*;
use smooth_compose::butter::{OVER, REACHES};
use windows_numerics::{Vector2, Vector3};

const EDGE: &str = r"c:\programs\msedge.exe";
const WHOLE: u64 = 210_000_000;

fn way(s: &Set) -> Option<&crate::arrivals::Way> {
    s.a.st.arrivals.way.as_ref()
}
fn step(s: &mut Set, g: &Grows, p: u8) {
    g.to(WHOLE / 100 * p as u64);
    s.browser(EDGE, 7001, Some((Kind::Running, p)));
}
/// The word at the end of the parcel.
fn word(s: &Set) -> String {
    let p = s.a.screens[0].surface(Slot::Bar(Island::Parcel)).unwrap();
    p.page.said().map(|w| w.replace(['\u{202f}', '\u{a0}'], " ")).unwrap_or_default()
}

/// First it is there, then it sinks, then the light runs back, and only at the picture the file takes its place.
#[test]
#[ignore = "needs a desktop"]
fn the_end_comes_in_its_order() {
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 0) else { return };
    let g = Grows::new(&s, "Film.mp4");
    step(&mut s, &g, 40);
    assert!(s.until(4000, |a| a.st.arrivals.way.is_some()));
    s.a.run_for(1600);
    assert_eq!((way(&s).unwrap().said, word(&s).as_str()), (40, "40 %"));
    // Small steps are gathered, and the number is never ahead of the butter.
    let mut said = vec![];
    for p in 41..=60 {
        step(&mut s, &g, p);
        for _ in 0..5 {
            s.a.run_for(15);
            let (w, is) = (way(&s).unwrap(), word(&s));
            assert!(w.said as f32 <= w.glide.at(Instant::now()) * 100.0 + 0.5 && is == format!("{} %", w.said), "{} {is}", w.said);
            said.push(w.said);
        }
    }
    assert!(said.is_sorted() && way(&s).unwrap().glide.surges < 7, "{said:?}");
    g.end();
    s.browser(EDGE, 7001, None);
    assert!(s.until(4000, |a| a.st.arrivals.way.as_ref().is_some_and(|w| w.ends.is_some())));
    let newest = s.a.st.arrivals.newest();
    let mut last = 0;
    while way(&s).is_some_and(|w| w.over.is_none()) {
        let is: u8 = word(&s).trim_end_matches(" %").parse().unwrap();
        assert!(is >= last && is < 100, "{is} after {last}");
        last = is;
        s.a.run_for(5);
    }
    assert!(last > 90 && word(&s) == "100 %", "{last} {}", word(&s));
    let over = way(&s).unwrap().over.unwrap();
    while way(&s).is_some() {
        assert_eq!(word(&s), "100 %");
        s.a.run_for(5);
    }
    let took = over.elapsed();
    assert!(took >= REACHES && took < REACHES + Duration::from_millis(60), "{took:?}");
    s.a.run_for(30);
    assert!(word(&s).ends_with('o') && way(&s).is_none() && s.a.st.arrivals.newest() == newest, "{}", word(&s));
    s.a.run_for((OVER - REACHES).as_millis() as u64 + 500);
    assert!(s.a.screens[0].surface(Slot::Bar(Island::Parcel)).unwrap().page.rests() && !s.a.waiting(Tick::Glide));
}

#[test]
#[ignore = "needs a desktop"]
fn whatever_happens_in_the_middle_it_leaves() {
    let Some(mut s) = Set::new(|c| c.alerts.downloads_seconds = 0) else { return };
    let begin = |s: &mut Set, name: &str, p: u8| {
        let g = Grows::new(s, name);
        step(s, &g, p);
        assert!(s.until(4000, |a| a.st.arrivals.way.as_ref().is_some_and(|w| w.ends.is_none())));
        s.a.run_for(300);
        g
    };
    let end = |s: &mut Set, g: Grows| {
        g.end();
        s.browser(EDGE, 7001, None);
        assert!(s.until(4000, |a| a.st.arrivals.way.as_ref().is_some_and(|w| w.ends.is_some())));
    };
    let clean = |s: &Set| s.a.screens[0].surface(Slot::Bar(Island::Parcel)).is_none_or(|p| p.page.rests() && p.page.out.butter.is_none()) && !s.a.waiting(Tick::Glide);
    // The file is put away while its butter still runs.
    let g = begin(&mut s, "a.zip", 30);
    end(&mut s, g);
    s.a.run_for(150);
    let id = s.a.st.arrivals.newest().unwrap();
    s.a.arrival(Arriving::Hide(id));
    s.a.run_for(900);
    assert!(way(&s).is_none() && s.parcel().is_none() && clean(&s));
    // Another one that is only there, in the middle of the end: it is the newest now.
    let g = begin(&mut s, "b.zip", 30);
    end(&mut s, g);
    s.fetch("Billets.pdf", b"%PDF-1.4 tickets");
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 2));
    s.a.run_for(900);
    assert!(way(&s).is_none() && s.parcel().is_some() && clean(&s));
    // Another one sets out while the first one ends: butter of its own, from the beginning.
    let g = begin(&mut s, "c.zip", 90);
    let next = Grows::new(&s, "d.zip");
    s.a.run_for(1500);
    let nr = way(&s).unwrap().nr;
    end(&mut s, g);
    next.to(3_000_000);
    assert!(s.until(4000, |a| a.st.arrivals.way.as_ref().is_some_and(|w| w.nr != nr)));
    assert!(way(&s).unwrap().glide.at(Instant::now()) < 0.05);
    s.a.run_for(400);
    // Taken back.
    let gone = next.part.clone();
    drop(next);
    std::fs::remove_file(gone).unwrap();
    assert!(s.until(1500, |a| a.st.arrivals.way.is_none()));
    s.a.run_for(700);
    assert!(s.parcel().is_some() && clean(&s));
    // Without movement it is there at once.
    s.a.motion.reduced = true;
    let g = begin(&mut s, "e.zip", 50);
    assert_eq!(way(&s).unwrap().said, 50);
    g.end();
    assert!(s.until(4000, |a| a.st.arrivals.shelf.items.len() == 4));
    assert!(way(&s).is_none());
}

/// What is around the parcel in the films.
const FRAME: (f32, f32) = (240.0, 56.0);

/// `SMOOTH_FILM`: where to. `SMOOTH_FILM_OF`: one of the seven. `SMOOTH_FILM_SCALE`: how large, or three times as large as on most screens. The pictures come one after the other, with their time before each, and
/// beside them what the program believed at that time.
#[test]
#[ignore = "needs a desktop; writes a film"]
fn close() {
    use std::io::Write;
    let (Ok(dir), Ok(of)) = (std::env::var("SMOOTH_FILM"), std::env::var("SMOOTH_FILM_OF")) else { return };
    let (dir, light) = (PathBuf::from(dir), std::env::var_os("SMOOTH_FILM_LIGHT").is_some());
    let near = std::env::var("SMOOTH_FILM_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(3.0f32);
    let theme = if light { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark };
    let Some(mut s) = Set::with(near, |c| (c.alerts.downloads_seconds, c.look.theme) = (0, theme)) else { return };
    s.a.run_for(600);
    let root = s.a.screens[0].off().unwrap();
    let stage = s.a.gfx.compositor.CreateContainerVisual().unwrap();
    let size = ((FRAME.0 * near) as u32, (FRAME.1 * near) as u32);
    stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
    stage.SetClip(&s.a.gfx.compositor.CreateInsetClip().unwrap()).unwrap();
    stage.Children().unwrap().InsertAtTop(&root).unwrap();
    // Something lies there from before, so the parcel has its place when the film begins.
    s.fetch("Lettre.pdf", &vec![b' '; 96_000]);
    assert!(s.until(4000, |a| !a.st.arrivals.shelf.items.is_empty()));
    s.a.run_for(900);
    let r = s.parcel().unwrap().0;
    root.SetOffset(Vector3 { X: ((FRAME.0 / 2.0 - r.cx()) * near).round(), Y: ((FRAME.1 / 2.0 - r.cy()) * near).round(), Z: 0.0 }).unwrap();
    s.a.arrival(Arriving::Clear);
    s.a.run_for(900);
    let camera = crate::reel::Camera::new(stage).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create(dir.join("film.raw")).unwrap());
    let (mut last, mut known) = (-100.0, vec![]);
    let stays = r;
    let mut roll = |s: &mut Set, ms: u64| {
        assert!(s.parcel().is_none_or(|p| p.0 == stays), "something else moves the bar: {:?}", s.parcel());
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let mut frames = vec![];
            camera.roll(10, &mut frames, || s.a.run_for(3)).unwrap();
            if let (Some(t), Some(w)) = (camera.now(), way(s)) {
                known.push((t, w.glide.at(Instant::now()), w.said, w.ends.is_some(), w.over.is_some()));
            }
            for f in frames.into_iter().filter(|f| f.px.len() == (size.0 * size.1 * 4) as usize) {
                if f.ms - last >= 15.0 {
                    last = f.ms;
                    out.write_all(&f.ms.to_le_bytes()).unwrap();
                    out.write_all(&f.px).unwrap();
                }
            }
        }
    };
    let go = |s: &mut Set, roll: &mut dyn FnMut(&mut Set, u64), name: &str, all: &[(u8, u64)]| {
        let g = Grows::new(s, name);
        for (p, ms) in all {
            step(s, &g, *p);
            roll(s, *ms);
        }
        g
    };
    let end = |s: &mut Set, roll: &mut dyn FnMut(&mut Set, u64), g: Grows| {
        g.end();
        roll(s, 150);
        s.browser(EDGE, 7001, None);
        roll(s, 2900);
    };
    match of.as_str() {
        "steady" => {
            let all: Vec<_> = (0..=100).map(|p| (p, if p < 3 { 700 } else { 90 })).collect();
            let g = go(&mut s, &mut roll, "Synthé gypsy.zip", &all);
            end(&mut s, &mut roll, g);
        }
        "jumps" => {
            let g = go(&mut s, &mut roll, "Film de famille.mp4", &[(4, 2600), (11, 1300), (38, 1300), (42, 900), (81, 1300), (88, 900), (100, 400)]);
            end(&mut s, &mut roll, g);
        }
        "quick" => {
            let g = go(&mut s, &mut roll, "Billets.pdf", &[(2, 2300), (30, 120), (70, 120), (100, 60)]);
            end(&mut s, &mut roll, g);
        }
        "paused" => {
            let mut all = vec![(5, 2300)];
            all.extend((6..46).map(|p| (p, 60)));
            let g = go(&mut s, &mut roll, "Album photo.zip", &all);
            for (kind, p, ms) in [(Kind::Paused, 46, 1700), (Kind::Running, 52, 1300), (Kind::Failed, 60, 2000)] {
                s.browser(EDGE, 7001, Some((kind, p)));
                roll(&mut s, ms);
            }
            // Thrown away.
            let part = g.part.clone();
            drop(g);
            std::fs::remove_file(part).unwrap();
            s.browser(EDGE, 7001, None);
            roll(&mut s, 1600);
        }
        "several" => {
            let two = Grows::new(&s, "Bail.pdf");
            two.to(4_000_000);
            let g = go(&mut s, &mut roll, "Vacances.zip", &[(3, 2500), (9, 600), (17, 600), (25, 600), (33, 600)]);
            two.end();
            s.browser(EDGE, 7001, Some((Kind::Running, 40)));
            roll(&mut s, 1500);
            for p in [55, 70, 85, 100] {
                step(&mut s, &g, p);
                roll(&mut s, 700);
            }
            end(&mut s, &mut roll, g);
        }
        // Over the letters that reach down the furthest.
        "letters" => {
            let g = go(&mut s, &mut roll, "Synthé gypsy.zip", &[(2, 2600), (15, 900), (17, 900), (20, 900), (36, 900), (45, 900)]);
            end(&mut s, &mut roll, g);
        }
        // It rests at each of them, to be laid beside a drawing.
        "rests" => {
            let g = go(&mut s, &mut roll, "lac-d-annecy.jpg", &[(0, 3100), (15, 1900), (50, 1900), (80, 1900), (100, 2100)]);
            end(&mut s, &mut roll, g);
        }
        _ => panic!("no such film"),
    }
    out.flush().unwrap();
    std::fs::write(dir.join("film.json"), serde_json::json!({ "size": size, "k": near, "known": known, "light": light }).to_string()).unwrap();
}
