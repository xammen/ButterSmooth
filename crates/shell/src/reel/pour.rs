// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The very first opening, as the compositor shows it. `SMOOTH_FILM_ONLY` picks films by their whole names, and `<name>.raw` has a
//! frame about every sixtieth of a second.
use super::coming::clock;
use super::*;
use crate::overlay::Show;
use smooth_core::config::BarStyle;
use smooth_core::pour::{self, BARE, OVER, SKIPS};

/// Name, how large everything is, the screen, whether a window reaches the edge, after how many seconds somebody skips it, and what else
/// is different.
type Case = (&'static str, f32, (i32, i32), bool, Option<f32>, fn(&mut State));

pub(super) fn bar() -> State {
    let mut st = crate::render::demo(true, None, Some(smooth_core::color::BUTTER));
    crate::render::pick(&mut st, "dock").unwrap();
    st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
    st.track.as_mut().unwrap().playing = false;
    (st.code, st.attention) = (None, Default::default());
    for id in st.tasks.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
        let p = crate::icons::load(&id, None);
        st.icons.borrow_mut().insert(id, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
    }
    st
}
/// The least of what covers this part of a picture. At the edge the bar is larger than the screen, and in islands there is no such part.
fn least(f: &Frame, wide: usize, r: Rect) -> u8 {
    let rows = r.y as usize..(r.bottom() as usize).min(f.px.len() / 4 / wide);
    rows.flat_map(|y| (r.x as usize..(r.right() as usize).min(wide)).map(move |x| f.px[(y * wide + x) * 4 + 3])).min().unwrap_or(255)
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn the_very_first_opening() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    let cases: [Case; 8] = [
        ("pour", 1.0, (1920, 1080), false, None, |_| ()),
        ("pour-150", 1.5, (2560, 1440), false, None, |_| ()),
        ("pour-125", 1.25, (1920, 1080), false, None, |_| ()),
        ("pour-docked", 1.0, (1920, 1080), true, None, |_| ()),
        ("pour-islands", 1.0, (1920, 1080), false, None, |st| st.cfg.bar.style = BarStyle::Islands),
        ("pour-skip-early", 1.0, (1920, 1080), false, Some(0.8), |_| ()),
        ("pour-skip", 1.0, (1920, 1080), false, Some(2.2), |_| ()),
        ("pour-skip-late", 1.0, (1920, 1080), false, Some(4.5), |_| ()),
    ];
    for (name, k, screen, docked, skip, change) in cases {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !o.split(',').any(|o| o == name)) {
            continue;
        }
        let mut st = bar();
        change(&mut st);
        let high = (260.0 * k).round();
        let wide = if docked { screen.0 as f32 } else { (screen.0 as f32).min(1300.0 * k).round() };
        let off = ((screen.0 as f32 - wide) / 2.0).round();
        let mut set = Set::part(st, k, screen, rect(off, screen.1 as f32 - high, wide, high)).unwrap();
        set.o.join_edge(docked);
        set.o.comes(Show::Over, 48.0 * k, Duration::ZERO);
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        let mut film = vec![];
        set.roll(400, &mut film).unwrap();
        // Before it begins there is nothing of it, and nothing of the bar.
        let bed = set.o.bed(&set.st).expect("it cannot be shown here");
        assert!(film.last().is_none_or(|f| f.px.iter().all(|v| *v == 0)), "{name}: something is seen too soon");
        let ground = set.st.pal.solid;
        let s = pour::sheet(bed.bed, |c| if c == b'k' { Some(ground) } else { crate::logo::butter(c as char) });
        let picture = Bitmap::new(s.w as u32, s.h as u32, s.bgra);
        film.clear();
        let since = Instant::now();
        set.o.pour(&set.st, set.motion, bed, &picture, &s.at).unwrap();
        println!("== {name}: {:?}, {} pictures on {}x{}, handed over in {:.1} ms", bed.bed, s.at.len(), s.w, s.h, since.elapsed().as_secs_f64() * 1000.0);
        let t0 = clock();
        let zero = |set: &Set| (t0 - set.camera.since.get().unwrap_or_default() as f64 / 1e4) as f32;
        let mut roll = |set: &mut Set, until: f32| {
            while ((clock() - t0) / 1000.0) < until as f64 {
                let mut some = vec![];
                set.roll(15, &mut some).unwrap();
                film.extend(some.pop());
            }
        };
        let end = skip.unwrap_or(OVER);
        roll(&mut set, end);
        if skip.is_some() {
            set.o.stop_pouring(Duration::from_secs_f32(SKIPS)).unwrap();
            roll(&mut set, end + SKIPS + 0.02);
        }
        set.o.poured(&set.st);
        roll(&mut set, end + 0.9);
        assert!(!set.o.pours());
        let zero = zero(&set);
        film.iter_mut().for_each(|f| f.ms -= zero);
        // Where the bar is, nothing shines through any more: neither when the butter goes, nor when it is skipped.
        let inside = set.o.bar_rect().inset(10.0 * k, 3.0 * k).offset(-off, high - screen.1 as f32);
        let bare = skip.map_or(BARE + 0.02, |t| t + SKIPS + 0.03);
        let (mut worst, mut at) = (255, 0.0);
        for f in film.iter().filter(|f| f.ms > bare * 1000.0) {
            let l = least(f, wide as usize, inside);
            if l < worst {
                (worst, at) = (l, f.ms);
            }
        }
        println!("   {} frames, the bar covers at least {worst} (at {at:.0} ms)", film.len());
        if let Some(t) = skip {
            // It is over in 200 ms, and nothing is left of it but the bar.
            let last = film.last().unwrap();
            let still = film.iter().find(|f| f.px == last.px).unwrap().ms;
            println!("   skipped at {:.0} ms, the last change at {still:.0} ms", t * 1000.0);
        }
        super::news::raw_of(name, &film, (wide as i32, high as i32));
        if set.st.cfg.bar.dock() {
            assert!(worst >= 250, "{name}: something shines through at {at:.0} ms");
        }
    }
}

