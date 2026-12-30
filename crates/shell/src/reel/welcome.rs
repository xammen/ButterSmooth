// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The welcome with its ground, its butter and the bar, as the compositor shows it. `SMOOTH_SHOTS` says which pages, each as
//! `<page>:<language>:<theme>:<width>x<height>:<scale>`, with the page as in `render.rs` ("welcome" without that word).
use super::*;

#[test]
#[ignore = "needs a desktop; writes pictures"]
fn pages_of_the_welcome() {
    let (Ok(dir), Ok(shots)) = (std::env::var("SMOOTH_FILM"), std::env::var("SMOOTH_SHOTS")) else { return };
    on_stage();
    for shot in shots.split_whitespace() {
        let p: Vec<&str> = shot.split(':').collect();
        let [page, lang, theme, size, scale] = p[..] else { panic!("{shot}") };
        smooth_core::i18n::set_language(lang);
        let (w, h) = size.split_once('x').unwrap();
        let screen: (i32, i32) = (w.parse().unwrap(), h.parse().unwrap());
        let mut st = super::pour::bar();
        crate::render::pick(&mut st, &format!("welcome{page}")).unwrap();
        crate::render::dress(&mut st, Some(theme), !matches!(theme, "paper" | "frost"));
        if let Some(p) = std::env::var("SMOOTH_WALL").ok().and_then(|w| smooth_platform::image::load(&w, 1920).ok()) {
            st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
        }
        (st.main, st.monitor, st.clock_set) = (1, 1, 0);
        crate::clock::pretend(st.now.rem_euclid(86400) as f64);
        let k: f32 = scale.parse().unwrap();
        let mut set = Set::part(st, k, screen, rect(0.0, 0.0, screen.0 as f32, screen.1 as f32)).unwrap();
        set.motion.reduced = std::env::var_os("SMOOTH_STILL").is_some();
        let tour = set.st.tour.take();
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        set.roll(300, &mut vec![]).unwrap();
        set.st.tour = tour;
        let mut film = vec![];
        for wait in [1500, 900] {
            set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
            set.o.fill_in(&set.st, set.motion).unwrap();
            set.roll(wait, &mut film).unwrap();
            film.drain(..film.len().saturating_sub(1));
        }
        let mut f = film.pop().expect("nothing was seen");
        f.px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        let name = format!("{page}-{lang}-{theme}-{w}-{}.png", (k * 100.0) as i32);
        smooth_platform::image::save_png(&std::path::Path::new(&dir).join(name), &Pixels { w: screen.0 as u32, h: screen.1 as u32, bgra: f.px }).unwrap();
    }
}

