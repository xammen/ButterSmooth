// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What happens in the row of copied things, filmed off stage at its true speed, with a made-up history.
//!
//! `SMOOTH_FILM=<folder> SMOOTH_FILM_LANG=fr cargo test -p smooth-shell clips_film -- --ignored --nocapture` writes the films;
//! `docs/entrance/pictures.mjs` makes moving pictures of them. The same test checks that nothing jumps.
use crate::clips::along;
use crate::overlay::{Overlay, Panel, Shown, Slot};
use crate::reel::{on_stage, Camera, Frame};
use crate::state::*;
use crate::views::{clips, topic};
use smooth_compose::Gfx;
use smooth_core::color::rgb;
use smooth_core::config::{Glass, Island};
use smooth_core::edit::TextBox;
use smooth_core::rect;
use smooth_core::stash::{Sort, StashKind};
use smooth_motion::Motion;
use smooth_platform::util::Monitor;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_numerics::{Vector2, Vector3};

struct Set {
    o: Overlay,
    st: State,
    camera: Camera,
    size: (usize, usize),
    film: Vec<Frame>,
}
fn shown() -> Shown {
    Shown { panel: Some(Panel { what: What::Clips, monitor: 1, from: rect(600.0, 750.0, 200.0, 40.0) }), ..Default::default() }
}
impl Set {
    fn new(dark: bool, set: impl FnOnce(&mut State)) -> Set {
        crate::icons::MADE_UP.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut st = crate::render::demo(dark, None, Some(rgb(0x7fb0ff)));
        crate::render::pick(&mut st, "clips-many").unwrap();
        st.cfg.look.glass = Glass::Solid;
        st.cfg.bar.order = vec![Island::Status];
        set(&mut st);
        st.relist();
        st.selected = 0;
        let gfx = Gfx::new().unwrap();
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 2100, h: 1200, scale: 1.5, primary: true };
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        // Again, for the pictures that were missing.
        for _ in 0..3 {
            o.refresh(&st, Motion::default(), &shown(), topic::ALL).unwrap();
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k, None).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
        }
        let panel = [Slot::Sheet, Slot::Pop].iter().find_map(|s| o.surface(*s).filter(|f| f.what == What::Clips).map(|f| f.rect)).expect("no panel");
        let (x, y) = ((panel.x - 14.0) * 1.5, (panel.y - 14.0) * 1.5);
        let size = (((panel.w + 28.0) * 1.5) as usize, ((panel.h + 28.0) * 1.5) as usize);
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3 { X: -x.round(), Y: -y.round(), Z: 0.0 }).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        let mut s = Set { o, st, camera: Camera::new(stage).unwrap(), size, film: vec![] };
        // It comes on; what is filmed begins with it at rest.
        s.roll(1200);
        s.film.drain(..s.film.len().saturating_sub(1));
        s
    }
    fn roll(&mut self, time: u64) {
        let o = &mut self.o;
        self.camera.roll(time, &mut self.film, || _ = o.tick(Instant::now())).unwrap();
    }
    /// One thing done to the list, and what comes of it.
    fn then(&mut self, time: u64, f: impl FnOnce(&mut State)) {
        f(&mut self.st);
        self.o.refresh(&self.st, Motion::default(), &shown(), topic::LISTS | topic::VIEW).unwrap();
        self.roll(time);
    }
    fn last(&self) -> Vec<u8> {
        self.film.last().unwrap().px.clone()
    }
    /// The largest part of all change that happens from one picture to the next.
    fn jump(&self, from: usize) -> f32 {
        let far = |a: &Frame, b: &Frame| a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32;
        let steps: Vec<f32> = self.film[from..].windows(2).map(|f| far(&f[0], &f[1])).collect();
        steps.iter().copied().fold(0.0, f32::max) / steps.iter().sum::<f32>().max(1.0)
    }
    /// What happens in `f`: how many pictures it takes, and the largest step among them.
    fn watch(&mut self, name: &str, f: impl FnOnce(&mut Set)) {
        let from = self.film.len().saturating_sub(1);
        f(self);
        let (n, step) = (self.film.len() - from, self.jump(from));
        println!("{name}: {n} pictures, the largest step {step:.3}");
        assert!(n > 6 && step < 0.45, "{name} jumps: {n} pictures, {step}");
    }
    fn write(&self, name: &str, light: bool) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let mut all = [self.size.0 as u32, self.size.1 as u32, self.film.len() as u32].map(u32::to_le_bytes).concat();
        let start = self.film.get(1).map_or(0.0, |f| f.ms);
        for f in &self.film {
            all.extend((f.ms - start).to_le_bytes());
            all.extend(&f.px);
        }
        let path = std::path::Path::new(&dir).join(name);
        std::fs::write(path.with_extension("raw"), all).unwrap();
        let ground = if light { "[226,230,235]" } else { "[9,9,11]" };
        std::fs::write(path.with_extension("json"), format!("{{\"light\":{light},\"ground\":{ground},\"taskbar\":[[0,0]],\"room\":[[0,0]]}}")).unwrap();
    }
}
fn toggle(n: usize) -> impl FnOnce(&mut State) {
    move |st| st.toggle_pick(st.clips[n])
}
/// As when something is copied while the row is open.
fn arrives(st: &mut State, text: &str) {
    st.stash.push_from(StashKind::Text(text.into()), smooth_platform::util::now(), None, st.stash.items[0].source.clone());
    st.settled = true;
    st.relist();
    st.selected = 0;
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn what_happens_in_the_row() {
    on_stage();
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    let mut s = Set::new(true, |_| {});
    let all = s.st.stash.items.len();
    s.watch("something is copied", |s| s.then(900, |st| arrives(st, "Le train de 8 h 12 est supprimé, je prends le suivant.")));
    s.write("arrives", false);
    let before = s.last();
    s.film.drain(..s.film.len() - 1);
    s.watch("one is deleted", |s| s.then(900, |st| _ = st.take_clips(&[st.clips[2]])));
    s.watch("it comes back", |s| s.then(1000, State::bring_back));
    assert_eq!(s.st.stash.items.len(), all + 1);
    let far = before.iter().zip(s.last()).filter(|(a, b)| a.abs_diff(*b) > 6).count();
    assert!(far < before.len() / 200, "it did not come back to where it was: {far} of {}", before.len());
    s.then(500, toggle(1));
    s.then(500, toggle(3));
    s.watch("two of them are deleted", |s| s.then(900, |st| _ = st.take_clips(&st.picked.clone())));
    s.write("deleted", false);

    // From one end to somewhere in the middle, and another filter.
    let mut s = Set::new(true, |_| {});
    s.watch("three further on", |s| {
        for _ in 0..3 {
            s.st.settled = true;
            s.then(130, |st| st.selected += 1);
        }
        s.then(600, |_| {});
    });
    s.write("steps", false);

    // The panel grows for it, so the picture has to have room for that from the beginning.
    let mut s = Set::new(true, |st| (st.selected, st.closer) = (2, true));
    s.then(700, |st| st.closer = false);
    s.film.drain(..s.film.len() - 1);
    s.watch("one is looked at closer", |s| s.then(800, |st| st.closer = true));
    s.watch("and the next", |s| s.then(700, |st| st.selected = 3));
    s.watch("and no longer", |s| s.then(700, |st| st.closer = false));
    s.write("closer", false);
}

fn many() -> State {
    let mut st = crate::render::demo(true, None, None);
    crate::render::pick(&mut st, "clips-many").unwrap();
    st
}
/// Where the cards are does not matter to these, only which are selected.
#[test]
fn a_range_goes_from_where_it_began() {
    let mut st = many();
    let all = st.clips.clone();
    let from = 0;
    st.pick_to(all[from + 2]);
    assert_eq!(st.picked, all[from..=from + 2], "with nothing selected it begins at the newest");
    st.pick_to(all[1]);
    assert_eq!(st.picked, all[from..=1], "and keeps beginning there");
    st.toggle_pick(all[10]);
    st.pick_to(all[12]);
    assert_eq!(st.picked, all[10..=12]);
    // A search shows fewer: what is out of sight is not selected any more.
    st.drafts.insert(Field::Clips, TextBox::new("zzz"));
    st.relist();
    assert!(st.picked.is_empty() && st.anchor.is_none() && st.selected == 0);
}

#[test]
fn the_newest_comes_first_and_every_filter_has_its_kind() {
    let mut st = many();
    let at: Vec<i64> = st.clips.iter().map(|id| st.stash.get(*id).unwrap().at).collect();
    assert!(at.is_sorted_by(|a, b| a >= b), "what is kept has its place among the others");
    for s in Sort::ALL {
        st.sort = s;
        st.relist();
        assert!(!st.clips.is_empty() && st.clips.iter().all(|id| st.stash.get(*id).unwrap().is(s)), "{s:?}");
    }
    assert_eq!(clips::sorts(&st).count(), 6);
    // Nothing is kept: nobody needs a filter for that.
    st.stash.items.iter_mut().for_each(|i| i.pinned = false);
    st.sort = Sort::All;
    assert_eq!(clips::sorts(&st).count(), 5);
}
#[test]
fn a_search_looks_into_all_of_it() {
    let mut st = many();
    for (what, least) in [("echafaudage", 1), ("notepad", 0), ("Capture d’écran", 1), ("boutique port", 1), ("chantier 17", 1), ("rgb(232", 1)] {
        st.drafts.insert(Field::Clips, TextBox::new(what));
        st.relist();
        assert_eq!(st.clips.len(), least, "{what}");
    }
}
#[test]
fn who_is_in_the_row_stays_where_the_others_come_in() {
    let mut st = many();
    let on = st.clips[4];
    st.selected = 4;
    st.stash.push(StashKind::Text("neu".into()), smooth_platform::util::now(), None);
    st.relist();
    assert_eq!((st.selected, st.clips[5]), (5, on));
    // The last one goes: its neighbour is chosen.
    st.selected = st.clips.len() - 1;
    let last = *st.clips.last().unwrap();
    assert!(st.take_clips(&[last]));
    assert_eq!(st.selected, st.clips.len() - 1);
}
#[test]
fn keys_go_through_the_row() {
    let go = |k, at| along(k, false, at, 40, 5);
    assert_eq!([go(VK_LEFT, 0), go(VK_LEFT, 3), go(VK_RIGHT, 39), go(VK_RIGHT, 3)], [Some(0), Some(2), Some(39), Some(4)]);
    assert_eq!([go(VK_HOME, 9), go(VK_END, 9), go(VK_PRIOR, 3), go(VK_NEXT, 38), go(VK_NEXT, 3)], [Some(0), Some(39), Some(0), Some(39), Some(8)]);
    // By words it goes through what is written, and other keys mean something else.
    assert_eq!([along(VK_LEFT, true, 3, 40, 5), go(VK_UP, 3), go(VK_A, 3)], [None; 3]);
    assert_eq!(along(VK_END, false, 0, 0, 5), Some(0), "with nothing in it");
}
/// What the page says and what the cards show are painted apart, so both have to know when they are out of date.
#[test]
fn only_what_has_changed_is_painted_again() {
    let mut st = many();
    let marks = |st: &State| (clips::steady(st), clips::face_mark(st, &st.stash.items[0]), clips::caption_mark(st, &st.stash.items[0]));
    let was = marks(&st);
    st.selected = 3;
    assert_eq!(marks(&st), was, "another one is chosen: only the frame moves");
    let id = st.stash.items[0].id;
    st.stash.items[0].pinned = true;
    let kept = marks(&st);
    assert!(kept.0 == was.0 && kept.1 == was.1 && kept.2 != was.2);
    st.toggle_pick(id);
    assert!(marks(&st).0 != kept.0 && marks(&st).2 != kept.2);
}