/// All that somebody new sees, in one go: the butter, and then every question with an answer to each. `first.raw` has the times of the music
/// in `first.f32` (48 kHz, two channels, one after the other in turns).
#[test]
#[ignore = "needs a desktop; writes films"]
fn from_the_butter_to_the_last_question() {
    use smooth_core::tour::{choose, put, Choice, Moment};
    use std::io::Write;
    let Some(dir) = std::env::var_os("SMOOTH_FILM").map(std::path::PathBuf::from) else { return };
    on_stage();
    smooth_core::i18n::set_language("fr");
    let mut st = bar();
    crate::render::pick(&mut st, "welcome0").unwrap();
    // The day of somebody new: a bar as it comes, and nothing that is connected.
    (st.track, st.cover) = (None, None);
    let asked = st.tour.take().unwrap();
    // One that was just downloaded, and it is the same hour on every clock.
    st.adrift = true;
    crate::clock::pretend(st.now.rem_euclid(86400) as f64);
    choose(&mut st.cfg.bar, &st.plugs.clone(), Choice::Same);
    let (screen, wide, high) = ((1920, 1080), 1920, 1080);
    let off = (screen.0 - wide) as f32 / 2.0;
    let mut set = Set::part(st, 1.0, screen, rect(off, (screen.1 - high) as f32, wide as f32, high as f32)).unwrap();
    set.o.comes(Show::Over, 48.0, Duration::ZERO);
    set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
    set.roll(std::env::var("RESTS").map_or(400, |v| v.parse().unwrap()), &mut vec![]).unwrap();
    let bed = set.o.bed(&set.st).unwrap();
    let ground = set.st.pal.solid;
    let s = pour::sheet(bed.bed, |c| if c == b'k' { Some(ground) } else { crate::logo::butter(c as char) });
    let before = clock();
    set.o.pour(&set.st, set.motion, bed, &Bitmap::new(s.w as u32, s.h as u32, s.bgra), &s.at).unwrap();
    let t0 = clock();
    println!("== handed over in {:.0} ms", t0 - before);
    // It is long: a part of it is written away before the next one is filmed.
    let mut file = std::io::BufWriter::new(std::fs::File::create(dir.join("first.raw")).unwrap());
    file.write_all(&[wide as u32, high as u32, 0].map(u32::to_le_bytes).concat()).unwrap();
    let mut many = 0u32;
    let mut roll = |set: &mut Set, until: f64| {
        while clock() - t0 < until {
            let mut some = vec![];
            set.roll(15, &mut some).unwrap();
            let zero = t0 - set.camera.since.get().unwrap_or_default() as f64 / 1e4;
            if let Some(f) = some.pop() {
                file.write_all(&((f.ms as f64 - zero) as f32).to_le_bytes()).unwrap();
                file.write_all(&f.px).unwrap();
                many += 1;
            }
        }
    };
    let shown = |set: &Set| {
        let start = set.o.island(Island::Start).or(set.o.island(Island::Apps)).unwrap();
        set.st.tour.map(|t| Panel { what: What::Welcome(t.at as u8), monitor: 1, from: rect(start.x, start.y, start.h, start.h) })
    };
    // Its pictures are made while the name stands there, and it rises around that. See `first.rs`.
    let mut at = 3000.0;
    roll(&mut set, at);
    while set.o.warms(&set.st) {
        at += 60.0;
        roll(&mut set, at);
    }
    at = 6050.0;
    let wear = |st: &mut State, id: &str| crate::render::dress(st, Some(id), id != "paper");
    type Step<'a> = (f64, Box<dyn Fn(&mut State) + 'a>);
    let to = |m: Moment| move |st: &mut State| st.tour.iter_mut().for_each(|t| t.at = m);
    let answers: Vec<Step> = vec![
        (0.0, Box::new(|st| st.tour = Some(Tour { at: Moment::Install, ..asked }))),
        (
            3000.0,
            Box::new(|st| {
                // The installed copy has taken over.
                st.adrift = false;
                st.tour.iter_mut().for_each(|t| (t.fresh, t.opened, t.file) = (true, true, Leftover::There));
            }),
        ),
        (2600.0, Box::new(|st| st.tour.iter_mut().for_each(|t| t.file = Leftover::Going))),
        (500.0, Box::new(|st| st.tour.iter_mut().for_each(|t| t.file = Leftover::None))),
        (1000.0, Box::new(to(Moment::Style))),
        (2600.0, Box::new(|st| wear(st, "lime"))),
        (1500.0, Box::new(|st| wear(st, "paper"))),
        (1700.0, Box::new(|st| wear(st, "butter"))),
        (1500.0, Box::new(to(Moment::Clock))),
        (1800.0, Box::new(|st| st.cfg.home.face = smooth_core::config::Face::Fill)),
        (1500.0, Box::new(to(Moment::Widgets))),
        (2200.0, Box::new(|st| put(&mut st.cfg.bar, Island::Mail, true))),
        (900.0, Box::new(|st| put(&mut st.cfg.bar, Island::Cpu, true))),
        (1000.0, Box::new(|st| put(&mut st.cfg.bar, Island::Memory, true))),
        (1600.0, Box::new(to(Moment::Music))),
        (1600.0, Box::new(|st| st.tour.iter_mut().for_each(|t| t.source = Some(0)))),
        (2600.0, Box::new(to(Moment::Extras))),
        (700.0, Box::new(|st| st.tour.iter_mut().for_each(|t| (t.copied, t.fired) = (true, true)))),
        (2600.0, Box::new(to(Moment::Ready))),
        (3800.0, Box::new(|st| st.tour = None)),
    ];
    for (after, change) in answers {
        at += after;
        roll(&mut set, at);
        if at >= OVER as f64 * 1000.0 && set.o.pours() {
            set.o.poured(&set.st);
        }
        let (worn, had) = (set.st.cfg.look.scheme.clone(), set.st.cfg.bar.row.clone());
        // Where each widget can be clicked before it is.
        let tiles: Vec<(Island, Rect)> = set.o.table_page().map_or(vec![], |s| {
            let put = |a: &Act| if let Act::Tour(crate::state::Go::Put(i, true)) = a { Some(*i) } else { None };
            s.page.out.spots.iter().filter_map(|x| Some((put(&x.act)?, x.r.offset(s.rect.x, s.rect.y)))).collect()
        });
        change(&mut set.st);
        if set.st.cfg.look.scheme != worn {
            // As `App::recolour` does it: the butter first, and the bar when that has reached it.
            set.o.pours_over(&set.st, set.motion, topic::ALL).unwrap();
            at += crate::overlay::reaches(&set.st) as f64;
            roll(&mut set, at);
            let time = set.motion.frame(220);
            set.o.restyle(&set.st, set.motion, true, None, time).unwrap();
        }
        if set.st.tour.is_none() {
            set.o.cheers();
        }
        let all = Shown { panel: shown(&set), ..Default::default() };
        set.o.refresh(&set.st, set.motion, &all, topic::ALL).unwrap();
        for (i, from) in tiles.into_iter().filter(|(i, _)| set.st.cfg.bar.row.has(*i) && !had.has(*i)) {
            set.o.drops(&set.st, set.motion, i, from).unwrap();
        }
    }
    roll(&mut set, at + 1500.0);
    drop(roll);
    drop(file);
    let mut file = std::fs::OpenOptions::new().write(true).open(dir.join("first.raw")).unwrap();
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(8)).unwrap();
    file.write_all(&many.to_le_bytes()).unwrap();
    let [l, r] = smooth_core::score::play();
    let both: Vec<u8> = l.iter().zip(&r).flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()].concat()).collect();
    std::fs::write(dir.join("first.f32"), both).unwrap();
    println!("== {many} frames, {:.1} s", (at + 1500.0) / 1000.0);
}