/// How long the thread works for each thing somebody can do there, and how far apart the pictures of the compositor are meanwhile.
/// `SMOOTH_SHOTS`: the screen, as `2560x1440:1.25`.
#[test]
#[ignore = "needs a desktop; measures"]
fn what_each_step_costs() {
    use smooth_core::config::Face;
    use smooth_core::tour::{put, Moment};
    let Ok(on) = std::env::var("SMOOTH_SHOTS") else { return };
    on_stage();
    smooth_core::i18n::set_language("fr");
    let (size, k) = on.split_once(':').unwrap();
    let (w, h) = size.split_once('x').unwrap();
    let screen: (i32, i32) = (w.parse().unwrap(), h.parse().unwrap());
    let mut st = super::pour::bar();
    crate::render::pick(&mut st, "welcome0").unwrap();
    crate::render::dress(&mut st, Some("butter"), true);
    (st.main, st.monitor) = (1, 1);
    let mut set = Set::part(st, k.parse().unwrap(), screen, rect(0.0, 0.0, screen.0 as f32, screen.1 as f32)).unwrap();
    // By itself the camera takes sixty pictures a second at most.
    let _ = set.camera.session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: 10_000 });
    // Something in the corner always moves, so that a picture that is missing was missed.
    let stage = set.camera._stage.clone();
    let c = stage.Compositor().unwrap();
    let dot = c.CreateSpriteVisual().unwrap();
    dot.SetSize(windows_numerics::Vector2 { X: 6.0, Y: 6.0 }).unwrap();
    dot.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 128, G: 128, B: 128 }).unwrap()).unwrap();
    stage.Children().unwrap().InsertAtTop(&dot).unwrap();
    let a = c.CreateScalarKeyFrameAnimation().unwrap();
    a.InsertKeyFrameWithEasingFunction(1.0, 4000.0, &c.CreateLinearEasingFunction().unwrap()).unwrap();
    a.SetDuration(windows::Foundation::TimeSpan { Duration: 600_000_000 }).unwrap();
    dot.StartAnimation(windows_core::h!("Offset.Y"), &a).unwrap();
    let tour = set.st.tour.take();
    set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
    set.roll(600, &mut vec![]).unwrap();
    type Step<'a> = (&'static str, bool, Box<dyn Fn(&mut State) + 'a>);
    let to = |m: Moment| move |st: &mut State| st.tour.iter_mut().for_each(|t| (t.at, t.size) = (m, None));
    let wear = |id: &'static str| move |st: &mut State| crate::render::dress(st, Some(id), id != "paper");
    let steps: Vec<Step> = vec![
        ("nothing", false, Box::new(|_| {})),
        ("nothing", false, Box::new(|_| {})),
        ("it opens", false, Box::new(|st| st.tour = tour)),
        ("lime", true, Box::new(wear("lime"))),
        ("paper", true, Box::new(wear("paper"))),
        ("butter", true, Box::new(wear("butter"))),
        ("clock", false, Box::new(to(Moment::Clock))),
        ("another face", false, Box::new(|st| st.cfg.home.face = Face::Ring)),
        ("and another", false, Box::new(|st| st.cfg.home.face = Face::Fill)),
        ("widgets", false, Box::new(to(Moment::Widgets))),
        ("mail", false, Box::new(|st| put(&mut st.cfg.bar, Island::Mail, true))),
        ("all of them", false, Box::new(|st| st.tour.as_mut().unwrap().more = true)),
        ("music", false, Box::new(to(Moment::Music))),
        ("a source", false, Box::new(|st| st.tour.as_mut().unwrap().source = Some(0))),
        ("extras", false, Box::new(to(Moment::Extras))),
        ("code and popper", false, Box::new(|st| st.tour.iter_mut().for_each(|t| (t.copied, t.fired) = (true, true)))),
        ("the end", false, Box::new(to(Moment::Ready))),
        ("it is over", false, Box::new(|st| st.tour = None)),
        ("nothing", false, Box::new(|_| {})),
    ];
    println!("{:18}{:>9}{:>9}{:>9}   pictures: how many, median, worst, over 8 ms, over 5 ms", "", "first", "tried", "bars");
    let mut all = vec![];
    for (name, pours, change) in steps {
        if name == "it opens" {
            let mut most = 0.0f64;
            loop {
                let since = Instant::now();
                let more = set.o.warms(&set.st);
                most = most.max(since.elapsed().as_secs_f64() * 1000.0);
                if !more {
                    break;
                }
            }
            println!("the most one thing takes beforehand: {most:.1}");
        }
        if name == "clock" {
            // As it is done while somebody looks at the themes.
            let mut most = 0.0f64;
            loop {
                let since = Instant::now();
                let more = set.o.prepares(&set.st);
                most = most.max(since.elapsed().as_secs_f64() * 1000.0);
                if !more {
                    break;
                }
            }
            println!("the most one clock takes beforehand: {most:.1}");
        }
        change(&mut set.st);
        let since = Instant::now();
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        if pours {
            set.o.pours_over(&set.st, set.motion, topic::ALL).unwrap();
        } else {
            set.o.refresh(&set.st, set.motion, &Shown::default(), topic::VIEW | topic::PLACES).unwrap();
        }
        let first = ms(since);
        pump();
        set.o.fill_in(&set.st, set.motion).unwrap();
        let mut bars = 0.0;
        let mut seen = vec![];
        let (begun, mut dressed) = (Instant::now(), !pours);
        let mut tried = 0.0f64;
        while begun.elapsed() < Duration::from_millis(900) {
            pump();
            let _ = set.o.tick(Instant::now());
            if pours && !dressed && begun.elapsed() > Duration::from_millis(60) {
                let since = Instant::now();
                if set.o.rehearses(&set.st, set.motion) {
                    tried = tried.max(ms(since));
                }
            }
            if !dressed && begun.elapsed() >= Duration::from_millis(crate::overlay::reaches(&set.st) as u64) {
                let since = Instant::now();
                set.o.restyle(&set.st, set.motion, true, None, set.motion.frame(220)).unwrap();
                set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
                (dressed, bars) = (true, ms(since));
            }
            while let Ok(f) = set.camera.pool.TryGetNextFrame() {
                seen.push(f.SystemRelativeTime().unwrap().Duration as f64 / 1e4);
                let _ = f.Close();
            }
            std::thread::sleep(Duration::from_micros(500));
        }
        // Later on nothing may move any more, and then there are no pictures.
        let from = seen.first().copied().unwrap_or(0.0);
        let mut gaps: Vec<f64> = seen.windows(2).filter(|w| w[1] - from < 420.0).map(|w| w[1] - w[0]).collect();
        gaps.sort_by(f64::total_cmp);
        let many = gaps.iter().filter(|g| **g > 8.0).count();
        let missed = gaps.iter().filter(|g| **g > 5.0).count();
        println!("{name:18}{first:9.1}{tried:9.1}{bars:9.1}   {:4} {:6.2} {:6.2} {many:4} {missed:4}", gaps.len(), gaps.get(gaps.len() / 2).unwrap_or(&0.0), gaps.last().unwrap_or(&0.0));
        all.extend(gaps);
    }
    all.sort_by(f64::total_cmp);
    println!(
        "all: {} pictures, median {:.2} ms, worst {:.2} ms, {} over 8 ms, {} over 5 ms",
        all.len(),
        all[all.len() / 2],
        all.last().unwrap(),
        all.iter().filter(|g| **g > 8.0).count(),
        all.iter().filter(|g| **g > 5.0).count()
    );
}

