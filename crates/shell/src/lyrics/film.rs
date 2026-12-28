//! The words of a made-up song going by, in the panel and on the bar, filmed off stage at their true speed.
//!
//! `SMOOTH_FILM=<folder> cargo test -p smooth-shell lyrics::film -- --ignored --nocapture` writes the films; `SMOOTH_FILM_ONLY=seek,light` only
//! those, `SMOOTH_FILM_LANG=fr` in French. `docs/entrance/pictures.mjs` makes moving pictures of them.
use super::*;
use crate::overlay::{Panel, Shown};
use crate::reel::{on_stage, Camera, Frame};
use smooth_compose::Gfx;
use smooth_core::color::rgb;
use smooth_core::config::Glass;
use smooth_core::{rect, Rect};
use smooth_motion::{Motion, Style};
use smooth_platform::util::Monitor;
use windows_numerics::{Vector2, Vector3};

struct Set {
    o: Overlay,
    st: State,
    motion: Motion,
    camera: Camera,
    size: (usize, usize),
    /// Where the bar begins.
    bar: usize,
    /// When the line changed last, by the song, and when that was seen to.
    lines: Vec<f64>,
}
const BAR: Slot = Slot::Bar(Island::Music);

impl Set {
    fn new(view: &str, dark: bool, width: Width, motion: Motion) -> Set {
        let mut st = crate::render::demo(dark, None, Some(rgb(0x7fb0ff)));
        crate::render::pick(&mut st, view).unwrap_or_else(|| panic!("no {view}"));
        st.cfg.look.glass = Glass::Solid;
        st.cfg.bar.order = vec![Island::Music];
        st.cfg.bar.resize(Island::Music, width);
        st.look.animations = !motion.reduced;
        let gfx = Gfx::new().unwrap();
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1400, h: 760, scale: 1.0, primary: true };
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        o.refresh(&st, motion, &shown(), topic::ALL).unwrap();
        // The pictures that were missing.
        let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
        for k in wanted {
            let i = crate::icons::load(&k, None).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(k, i);
        }
        o.refresh(&st, motion, &shown(), topic::ALL).unwrap();
        let panel = panel(&o).1;
        let bar = o.island(Island::Music).unwrap();
        let all = [panel, bar];
        let (x, right) = (all.iter().map(|r| r.x).fold(f32::MAX, f32::min) - 14.0, all.iter().map(|r| r.right()).fold(0.0, f32::max) + 14.0);
        let y = panel.y - 14.0;
        let size = ((right - x) as usize, (760.0 - y) as usize);
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3 { X: -x.round(), Y: -y.round(), Z: 0.0 }).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        Set { o, st, motion, camera: Camera::new(stage).unwrap(), size, bar: (bar.y - y) as usize, lines: vec![] }
    }
    /// As the program does it, only that it looks more often than it has to.
    fn roll(&mut self, time: u64, film: &mut Vec<Frame>) {
        let Set { o, st, motion, lines, .. } = self;
        self.camera
            .roll(time, film, || {
                let _ = o.tick(Instant::now());
                let was = st.lyrics.at;
                let now = st.lyrics.now(st.track.as_ref().unwrap());
                if st.lyrics.verses.is_empty() || !st.lyrics.hear(now) {
                    return;
                }
                lines.push(now);
                sing(o, st, *motion);
                let sings = |i: Option<usize>| i.is_some_and(|i| !st.lyrics.verses[i].is_break());
                if sings(was) != sings(st.lyrics.at) {
                    o.refresh(st, *motion, &shown(), topic::MEDIA).unwrap();
                }
            })
            .unwrap();
    }
    fn refresh(&mut self, dirty: u32) {
        let now = self.st.lyrics.now(self.st.track.as_ref().unwrap());
        self.st.lyrics.hear(now);
        self.o.refresh(&self.st, self.motion, &shown(), dirty).unwrap();
        sing(&mut self.o, &self.st, self.motion);
    }
    fn seek(&mut self, to: f64) {
        let t = self.st.track.as_mut().unwrap();
        (t.position, t.at) = (to, Instant::now());
    }
}
fn shown() -> Shown {
    Shown { panel: Some(Panel { what: What::Player, monitor: 1, from: rect(500.0, 700.0, 200.0, 48.0) }), ..Default::default() }
}
fn panel(o: &Overlay) -> (Slot, Rect) {
    [Slot::Sheet, Slot::Pop, BAR].into_iter().find_map(|s| o.surface(s).filter(|f| f.what == What::Player).map(|f| (s, f.rect))).expect("no panel")
}
fn sing(o: &mut Overlay, st: &State, motion: Motion) {
    let slot = panel(o).0;
    o.with(st, motion, slot, |cx, s| s.page.sing(cx, !st.lyrics.by_hand)).unwrap().unwrap();
    o.with(st, motion, BAR, |cx, s| match crate::views::bar::sung(cx.st, &cx.gfx.shared, cx.ctx, s.rect.w, s.rect.h) {
        Some((words, _)) => s.page.say(cx, words).map(|_| ()),
        None => Ok(()),
    });
}
fn scroll(s: &mut Set, by: f32) {
    let slot = panel(&s.o).0;
    s.st.lyrics.by_hand = true;
    s.o.with(&s.st, s.motion, slot, |cx, s| {
        s.page.scroll(cx, &What::Player, by).unwrap();
        s.page.sing(cx, false).unwrap();
    });
}
fn write(s: &Set, name: &str, light: bool, film: &[Frame]) {
    let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
    let mut all = [s.size.0 as u32, s.size.1 as u32, film.len() as u32].map(u32::to_le_bytes).concat();
    for f in film {
        all.extend(f.ms.to_le_bytes());
        all.extend(&f.px);
    }
    let path = std::path::Path::new(&dir).join(name);
    std::fs::write(path.with_extension("raw"), all).unwrap();
    std::fs::write(path.with_extension("json"), format!("{{\"light\":{light},\"ground\":{},\"taskbar\":[[0,0]],\"room\":[[0,0]]}}", if light { "[226,230,235]" } else { "[9,9,11]" })).unwrap();
}
/// The largest part of all change that happens from one picture to the next, and when, in these rows of the picture.
fn jump(s: &Set, film: &[Frame], rows: std::ops::Range<usize>) -> (f32, f32) {
    let w = s.size.0 * 4;
    let part = rows.start * w..rows.end * w;
    let far = |a: &Frame, b: &Frame| a.px[part.clone()].iter().zip(&b.px[part.clone()]).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32;
    let steps: Vec<(f32, f32)> = film.windows(2).map(|f| (far(&f[0], &f[1]), f[1].ms)).collect();
    let way = steps.iter().map(|s| s.0).sum::<f32>().max(1.0);
    steps.into_iter().map(|(d, t)| (d / way, t)).fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a })
}

