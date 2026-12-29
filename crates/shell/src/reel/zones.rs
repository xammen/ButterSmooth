// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Left, centre and right, as the compositor shows it. `SMOOTH_FILM_ONLY` picks films by their names.
use super::*;
use smooth_core::config::BarStyle;
use smooth_core::layout::Placed;
use smooth_core::zones::{Ready, Zone};

const WIDE: (i32, i32) = (1920, 1080);

fn bar(style: BarStyle) -> State {
    let mut st = crate::render::demo(true, None, Some(smooth_core::color::BUTTER));
    crate::render::pick(&mut st, "dock").unwrap();
    st.cfg.bar.style = style;
    st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
    st.track.as_mut().unwrap().playing = false;
    (st.code, st.attention) = (None, Default::default());
    st
}
/// The hand goes from `from` to `to`, and does to the row what `App::drag_island` does.
fn carry(s: &mut Set, film: &mut Vec<Frame>, who: Island, to: f32, time: u64) -> Result<()> {
    let from = s.o.island(who).unwrap().cx();
    let begun = Instant::now();
    loop {
        let t = (begun.elapsed().as_millis() as f32 / time as f32).min(1.0);
        let x = from + (to - from) * t * t * (3.0 - 2.0 * t);
        let row: Vec<_> = s.o.bar.iter().filter(|b| b.0 != Island::Tools).map(|b| Placed { kind: b.0, x: b.1.rect.x, w: b.1.rect.w }).collect();
        let rest: Vec<_> = s.o.resting().iter().map(|b| Placed { kind: b.0, x: b.1.x, w: b.1.w }).collect();
        let was = s.st.cfg.bar.row.clone();
        let zone = was.zone_at(&rest, who, x, s.o.island(who).unwrap().w, s.o.ctx.w);
        let order = was.dropped(&row, who, x, zone);
        if order != was.order || zone != was.zone(who) {
            s.st.cfg.bar.order = order;
            s.st.cfg.bar.stand(who, zone);
        }
        s.st.held = Some(who);
        let shown = Shown { held: Some((who, x)), hand: Some(1), ..Default::default() };
        s.o.refresh(&s.st, s.motion, &shown, topic::PLACES)?;
        s.roll(7, film)?;
        if t >= 1.0 {
            return Ok(());
        }
    }
}
/// The left and the right end of what is solid, all along the bar.
fn runs(f: &Frame, wide: usize, y: usize) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = vec![];
    for x in (0..wide).filter(|x| f.px[(y * wide + x) * 4 + 3] > 250) {
        match all.last_mut().filter(|a| a.1 + 1 >= x) {
            Some(a) => a.1 = x,
            None => all.push((x, x)),
        }
    }
    all.retain(|a| a.1 - a.0 > 40);
    all
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn widgets_go_to_the_side() {
    on_stage();
    smooth_core::i18n::set_language("fr");
    type Do = fn(&mut State);
    let spread: Do = |st| st.cfg.bar.ready(Ready::Spread);
    let windows: Do = |st| st.cfg.bar.ready(Ready::Windows);
    let centre: Do = |st| st.cfg.bar.ready(Ready::Centre);
    let ends: Do = |st| drop(st.tasks.remove(3));
    for (style, name, before, cue) in [
        (BarStyle::Dock, "dock-carried", centre, None),
        (BarStyle::Islands, "islands-carried", centre, None),
        (BarStyle::Dock, "dock-spread", centre, Some(spread)),
        (BarStyle::Dock, "dock-together", spread, Some(centre)),
        (BarStyle::Dock, "dock-windows", spread, Some(windows)),
        (BarStyle::Dock, "dock-app-ends", spread, Some(ends)),
    ] {
        if std::env::var("SMOOTH_FILM_ONLY").is_ok_and(|o| !name.contains(&o)) {
            continue;
        }
        let mut st = bar(style);
        before(&mut st);
        let tall = 130.0;
        let mut s = Set::part(st, 1.0, WIDE, rect(0.0, WIDE.1 as f32 - tall, WIDE.0 as f32, tall)).unwrap();
        let mut film = vec![];
        if let Some(f) = cue {
            film = s.play(&[(30, topic::ALL, Box::new(f))]).unwrap();
        } else {
            s.st.arranging = Some(1);
            // Without the wobble, so every frame is only what the hand does.
            s.st.look.animations = false;
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
            s.roll(900, &mut film).unwrap();
            film.drain(..film.len().saturating_sub(1));
            carry(&mut s, &mut film, Island::Status, 1770.0, 1100).unwrap();
            s.roll(350, &mut film).unwrap();
            assert_eq!(s.st.cfg.bar.zone(Island::Status), Zone::Right);
            s.st.held = None;
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
            s.roll(700, &mut film).unwrap();
            (s.st.arranging, s.st.look.animations) = (None, true);
            s.o.refresh(&s.st, s.motion, &Shown::default(), topic::ALL).unwrap();
            s.roll(700, &mut film).unwrap();
            let t = film.first().map_or(0.0, |f| f.ms);
            film.iter_mut().for_each(|f| f.ms -= t);
        }
        raw(name, &s, &film);
        println!("== {name}, {} frames", film.len());
        let mut was = vec![];
        for f in &film {
            let now = runs(f, WIDE.0 as usize, 118);
            if now != was {
                println!("{:.0}\t{now:?}", f.ms);
                was = now;
            }
        }
    }
}