/// The panel and the bar are one body, in every picture of every spring: above the edge of the bar nothing shines through between the first
/// and the last pixel of it, it only gets wider downwards, and right at the edge there is no line. `SMOOTH_SHOTS`: `<scale>:<theme>`, each
/// for itself, and all of the scales Windows offers without it. `SMOOTH_FILM`: the corner enlarged, one picture after the other.
#[test]
#[ignore = "needs a desktop"]
fn the_panel_and_the_bar_are_one() {
    use smooth_core::tour::Moment;
    on_stage();
    let all = std::env::var("SMOOTH_SHOTS").unwrap_or("1:butter 1.25:paper 1.5:onyx 1.75:frost 2:butter".into());
    for one in all.split_whitespace() {
        let (k, theme) = one.split_once(':').unwrap();
        let k: f32 = k.parse().unwrap();
        let mut st = super::pour::bar();
        crate::render::pick(&mut st, "welcome0").unwrap();
        crate::render::dress(&mut st, Some(theme), !matches!(theme, "paper" | "frost"));
        (st.main, st.monitor) = (1, 1);
        let (w, h) = ((1500.0 * k) as i32, (820.0 * k) as i32);
        let (above, tall) = ((40.0 * k) as usize, (110.0 * k) as i32);
        let mut set = Set::part(st, k, (w, h), rect(0.0, (h - tall) as f32, w as f32, tall as f32)).unwrap();
        let tour = set.st.tour.take();
        set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
        set.roll(700, &mut vec![]).unwrap();
        let edge = set.o.bar_rect().y.round() as usize - (h - tall) as usize;
        let ground = set.st.pal.solid;
        let to = |m: Moment| move |st: &mut State| st.tour.iter_mut().for_each(|t| t.at = m);
        type Step<'a> = (&'static str, u64, Box<dyn Fn(&mut State) + 'a>);
        let steps: Vec<Step> = vec![
            ("opens", 700, Box::new(|st| st.tour = tour)),
            ("clock", 600, Box::new(to(Moment::Clock))),
            ("music", 600, Box::new(to(Moment::Music))),
            ("source", 600, Box::new(|st| st.tour.as_mut().unwrap().source = Some(0))),
            ("end", 160, Box::new(to(Moment::Ready))),
            ("back", 600, Box::new(to(Moment::Extras))),
            ("shuts", 700, Box::new(|st| st.tour = None)),
        ];
        let (mut many, mut wrong, mut picked) = (0, vec![], vec![]);
        for (name, time, change) in steps {
            change(&mut set.st);
            set.o.refresh(&set.st, set.motion, &Shown::default(), topic::ALL).unwrap();
            set.o.alone_with_the_bar();
            let mut film = vec![];
            set.roll(time, &mut film).unwrap();
            for (n, f) in film.iter().enumerate() {
                many += 1;
                let row = |y: usize| f.px[y * w as usize * 4..(y + 1) * w as usize * 4].as_chunks::<4>().0;
                let full = |p: &[u8; 4]| p[3] >= 250;
                let mut last: Option<(usize, usize)> = None;
                for y in edge - above..edge {
                    let r = row(y);
                    let (Some(a), Some(b)) = (r.iter().position(full), r.iter().rposition(full)) else { continue };
                    if b - a < (200.0 * k) as usize {
                        continue;
                    }
                    if let Some(x) = r[a..=b].iter().position(|p| !full(p)) {
                        wrong.push(format!("{name} {n}: a hole at {},{y}", a + x));
                    }
                    if last.is_some_and(|(c, d)| a > c + 1 || b + 1 < d) {
                        wrong.push(format!("{name} {n}: {y} is narrower, {a}..{b} after {last:?}"));
                    }
                    last = Some((a, b));
                }
                // Neither the rim of the one nor that of the other goes through it.
                let stands = row(edge - (6.0 * k) as usize).iter().filter(|p| full(p)).count() > (200.0 * k) as usize;
                if let Some((a, b)) = last.filter(|_| stands) {
                    let far = |p: &[u8; 4]| [(p[2], ground.r), (p[1], ground.g), (p[0], ground.b)].iter().any(|(a, b)| (*a as f32 - b * 255.0).abs() > 3.0);
                    let m = (16.0 * k) as usize;
                    for y in edge - 2..edge + 2 {
                        let odd = row(y)[(a + m).min(b)..b.saturating_sub(m).max((a + m).min(b))].iter().filter(|p| far(p)).count();
                        if odd > (70.0 * k) as usize {
                            wrong.push(format!("{name} {n}: a line of {odd} at {}", y as i32 - edge as i32));
                        }
                    }
                    if n % 4 == 1 && picked.len() < 60 {
                        let (cw, ch) = ((34.0 * k) as usize, (34.0 * k) as usize);
                        let x0 = a.saturating_sub((8.0 * k) as usize).min(w as usize - cw);
                        let px: Vec<u8> = ((edge - ch * 2 / 3).min(edge)..edge + ch / 3)
                            .flat_map(|y| {
                                row(y)[x0..x0 + cw]
                                    .iter()
                                    .flat_map(|p| {
                                        let q = 1.0 - p[3] as f32 / 255.0;
                                        [p[0] as f32 + 190.0 * q, p[1] as f32 + 120.0 * q, p[2] as f32 + 200.0 * q, 255.0].map(|v| v as u8)
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .collect();
                        picked.push((cw, px.len() / 4 / cw, px));
                    }
                }
            }
        }
        if let (Ok(dir), Some((cw, ch, _))) = (std::env::var("SMOOTH_FILM"), picked.first().cloned()) {
            let (cols, up) = (12, 4);
            let (pw, ph) = ((cw + 1) * up * cols, (ch + 1) * up * picked.len().div_ceil(cols));
            let mut bgra = vec![255u8; pw * ph * 4];
            for (i, (_, _, px)) in picked.iter().enumerate() {
                for y in 0..ch * up {
                    for x in 0..cw * up {
                        let to = ((i / cols * (ch + 1) * up + y) * pw + i % cols * (cw + 1) * up + x) * 4;
                        bgra[to..to + 4].copy_from_slice(&px[(y / up * cw + x / up) * 4..][..4]);
                    }
                }
            }
            smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("joint-{theme}-{k}.png")), &Pixels { w: pw as u32, h: ph as u32, bgra }).unwrap();
        }
        println!("== {one}: {many} pictures, {} wrong", wrong.len());
        wrong.iter().take(12).for_each(|w| println!("   {w}"));
        assert!(many > 100 && wrong.is_empty(), "{one}");
    }
}