fn tube(s: &mut Set, f: &mut Vec<Frame>) {
    s.st.lyrics.open = false;
    s.refresh(topic::VIEW);
    s.roll(1500, f);
    s.st.lyrics.open = true;
    s.refresh(topic::VIEW);
    s.roll(3200, f);
    s.st.lyrics.open = false;
    s.refresh(topic::VIEW);
    s.roll(1300, f);
    let words = std::mem::take(&mut s.st.lyrics.words);
    crate::render::tube(&mut s.st, "tube-long").unwrap();
    let c = s.st.cover.as_ref().unwrap().0.clone();
    let mut px = c.bgra.clone();
    px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].rotate_left(1));
    let p = std::sync::Arc::new(smooth_platform::image::Pixels { w: c.w, h: c.h, bgra: px });
    s.st.cover = Some((p.clone(), smooth_compose::Bitmap::new(p.w, p.h, p.bgra.clone()), smooth_core::color::accent(&p.rgba())));
    s.st.lyrics.know(words, 0);
    s.seek(2.0);
    s.refresh(topic::MEDIA);
    s.roll(1600, f);
}

/// The next song, and then three more as fast as somebody can press. The windows follow later.
fn skips(s: &mut Set, f: &mut Vec<Frame>) {
    let first = s.st.cover.as_ref().unwrap().0.clone();
    s.roll(800, f);
    for (i, (title, by, wait)) in
        [("Lanterns", "Ada & the Tidewater Orchestra", 1500), ("Slow Ferry", "Harbour Choir", 280), ("Everything the Harbour Remembers", "Mara", 280), ("Salt", "The Quiet Hours", 1500)]
            .into_iter()
            .enumerate()
    {
        let mut px = first.bgra.clone();
        px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].rotate_left((i + 1) % 3));
        let p = std::sync::Arc::new(smooth_platform::image::Pixels { w: first.w, h: first.h, bgra: px });
        s.st.cover = Some((p.clone(), smooth_compose::Bitmap::new(p.w, p.h, p.bgra.clone()), smooth_core::color::accent(&p.rgba())));
        let t = s.st.track.as_mut().unwrap();
        (t.title, t.artist, t.cover) = (title.into(), by.into(), Some(p));
        s.st.sites.insert((t.app.clone(), title.into()), smooth_core::sites::TUBE);
        s.seek(0.0);
        s.refresh(topic::MEDIA);
        s.roll(wait, f);
    }
}

type Scene = (&'static str, &'static str, bool, Width, Style, fn(&mut Set, &mut Vec<Frame>));
#[test]
#[ignore = "needs a desktop; writes films"]
fn the_words_go_by() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let (calm, dynamic) = (Style::Calm, Style::Springy);
    let on: fn(&mut Set, &mut Vec<Frame>) = |s, f| s.roll(9000, f);
    let brief: fn(&mut Set, &mut Vec<Frame>) = |s, f| s.roll(3000, f);
    let scenes: [Scene; 13] = [
        ("tube-skips", "tube", true, Width::Wide, dynamic, skips),
        // YouTube Music: the song alone, its words, and back; then the next song, from a video.
        ("tube", "tube-lyrics", true, Width::Wide, dynamic, tube),
        ("tube-light", "tube-lyrics", false, Width::Normal, dynamic, tube),
        ("lines", "lyrics-at-46", true, Width::Wide, dynamic, on),
        ("light", "lyrics-home-at-46", false, Width::Normal, dynamic, on),
        ("calm", "lyrics-at-52", true, Width::Normal, calm, brief),
        ("still", "lyrics-at-52", true, Width::Normal, dynamic, brief),
        ("break", "lyrics-at-21", true, Width::Wide, dynamic, |s, f| s.roll(11500, f)),
        // A click on a line further down, and one on the first.
        ("seek", "lyrics-at-15", true, Width::Wide, dynamic, |s, f| {
            s.roll(700, f);
            for to in [35.3, 6.1] {
                s.seek(to);
                s.st.lyrics.at = None;
                s.refresh(topic::MEDIA);
                s.roll(1400, f);
            }
        }),
        // The wheel, and back to the song.
        ("hand", "lyrics-at-54", true, Width::Wide, dynamic, |s, f| {
            s.roll(500, f);
            for _ in 0..4 {
                scroll(s, 90.0);
                s.roll(60, f);
            }
            s.roll(1200, f);
            s.st.lyrics.by_hand = false;
            sing(&mut s.o, &s.st, s.motion);
            s.roll(1500, f);
        }),
        // They have been looked for, and there they are.
        ("found", "lyrics-at-54", true, Width::Wide, dynamic, |s, f| {
            s.roll(500, f);
            let words = std::mem::take(&mut s.st.lyrics.words);
            s.st.lyrics.know(Words::None, 0);
            s.st.lyrics.stage = Stage::Long;
            s.refresh(topic::MEDIA);
            s.roll(1200, f);
            s.st.lyrics.know(words, 0);
            s.refresh(topic::MEDIA);
            s.roll(1500, f);
        }),
        // From the playlists to the words and back.
        ("door", "lyrics-at-54", true, Width::Wide, dynamic, |s, f| {
            s.roll(500, f);
            for open in [false, true] {
                s.st.lyrics.open = open;
                s.refresh(topic::VIEW);
                s.roll(1100, f);
            }
        }),
        ("scripts", "lyrics-scripts-at-60", true, Width::Normal, dynamic, on),
    ];
    let only = std::env::var("SMOOTH_FILM_ONLY").unwrap_or_default();
    let mut wrong = vec![];
    for (name, view, dark, width, style, play) in scenes {
        if !only.is_empty() && !only.split(',').any(|o| name == o) {
            continue;
        }
        let mut s = Set::new(view, dark, width, Motion { style, reduced: name == "still", ..Default::default() });
        let mut film = vec![];
        // It comes on, and then the song begins where it was meant to.
        let at = s.st.track.as_ref().unwrap().position;
        s.st.track.as_mut().unwrap().playing = false;
        s.roll(1100, &mut film);
        film.drain(..film.len().saturating_sub(1));
        s.st.track.as_mut().unwrap().playing = true;
        s.seek(at);
        s.refresh(topic::MEDIA);
        s.lines.clear();
        play(&mut s, &mut film);
        let t = film.get(1).map_or(0.0, |f| f.ms);
        film.iter_mut().for_each(|f| f.ms -= t);
        write(&s, name, !dark, &film);
        let (up, low) = (jump(&s, &film, 0..s.bar), jump(&s, &film, s.bar..s.size.1));
        let late: Vec<i32> = s.lines.iter().map(|t| ((t - s.st.lyrics.verses.iter().map(|v| v.at).filter(|a| a <= t).fold(0.0, f64::max)) * 1000.0) as i32).collect();
        println!(
            "{name}: {} pictures of {}×{}, the largest step {:.3} at {:.0} ms in the panel, {:.3} at {:.0} ms on the bar; lines came {late:?} ms after their time",
            film.len(),
            s.size.0,
            s.size.1,
            up.0,
            up.1,
            low.0,
            low.1
        );
        // On the bar a single line is most of what changes at all, so there it takes several to tell.
        if name != "still" && (up.0 > 0.2 || (s.lines.len() > 2 && low.0 > 0.2)) {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "something jumps: {wrong:?}");
}
