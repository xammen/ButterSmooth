// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What a page really looks like while it changes, filmed off stage like the bar in `reel.rs`: the guides, the pages of
//! the settings, the panel for Spotify. Nothing may jump, vanish for a moment, or come to rest later than the rest.
//!
//! `cargo test -p smooth-shell steps::guide -- --ignored --nocapture` writes strips to the folder in `SMOOTH_FILM`.
//! With `SMOOTH_LOOK` it only films and does not judge. One test at a time.
use crate::overlay::{Overlay, Panel, Shown, Slot};
use crate::reel::{on_stage, Camera, Frame};
use crate::state::*;
use crate::surface::Surface;
use crate::views::topic;
use smooth_compose::Gfx;
use smooth_core::color::rgb;
use smooth_core::config::{Glass, Island, Player};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::rect;
use smooth_core::store::OwnEvent;
use smooth_motion::{Motion, Style};
use smooth_platform::image::Pixels;
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows_numerics::{Vector2, Vector3};

const TILE: usize = 40;

/// A page alone on a stage.
struct Scene {
    o: Overlay,
    st: State,
    what: What,
    camera: Camera,
    /// How far anything had to go when the page changed last.
    astray: f32,
    size: (usize, usize),
    dirty: u32,
}
/// How many milliseconds after the last one, and what happens.
type Cue<'a> = (u64, Box<dyn Fn(&mut State, &mut What) + 'a>);
fn cue<'a>(after: u64, f: impl Fn(&mut State, &mut What) + 'a) -> Cue<'a> {
    (after, Box::new(f))
}

/// The state that `name` stands for among the pictures.
fn state(name: &str) -> (State, What) {
    if std::env::var("SMOOTH_FILM_LANG").is_ok_and(|l| l == "fr") {
        smooth_core::i18n::set_language("fr");
    }
    // Start under its band, and the faces of the player, are looked at where they are at home.
    let night = name.starts_with("day") || name.starts_with("face-");
    let mut st = crate::render::demo(true, night.then_some("C:/Windows/Web/Wallpaper/ThemeB/img25.jpg"), Some(rgb(0x7fb0ff)));
    if night {
        crate::render::dress(&mut st, Some("graphite"), true);
    }
    st.cfg.look.glass = Glass::Solid;
    let what = crate::render::pick(&mut st, name).unwrap_or_else(|| panic!("no {name}")).remove(0);
    // A caret blinks, and nothing else may.
    if !matches!(what, What::Player) || matches!(name, "spotify-playlists" | "web-playlists") {
        st.field = None;
    }
    // Nor may the time of a song go on.
    if let Some(t) = &mut st.track {
        t.playing = false;
    }
    (st, what)
}
fn show(o: &mut Overlay, st: &State, what: &What) {
    show_new(o, st, what, topic::ALL);
}
/// `dirty`: the only thing that may be new.
fn show_new(o: &mut Overlay, st: &State, what: &What, dirty: u32) {
    let calm = st.cfg.look.style == smooth_core::config::MotionStyle::Calm;
    let motion = Motion { style: if calm { Style::Calm } else { Style::Springy }, ..Default::default() };
    if matches!(what, What::Settings(_)) {
        o.fill(st, motion, what, dirty).unwrap();
        // As the program does it: what has just been opened is all in view.
        if !st.unfolded.is_empty() {
            o.with(st, motion, Slot::Sheet, |cx, s| s.page.reveal(cx, what)).unwrap().unwrap();
        }
        return;
    }
    let panel = Some(Panel { what: what.clone(), monitor: 1, from: rect(500.0, 940.0, 200.0, 48.0) });
    o.refresh(st, motion, &Shown { panel: panel.clone(), ..Default::default() }, dirty).unwrap();
    if *what == crate::trumpet::PANEL && !st.unfolded.is_empty() {
        o.with(st, motion, Slot::Pop, |cx, s| s.page.reveal(cx, what)).unwrap().unwrap();
    }
    // The list of outputs lies on the mixer.
    let who = st.trumpet.routing.as_deref().filter(|_| *what == crate::trumpet::PANEL).map(|w| Some(w).filter(|w| !w.is_empty()));
    if let Some((who, from)) = who.and_then(|w| Some((w, crate::views::trumpet::leads_from(st, surface(o, what).rect, w)?))) {
        let menu = Some(Panel { what: What::Menu(Menu::Places(who.map(String::from))), monitor: 1, from });
        o.refresh(st, motion, &Shown { panel, menu, ..Default::default() }, dirty).unwrap();
    }
}
fn surface<'a>(o: &'a Overlay, what: &What) -> &'a Surface {
    let all = [Slot::Sheet, Slot::Pop, Slot::Bar(Island::Music), Slot::Bar(Island::Status)];
    all.into_iter().filter_map(|s| o.surface(s)).find(|s| s.what == *what).expect("it is not on show")
}
impl Scene {
    fn new(st: State, what: What) -> Scene {
        Self::with_room(st, what, None)
    }
    /// The same with enough stage for what it is going to be.
    fn with_room(st: State, what: What, later: Option<(&State, &What)>) -> Scene {
        let gfx = Gfx::new().unwrap();
        let (w, h) = if matches!(what, What::Settings(_)) { (880, 680) } else { (1400, 1000) };
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w, h, scale: 1.0, primary: true };
        let (mut o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        let room = later.map(|(l, what)| {
            show(&mut o, l, what);
            surface(&o, what).rect
        });
        show(&mut o, &st, &what);
        let r = surface(&o, &what).rect;
        let r = room.map_or(r, |b| {
            let (x, y) = (r.x.min(b.x), r.y.min(b.y));
            rect(x, y, r.right().max(b.right()) - x, r.bottom().max(b.bottom()) - y)
        });
        let stage = gfx.compositor.CreateContainerVisual().unwrap();
        // With room for a page that is taller.
        let more = if matches!(what, What::Mail) { 660.0 - r.h } else { 60.0 };
        let (x, y) = (r.x, (r.y - more.max(20.0)).max(0.0));
        let size = (r.w as usize, (r.bottom() - y) as usize);
        stage.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 }).unwrap();
        stage.SetClip(&gfx.compositor.CreateInsetClip().unwrap()).unwrap();
        root.SetOffset(Vector3 { X: -x, Y: -y, Z: 0.0 }).unwrap();
        stage.Children().unwrap().InsertAtTop(&root).unwrap();
        Scene { o, st, what, camera: Camera::new(stage).unwrap(), size, astray: 0.0, dirty: topic::ALL }
    }
    fn roll(&mut self, time: u64, film: &mut Vec<Frame>) {
        let o = &mut self.o;
        self.camera
            .roll(time, film, || {
                let _ = o.tick(Instant::now());
            })
            .unwrap();
    }
    fn play(&mut self, cues: &[Cue]) -> Film {
        let mut frames = vec![];
        self.roll(900, &mut frames);
        frames.drain(..frames.len().saturating_sub(1));
        let (mut took, mut last) = (vec![], 0);
        for (after, f) in cues {
            self.roll(*after, &mut frames);
            last = frames.len();
            f(&mut self.st, &mut self.what);
            let t = Instant::now();
            show_new(&mut self.o, &self.st, &self.what, self.dirty);
            took.push(t.elapsed());
            self.astray = surface(&self.o, &self.what).page.astray();
        }
        self.roll(1000, &mut frames);
        let t = frames.get(1).map_or(0.0, |f| f.ms);
        frames.iter_mut().for_each(|f| f.ms -= t);
        let last = frames.get(last).map_or(0.0, |f| f.ms);
        // A clock goes on, and is not on its way anywhere.
        let r = surface(&self.o, &self.what).rect;
        let clock = matches!(self.what, What::Home) && !self.st.cal.big;
        let clock = if clock { (((r.w * 0.55) as usize).min(r.w as usize), (r.h as usize).min(self.size.1)) } else { (0, 0) };
        if clock.0 > 0 {
            let (w, h) = self.size;
            // The small panel is where the large one ends: at the bottom, and in the middle of it.
            let x = (w - r.w as usize) / 2;
            for f in &mut frames {
                for y in h - clock.1..h {
                    f.px[(y * w + x) * 4..(y * w + x + clock.0) * 4].fill(0);
                }
            }
        }
        Film { frames, size: self.size, took, last }
    }
}

struct Film {
    frames: Vec<Frame>,
    size: (usize, usize),
    took: Vec<Duration>,
    /// When what happened last can be seen.
    last: f32,
}
impl Film {
    /// For a moving picture of it, by `docs/entrance/pictures.mjs`.
    fn keep(&self, name: &str, light: bool) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let mut all = [self.size.0 as u32, self.size.1 as u32, self.frames.len() as u32].map(u32::to_le_bytes).concat();
        for f in &self.frames {
            all.extend(f.ms.to_le_bytes());
            all.extend(&f.px);
        }
        let path = std::path::Path::new(&dir).join(name);
        std::fs::write(path.with_extension("raw"), all).unwrap();
        let ground = if light { "[226,230,235]" } else { "[9,9,11]" };
        std::fs::write(path.with_extension("json"), format!("{{\"light\":{light},\"ground\":{ground},\"taskbar\":[[0,0]],\"room\":[[0,0]]}}")).unwrap();
    }
    /// How different two moments are, in each tile.
    fn apart(&self, a: &Frame, b: &Frame) -> Vec<f32> {
        let (w, h) = self.size;
        let mut out = vec![0.0; w.div_ceil(TILE) * h.div_ceil(TILE)];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let d = (0..3).map(|k| a.px[i + k].abs_diff(b.px[i + k]) as u32).max().unwrap();
                out[y / TILE * w.div_ceil(TILE) + x / TILE] += d as f32;
            }
        }
        out
    }
    fn far(&self, a: &Frame, b: &Frame) -> f32 {
        self.apart(a, b).iter().sum()
    }
    /// How much there is to see: all edges together.
    fn ink(&self, f: &Frame) -> f32 {
        let (w, h) = self.size;
        let at = |x: usize, y: usize| f.px[(y * w + x) * 4 + 1] as i32;
        (0..h).flat_map(|y| (1..w).map(move |x| (x, y))).map(|(x, y)| (at(x, y) - at(x - 1, y)).abs()).filter(|d| *d > 12).sum::<i32>() as f32
    }
    /// Pictures of the moments that matter, half as large, side by side.
    fn strip(&self, name: &str) {
        let Ok(dir) = std::env::var("SMOOTH_FILM") else { return };
        let times = [-1.0, 0.0, 16.0, 33.0, 50.0, 67.0, 83.0, 100.0, 133.0, 167.0, 200.0, 233.0, 267.0, 300.0, 350.0, 900.0];
        let mut list: Vec<&Frame> = times.iter().map(|t| if *t < 0.0 { &self.frames[0] } else { self.frames[1..].iter().rfind(|f| f.ms <= *t + 4.0).unwrap_or(&self.frames[0]) }).collect();
        list.dedup_by_key(|f| f.ms as i32);
        println!("{name}: strip of {:?}", list.iter().map(|f| f.ms as i32).collect::<Vec<_>>());
        const COLS: usize = 4;
        let (w, h) = (self.size.0 / 2, self.size.1 / 2);
        let (all_w, all_h) = (w * COLS + 6 * (COLS - 1), (h + 6) * list.len().div_ceil(COLS));
        let mut bgra = vec![110u8; all_w * all_h * 4];
        for (n, f) in list.iter().enumerate() {
            let (ox, oy) = (n % COLS * (w + 6), n / COLS * (h + 6));
            for y in 0..h {
                for x in 0..w {
                    let to = ((oy + y) * all_w + ox + x) * 4;
                    for k in 0..4 {
                        let s: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(dx, dy)| f.px[((y * 2 + dy) * self.size.0 + x * 2 + dx) * 4 + k] as u32).sum();
                        bgra[to + k] = if k == 3 { 255 } else { (s / 4) as u8 };
                    }
                }
            }
        }
        smooth_platform::image::save_png(&std::path::Path::new(&dir).join(format!("{name}.png")), &Pixels { w: all_w as u32, h: all_h as u32, bgra }).unwrap();
    }
    /// Nothing pops, nothing is gone for a moment, and all is at rest in time.
    fn judge(&self, name: &str, limit: f32) -> Result<(), String> {
        self.strip(name);
        let film = &self.frames;
        let (first, last) = (&film[0], film.last().unwrap());
        let mut steps: Vec<(f32, f32)> = film.windows(2).map(|f| (f[1].ms, self.far(&f[0], &f[1]))).collect();
        // Against the whole way: what fades out and in again, or passes something else, changes more than once.
        let way = steps.iter().map(|s| s.1).sum::<f32>().max(1.0);
        steps.iter_mut().for_each(|s| s.1 /= way);
        let jump = steps.iter().fold((0.0, 0.0), |m: (f32, f32), s| if s.1 > m.1 { *s } else { m });
        let (a, b) = (self.ink(first), self.ink(last));
        let inks: Vec<f32> = film.iter().map(|f| self.ink(f)).collect();
        let least = inks.iter().copied().fold(f32::MAX, f32::min) / a.min(b).max(1.0);
        // When each tile that changes at all shows what it is going to show.
        let mut rests = vec![0.0f32; self.apart(first, last).len()];
        for f in film {
            for (r, d) in rests.iter_mut().zip(self.apart(f, last)) {
                if d > (TILE * TILE) as f32 * 1.2 {
                    *r = r.max(f.ms - self.last);
                }
            }
        }
        let rest = rests.iter().copied().fold(0.0, f32::max);
        if rest > limit {
            let n = self.size.0.div_ceil(TILE);
            println!("   late: {:?}", rests.iter().enumerate().filter(|r| *r.1 > limit).map(|(i, r)| (i % n * TILE, i / n * TILE, *r as i32)).collect::<Vec<_>>());
        }
        println!(
            "{name}: {} frames, biggest step {:.0}% at {:.0} ms, least to see {:.0}%, at rest after {rest:.0} ms, painted in {:?}",
            film.len(),
            jump.1 * 100.0,
            jump.0,
            least * 100.0,
            self.took.iter().map(|t| t.as_millis()).collect::<Vec<_>>()
        );
        println!("   steps {:?}", steps.iter().filter(|s| s.1 > 0.004).map(|s| format!("{:.0}:{:.0}", s.0, s.1 * 100.0)).collect::<Vec<_>>().join(" "));
        println!("   ink {:?}", inks.iter().take(24).map(|i| (i / a.min(b).max(1.0) * 100.0) as i32).collect::<Vec<_>>());
        if std::env::var_os("SMOOTH_LOOK").is_some() {
            return Ok(());
        }
        let wrong = [
            (film.len() <= 6, "it happens at once".into()),
            (jump.1 >= JUMP, format!("{:.0}% of the change comes with one frame at {} ms", jump.1 * 100.0, jump.0)),
            (least <= 0.3, format!("for a moment there is only {:.0}% to see", least * 100.0)),
            (rest > limit, format!("something is on its way for {rest} ms")),
        ];
        wrong.into_iter().find(|w| w.0).map_or(Ok(()), |w| Err(format!("{name}: {}", w.1)))
    }
}
/// When all has to be there: `Manner::all`, and two frames to show it.
const REST: f32 = 360.0;
/// The largest part of a change that one frame may bring. While somebody types a third is there at once.
const JUMP: f32 = 0.5;

/// In the settings, where nothing has a long way to go.
const SOON: f32 = 260.0;

fn film(name: &str, from: &str, cues: &[Cue]) -> Scene {
    shoot(name, from, cues, REST)
}
fn shoot(name: &str, from: &str, cues: &[Cue], limit: f32) -> Scene {
    shoot_wide(name, from, None, cues, limit)
}
/// `room`: the widest it gets on the way.
fn shoot_wide(name: &str, from: &str, room: Option<&str>, cues: &[Cue], limit: f32) -> Scene {
    // A busy PC leaves out frames, and that looks like a jump. A real one is there every time.
    let mut last = Ok(());
    for _ in 0..3 {
        let (st, what) = state(from);
        let room = room.map(state);
        let mut s = Scene::with_room(st, what, room.as_ref().map(|r| (&r.0, &r.1)));
        let film = s.play(cues);
        if std::env::var_os("SMOOTH_KEEP").is_some() {
            film.keep(name, false);
        }
        last = film.judge(name, limit);
        if last.is_ok() {
            return s;
        }
    }
    panic!("{}", last.unwrap_err())
}
/// Everything of the state that `name` stands for.
fn to(name: &'static str) -> impl Fn(&mut State, &mut What) {
    move |st, what| {
        let (new, page) = state(name);
        // The pictures that were there are still the same ones.
        let known = std::mem::take(&mut *st.icons.borrow_mut());
        new.icons.borrow_mut().extend(known);
        let (cover, scene) = (st.cover.take(), st.scene.take());
        (*st, *what) = (new, page);
        // Unless it is about another song.
        if !name.ends_with("-next") {
            st.cover = cover;
        }
        st.scene = scene.or(st.scene.take());
    }
}
/// Whether something can be done on the page right now.
fn offers(s: &Scene, act: impl Fn(&Act) -> bool) -> bool {
    let p = &surface(&s.o, &s.what).page;
    p.order().into_iter().any(|i| p.spot(i).is_some_and(|x| act(&x.act)) && p.place(i).is_some_and(|r| p.hit(r.cx(), r.cy()) == Some(i)))
}

#[test]
#[ignore = "needs a desktop; writes films"]
fn guide() {
    on_stage();
    film("connect-next", "connect-2", &[cue(30, to("connect-3"))]);
    film("connect-back", "connect-3", &[cue(30, to("connect-2"))]);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn hurry() {
    on_stage();
    let fast = [cue(30, to("connect-3")), cue(80, to("connect-4")), cue(80, to("connect-5"))];
    film("connect-three-clicks", "connect-2", &fast);
    // Back, halfway through the step before.
    film("connect-turning-back", "connect-2", &[cue(30, to("connect-3")), cue(90, to("connect-2")), cue(700, to("connect-3"))]);
    // The new step can be used before it has arrived.
    let (st, what) = state("connect-2");
    let mut s = Scene::new(st, what);
    s.roll(300, &mut vec![]);
    let next = |a: &Act| matches!(a, Act::Connecting(Connecting::Copy(_)));
    assert!(!offers(&s, next));
    to("connect-3")(&mut s.st, &mut s.what);
    show(&mut s.o, &s.st, &s.what);
    assert!(offers(&s, next), "the new step does not take a click at once");
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn outcomes() {
    on_stage();
    film("connect-waiting", "connect-5", &[cue(30, to("connect-waiting"))]);
    film("connect-done", "connect-waiting", &[cue(30, to("connect-done"))]);
    film("connect-denied", "connect-waiting", &[cue(30, to("connect-denied"))]);
    film("connect-trouble", "connect-4", &[cue(30, to("connect-4-wrong"))]);
}
/// From the sign in the centre to the first mail that is read.
#[test]
#[ignore = "needs a desktop; writes films"]
fn mailbox() {
    on_stage();
    let next = |name: &str, from: &str, at: &'static str, limit: f32| drop(shoot(name, from, &[cue(30, to(at))], limit));
    next("mail-0-open", "home", "mail-inbox", REST);
    // The tiles open with the spring of a panel, which rests a little later than words do.
    next("mail-1-begin", "mail", "mail-address", 600.0);
    next("mail-2-known", "mail-address", "mail-to-gmail", REST);
    // The sign settles in its place at the end.
    next("mail-2-asks", "mail-address", "mail-orange", 400.0);
    next("mail-3-google", "mail-to-gmail", "mail-google", REST);
    // The boxes fill up one after the other, and then the steps are ticked off.
    next("mail-4-copied", "mail-google", "mail-google-connecting", 800.0);
    next("mail-5-done", "mail-google-connecting", "mail-google-done", REST);
    next("mail-6-inbox", "mail-google-done", "mail-inbox", REST);
    next("mail-7-read", "mail-inbox", "mail-letter", REST);
    next("mail-8-back", "mail-letter", "mail-inbox", REST);
    next("mail-9-wrong", "mail-google-connecting", "mail-google-rejected", REST);
    next("mail-10-archived", "mail-letter", "mail-inbox-undo", REST);
}
/// The code of a mail is copied from the list, and the mailboxes are asked for news: the sign turns, comes to rest, and one
/// of them has not answered.
#[test]
#[ignore = "needs a desktop; writes films"]
fn mail_in_the_list() {
    on_stage();
    let s = shoot("mail-code-copied", "mail-inbox-codes", &[cue(30, to("mail-inbox-taken")), cue(1400, to("mail-inbox-codes"))], REST);
    assert!(s.astray <= 1.0, "copying moves something by {}", s.astray);
    // The sign turns to its end before it rests.
    shoot("mail-refresh", "mail-inbox-codes", &[cue(30, to("mail-inbox-asking")), cue(1300, to("mail-inbox-codes"))], 1000.0);
    shoot("mail-refresh-lost", "mail-inbox-codes", &[cue(30, to("mail-inbox-asking")), cue(900, to("mail-inbox-lost"))], 1000.0);
    shoot("mail-offer-gone", "mail-inbox-offer", &[cue(30, |st, _| st.cfg.mail.offered = true)], REST);
}
/// Only the mails of one mailbox, then those of another, and all of them again.
#[test]
#[ignore = "needs a desktop; writes films"]
fn mail_of_one_mailbox() {
    on_stage();
    let only = |user: &'static str| move |st: &mut State, _: &mut _| st.post.only = (!user.is_empty()).then(|| user.into());
    shoot("mail-only", "mail-boxes", &[cue(30, only("camille.delacroix@gmail.com")), cue(900, only("camille.delacroix@orange.fr")), cue(1800, only(""))], REST);
}
/// From one sort of mails to the next: the light goes over, the name opens beside its sign, and the lists change places.
#[test]
#[ignore = "needs a desktop; writes films"]
fn mail_of_one_sort() {
    use smooth_core::kinds::Kind;
    on_stage();
    let sort = |kind: Kind| move |st: &mut State, _: &mut _| st.post.kind = kind;
    let s = shoot(
        "mail-sorts",
        "mail-sorted-spam",
        &[cue(30, sort(Kind::Main)), cue(1000, sort(Kind::Promotions)), cue(1300, sort(Kind::Social)), cue(1100, sort(Kind::Updates)), cue(1300, sort(Kind::Junk)), cue(1300, sort(Kind::Main))],
        REST,
    );
    assert!(s.astray <= 400.0, "the light comes from {} units away", s.astray);
    // Again and again, before it has arrived.
    shoot("mail-sorts-hurry", "mail-sorted", &[cue(30, sort(Kind::Promotions)), cue(90, sort(Kind::Social)), cue(90, sort(Kind::Main))], REST);
    let next = |name: &str, from: &str, at: &'static str| drop(shoot(name, from, &[cue(30, to(at))], REST));
    // More of them come from further back.
    next("mail-sorts-grows", "mail-sorted-few", "mail-sorted");
    next("mail-sorts-read", "mail-sorted-promotions", "mail-sorted-promotions-letter");
    next("mail-sorts-always", "mail-sorted-promotions-letter", "mail-sorted-promotions-always-letter");
    next("mail-sorts-undo", "mail-sorted-undo", "mail-sorted");
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn pages() {
    on_stage();
    let go = |p: Page| move |_: &mut State, w: &mut What| *w = What::Settings(p);
    // Another page is a matter of light: its words stand still.
    for s in [shoot("settings-next", "settings-general", &[cue(30, go(Page::Look))], SOON), shoot("settings-far", "settings-look", &[cue(30, go(Page::About))], SOON)] {
        assert!(s.astray <= 3.0, "the words of another page come from {} units away", s.astray);
    }
    shoot("settings-switch", "settings-general", &[cue(30, |st, _| st.cfg.general.week_starts_monday ^= true)], SOON);
    film("settings-row", "settings-bar", &[cue(30, |st, _| st.cfg.bar.all_screens ^= true)]);
    shoot("settings-pick", "settings-look", &[cue(30, |st, _| st.cfg.look.speed = smooth_core::config::MotionSpeed::Snappy)], SOON);
}
/// What is folded away in the settings opens in its place, and what is below makes room.
#[test]
#[ignore = "needs a desktop; writes films"]
fn folds() {
    on_stage();
    let open = |k: &'static str| move |st: &mut State, _: &mut What| st.unfolded.push(k);
    let close = |st: &mut State, _: &mut What| st.unfolded.clear();
    film("fold-open", "settings-privacy", &[cue(30, open("here"))]);
    film("fold-close", "connect-on-open", &[cue(30, close)]);
    // In the middle of a step, with the ones after it below.
    film("fold-step", "mail-proton-2", &[cue(30, open("step"))]);
    // At the lower end of the list, which goes along with the glide of the wheel. Its mark at the edge goes last.
    let s = shoot("fold-end", "settings-privacy", &[cue(30, open("online"))], 760.0);
    let page = &surface(&s.o, &s.what).page;
    let last = page.order().into_iter().rfind(|p| page.spot(*p).is_some_and(|s| matches!(s.act, Act::Unfold(_)))).unwrap();
    assert!(page.in_view(page.place(last).unwrap()), "it opens out of sight");
    // Closed again halfway.
    film("fold-turning-back", "settings-privacy", &[cue(30, open("here")), cue(90, close)]);
}
/// The devices of a call: the panel grows for the list, one list turns into the other, and people below make room.
#[test]
#[ignore = "needs a desktop; writes films"]
fn call_lists() {
    use crate::views::company::LISTS;
    on_stage();
    let open = |n: usize| {
        move |st: &mut State, _: &mut What| {
            st.unfolded.retain(|f| !LISTS.contains(f));
            st.unfolded.push(LISTS[n]);
        }
    };
    let close = |st: &mut State, _: &mut What| st.unfolded.clear();
    // A long way for the glass, as with the limits below.
    let shoot = |name: &str, from: &str, cues: &[Cue]| drop(shoot_wide(name, from, Some("company-3-sound"), cues, 400.0));
    shoot("call-open", "company-none", &[cue(30, open(0))]);
    shoot("call-open-people", "company-3", &[cue(30, open(0))]);
    shoot("call-switch", "company-none-mic", &[cue(30, open(1))]);
    shoot("call-switch-back", "company-3-sound", &[cue(30, open(0))]);
    shoot("call-choose", "company-none-mic", &[cue(30, |st, _| st.line.as_mut().unwrap()[0].chosen = "0".into())]);
    shoot("call-stays", "company-none-mic", &[cue(30, to("company-none-mic-stays"))]);
    shoot("call-missed", "company-none-mic-theirs", &[cue(30, to("company-none-mic-theirs-missed"))]);
    shoot("call-close", "company-none-mic", &[cue(30, close)]);
    shoot("call-close-people", "company-3-sound", &[cue(30, close)]);
    shoot("call-turning-back", "company-3", &[cue(30, open(0)), cue(90, close)]);
}
/// The same for an account among the limits, where the panel itself grows with it.
#[test]
#[ignore = "needs a desktop; writes films"]
fn limits_fold() {
    on_stage();
    // The bars fill while they come.
    const POURS: f32 = 900.0;
    let open = |id: &'static str| move |st: &mut State, _: &mut What| st.limits_open.push(id.into());
    let close = |st: &mut State, _: &mut What| st.limits_open.clear();
    shoot("limits-open", "limits-real", &[cue(30, open("opencode-0"))], POURS);
    // A long way for the glass: its last pixels take a frame more than usual.
    shoot("limits-close", "limits-real-open", &[cue(30, close)], 400.0);
    // Those below give way.
    shoot("limits-open-first", "limits-real", &[cue(30, open("claude"))], POURS);
    shoot("limits-open-back", "limits-real", &[cue(30, open("opencode-0")), cue(90, close)], POURS);
    // And without the swing, as somebody who wants it calm sees it.
    let calm = |st: &mut State| st.cfg.look.style = smooth_core::config::MotionStyle::Calm;
    let calmly = move |st: &mut State, what: &mut What| {
        calm(st);
        open("opencode-0")(st, what);
    };
    shoot("limits-open-calm", "limits-real", &[cue(30, calmly)], POURS);
}
/// The keyboard stays on the row, and whoever does not see it is told what came out.
#[test]
#[ignore = "needs a desktop"]
fn a_fold_keeps_its_place() {
    on_stage();
    let (st, what) = state("settings-privacy");
    let mut s = Scene::new(st, what);
    let find = |s: &Scene| {
        let p = &surface(&s.o, &s.what).page;
        let at = p.order().into_iter().find(|i| p.spot(*i).is_some_and(|x| matches!(x.act, Act::Unfold("here")))).unwrap();
        (at, p.spot(at).unwrap().clone())
    };
    let (before, shut) = find(&s);
    s.st.unfolded.push("here");
    show(&mut s.o, &s.st, &s.what);
    let (after, open) = find(&s);
    assert_eq!((shut.role, open.role), (crate::ui::Role::Fold(false), crate::ui::Role::Fold(true)));
    assert!(before == after && shut.help.is_empty() && open.help.len() > 100, "{}", open.help);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn songs() {
    on_stage();
    film("spotify-tab", "spotify-queue", &[cue(30, to("spotify-playlists"))]);
    film("spotify-tab-back", "spotify-playlists", &[cue(30, to("spotify-queue"))]);
    film("spotify-loaded", "spotify-queue-loading", &[cue(30, to("spotify-queue"))]);
    film("spotify-found", "spotify-search-loading", &[cue(30, to("spotify-search"))]);
    film("spotify-nothing", "spotify-search", &[cue(30, to("spotify-search-empty"))]);
    film("spotify-said", "spotify-queue", &[cue(30, to("spotify-queue-queued"))]);
    film("spotify-album", "spotify-search", &[cue(30, to("spotify-search-album"))]);
    film(
        "spotify-album-back",
        "spotify-search-album",
        &[cue(30, |st, w| {
            to("spotify-search")(st, w);
            st.field = None;
        })],
    );
    film("spotify-album-loaded", "spotify-search-album-loading", &[cue(30, to("spotify-search-album"))]);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn panels() {
    on_stage();
    // Without the line in the field, which blinks and never comes to rest.
    let choose = |st: &mut State, on: bool| st.cal.chosen = on;
    film("clock-day", "home", &[cue(30, move |st, _| choose(st, true))]);
    film("clock-other-day", "home-day-calm", &[cue(30, |st, _| st.day = st.day.add(1))]);
    film("clock-back", "home-day-calm", &[cue(30, move |st, _| choose(st, false))]);
    film("clock-month", "home", &[cue(30, |st, _| st.cal.page = Some(st.today().add_months(1)))]);
    shoot("clock-timer", "home", &[cue(30, |_, w| *w = What::Timer)], 400.0);
    shoot_wide("clock-from-timer", "timer-begin", Some("home"), &[cue(30, |_, w| *w = What::Home)], 400.0);
    film("notes-less", "notes", &[cue(30, |st, _| st.notes.truncate(1))]);
    // A long way for the glass.
    shoot("quick-sound", "quick", &[cue(30, |_, w| *w = What::Quick(Quick::Sound))], 400.0);
    film("quick-back", "sound", &[cue(30, |_, w| *w = What::Quick(Quick::Main))]);
    film("quick-mixer", "quick", &[cue(30, |st, _| st.mixer ^= true)]);
}
/// From the clock to what was copied and back: two panels that are full to their edges, so one must be there as the other goes.
#[test]
#[ignore = "needs a desktop; writes films"]
fn clock_and_clips() {
    on_stage();
    // One state for both, made beforehand: what it takes to make it is not what the program takes.
    let both = || {
        let ((mut st, _), (home, _)) = (state("clips"), state("home"));
        (st.events, st.own, st.todos) = (home.events, home.own, home.todos);
        st
    };
    for (name, from, into) in [("clock-clips", What::Home, What::Clips), ("clips-clock", What::Clips, What::Home)] {
        let mut last = Ok(());
        for _ in 0..3 {
            let (st, room) = (both(), both());
            let next = into.clone();
            let film = Scene::with_room(st, from.clone(), Some((&room, &What::Clips))).play(&[cue(30, move |_, w| *w = next.clone())]);
            film.keep(name, false);
            last = film.judge(name, 400.0);
            if last.is_ok() {
                break;
            }
        }
        assert_eq!(last, Ok(()));
    }
}
/// The large calendar: out of the small month and back, and what is turned, chosen and added in it.
#[test]
#[ignore = "needs a desktop; writes films"]
fn calendar() {
    on_stage();
    let grows = |name: &str, from: &str, into: &str, limit: f32| {
        let mut last = Ok(());
        for _ in 0..3 {
            let ((st, what), (later, _)) = (state(from), state(into));
            let film = Scene::with_room(st, what.clone(), Some((&later, &what))).play(&[cue(30, |st, _| st.cal.big ^= true)]);
            film.keep(name, false);
            last = film.judge(name, limit);
            if last.is_ok() {
                return;
            }
        }
        panic!("{}", last.unwrap_err())
    };
    let only = std::env::var("SMOOTH_ONLY").unwrap_or_default();
    let wanted = |n: &str| only.is_empty() || only.split(',').any(|o| o == n);
    if wanted("open") {
        grows("calendar-open", "calendar-small", "calendar", REST);
    }
    if wanted("close") {
        grows("calendar-close", "calendar", "calendar-small", REST);
    }
    let later = |st: &mut State, months: i32| st.cal.page = Some(Date::new(st.cal_page().y, st.cal_page().m, 1).add_months(months));
    if wanted("month") {
        film("calendar-month", "calendar", &[cue(30, move |st, _| later(st, 1))]);
        film("calendar-month-fast", "calendar", &[cue(30, move |st, _| later(st, 1)), cue(90, move |st, _| later(st, 1)), cue(90, move |st, _| later(st, -1))]);
    }
    if wanted("day") {
        film("calendar-day", "calendar", &[cue(30, |st, _| st.day = st.day.add(1))]);
        film("calendar-day-hours", "calendar-hours", &[cue(30, |st, _| st.day = st.day.add(3))]);
    }
    if wanted("views") {
        film("calendar-to-hours", "calendar", &[cue(30, |st, _| st.cfg.calendar.hours = true)]);
        film("calendar-to-week", "calendar", &[cue(30, |st, _| st.cfg.calendar.week = true)]);
        film("calendar-entry", "calendar", &[cue(30, to("calendar-own"))]);
        film("calendar-entry-back", "calendar-own", &[cue(30, to("calendar"))]);
    }
    if wanted("add") {
        let new = |st: &mut State| {
            st.drafts.insert(Field::Add, TextBox::default());
            st.own.push(OwnEvent { title: "Coiffeur".into(), start: st.day.at(17 * 60 + 30), ..Default::default() });
        };
        film("calendar-add", "calendar-typed", &[cue(30, move |st, _| new(st))]);
        film("calendar-pill", "calendar", &[cue(30, to("calendar-typed"))]);
        film("calendar-tick", "calendar", &[cue(30, |st, _| st.own[1].done = vec![st.day])]);
    }
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn typing() {
    on_stage();
    film("clips-sort", "clips", &[cue(30, to("clips-pictures"))]);
    film("start-search", "start", &[cue(30, to("search"))]);
    film("start-clear", "search", &[cue(30, to("start"))]);
    // The next letter comes while the panel is still on its way.
    film(
        "start-letters",
        "start",
        &[
            cue(30, to("search")),
            cue(90, |st, _| {
                st.drafts.insert(Field::Search, TextBox::new("not"));
            }),
        ],
    );
}
/// Start under its band: it opens, somebody types, goes down the list, takes it all back, and a minute is over.
#[test]
#[ignore = "needs a desktop; writes films"]
fn band() {
    on_stage();
    opens("band-open", "day");
    let typed = |t: &'static str| {
        move |st: &mut State, w: &mut What| {
            let tall = st.tall;
            to("day-search:re")(st, w);
            st.drafts.insert(Field::Search, TextBox::new(t));
            st.results = crate::search::results(st, t);
            // As in the program: while somebody types it only grows.
            st.tall = tall.max(crate::views::start::tall(st));
        }
    };
    film("band-type", "day", &[cue(30, typed("r"))]);
    film("band-letters", "day", &[cue(30, typed("r")), cue(110, typed("re")), cue(110, typed("rest"))]);
    let down = |st: &mut State, _: &mut What| (st.selected, st.settled) = (st.selected + 1, true);
    film("band-down", "day-search:re", &[cue(30, down)]);
    film("band-down-fast", "day-search:re", &[cue(30, down), cue(90, down), cue(90, down)]);
    film("band-back", "day-search:re", &[cue(30, to("day"))]);
    film("band-minute", "day", &[cue(30, to("day-next"))]);
}
/// A panel that comes from nothing.
fn opens(name: &str, from: &str) {
    let (st, what) = state(from);
    let mut s = Scene::new(st, what);
    s.o.refresh(&s.st, Motion::default(), &Shown::default(), topic::ALL).unwrap();
    s.roll(700, &mut vec![]);
    let f = s.play(&[cue(30, |_, _| {})]);
    f.keep(name, false);
    f.strip(name);
}
/// The faces of the player: the next song on each of them, from one to the other, and to the lists and back.
#[test]
#[ignore = "needs a desktop; writes films"]
fn faces() {
    on_stage();
    opens("face-open", "face-cover");
    film("face-song-cover", "face-cover", &[cue(30, to("face-cover-next"))]);
    film("face-song-colour", "face-colour", &[cue(30, to("face-colour-next"))]);
    film("face-song-wave", "face-wave", &[cue(30, to("face-wave-next"))]);
    let way = |way: Player| move |st: &mut State, _: &mut What| st.cfg.look.player = way;
    let wide = |name: &str, from: &str, room: &str, cues: &[Cue]| _ = shoot_wide(name, from, Some(room), cues, REST);
    wide("face-to-colour", "face-cover", "face-colour", &[cue(30, way(Player::Colour))]);
    film("face-to-wave", "face-colour", &[cue(30, way(Player::Wave))]);
    film("face-to-cover", "face-wave", &[cue(30, way(Player::Cover))]);
    let lists = |on: bool| move |st: &mut State, _: &mut What| st.face = !on;
    wide("face-lists", "face-cover-spotify", "spotify-queue", &[cue(30, lists(true))]);
    film("face-lists-back", "spotify-queue", &[cue(30, |st, _| (st.cfg.look.player, st.face) = (Player::Cover, true))]);
    wide("face-words", "face-cover", "face-cover-words", &[cue(30, |st, _| st.lyrics.open = true)]);
}
/// The results change at once, and the panel grows around them.
#[test]
#[ignore = "needs a desktop; writes films"]
fn finding() {
    on_stage();
    film("search-grows", "search:fac", &[cue(30, to("search:calcualtor"))]);
}
/// The panel for YouTube Music where it differs from Spotify's, the steps to it, and the moment the extension is there.
#[test]
#[ignore = "needs a desktop; writes films"]
fn web_songs() {
    on_stage();
    film("web-liked", "web-queue", &[cue(30, to("web-queue-liked-mixed"))]);
    film("web-tab", "web-queue", &[cue(30, to("web-playlists"))]);
    film("web-lost", "web-queue", &[cue(30, to("web-queue-nodevice"))]);
    film("web-there", "tube", &[cue(30, to("web-queue"))]);
    let wide = |name: &str, from: &str, room: &str, cues: &[Cue]| _ = shoot_wide(name, from, Some(room), cues, REST);
    film("web-refused", "web-offer", &[cue(30, to("web-no"))]);
    wide("web-begin", "web-offer", "web-paste", &[cue(30, to("web-paste-0"))]);
    wide("web-next", "web-paste", "web-drop", &[cue(30, to("web-drop-0"))]);
    wide("web-help", "web-drop", "web-drop-missed", &[cue(30, to("web-drop-missed"))]);
    wide("web-met", "web-drop", "web-drop", &[cue(30, to("web-met"))]);
    // The panel grows to four times its height, with the spring of a panel.
    _ = shoot_wide("web-search", "web-met", Some("web-search-recent-blank"), &[cue(30, to("web-search-recent-blank"))], 640.0);
}
/// Adding the extension, from the row in the player to the search, with every moment of the small pictures at its own time.
/// `SMOOTH_EDGE`: the same for Edge.
#[test]
#[ignore = "needs a desktop; writes films"]
fn web_adding() {
    use smooth_core::peek::{self, Scene as Play};
    on_stage();
    let edge = std::env::var_os("SMOOTH_EDGE").is_some();
    let of = if edge { "-edge" } else { "" };
    let (st, what) = state(&format!("web-offer{of}"));
    let mut cues: Vec<Cue> = vec![cue(900, to(leak(format!("web-paste{of}-0"))))];
    let mut wait = 0;
    let play = |cues: &mut Vec<Cue>, name: &str, scene: Play, wait: &mut u64| {
        for (n, b) in peek::beats(scene, edge).iter().enumerate() {
            if n > 0 {
                cues.push(cue(*wait, |st: &mut State, _: &mut What| st.web_guide.as_mut().unwrap().beat += 1));
            } else if cues.len() > 1 {
                cues.push(cue(*wait, to(leak(format!("web-{name}{of}-0")))));
            }
            *wait = b.ms;
        }
    };
    play(&mut cues, "paste", Play::Paste, &mut wait);
    play(&mut cues, "drop", Play::Drop, &mut wait);
    cues.push(cue(wait, to(leak(format!("web-drop{of}-99-held")))));
    cues.push(cue(900, to(leak(format!("web-drop{of}-99")))));
    cues.push(cue(700, to(leak(format!("web-met{of}")))));
    cues.push(cue(2300, to("web-search-recent-blank")));
    let (more, room) = state("web-search-recent-blank");
    let f = Scene::with_room(st, what, Some((&more, &room))).play(&cues);
    let name = if edge { "web-adding-edge" } else { "web-adding" };
    f.keep(name, false);
    let mut took: Vec<_> = f.took.iter().map(|t| t.as_micros()).collect();
    println!("{name}: {} frames, moments take {took:?} us", f.frames.len());
    took.sort();
    println!("half of them at most {} us", took[took.len() / 2]);
}
fn leak(s: String) -> &'static str {
    s.leak()
}
/// The layouts of the control centre: from one to the next, and to the page for the sound and back.
#[test]
#[ignore = "needs a desktop; writes films"]
fn controls() {
    on_stage();
    use smooth_core::config::Controls;
    let way = |way: Controls| move |st: &mut State, _: &mut What| st.cfg.look.controls = way;
    let go = |q: Quick| move |_: &mut State, w: &mut What| *w = What::Quick(q);
    film("controls-to-gauges", "controls-tiles", &[cue(30, way(Controls::Gauges))]);
    film("controls-to-meters", "controls-gauges", &[cue(30, way(Controls::Meters))]);
    film("controls-to-ruler", "controls-meters", &[cue(30, way(Controls::Ruler))]);
    film("controls-to-big", "controls-ruler", &[cue(30, way(Controls::Big))]);
    film("controls-to-tiles", "controls-big", &[cue(30, way(Controls::Tiles))]);
    // A long way for the glass.
    shoot("controls-gauges-in", "controls-gauges", &[cue(30, go(Quick::Sound))], 400.0);
    film("controls-gauges-out", "controls-gauges-sound", &[cue(30, go(Quick::Main))]);
    shoot("controls-big-in", "controls-big", &[cue(30, go(Quick::Sound))], 400.0);
    film("controls-meters-wifi", "controls-meters", &[cue(30, go(Quick::Wifi))]);
}
/// A finger on the volume in every layout, the wheel, and a click far away. What is seen is where the finger is, and
/// nothing is painted for it.
#[test]
#[ignore = "needs a desktop; writes films"]
fn controls_held() {
    on_stage();
    for way in ["tiles", "gauges", "meters", "ruler", "big"] {
        let start = Instant::now();
        let to = |held: Option<u64>, v: f32| move |st: &mut State, _: &mut What| (st.sliding, st.sound.volume) = (held.map(|n| start + Duration::from_millis(n)), v);
        let mut cues = vec![];
        let path = |i: i32| 0.62 + 0.33 * (i as f32 / 40.0 * std::f32::consts::TAU).sin();
        cues.extend((1..=40).map(|i| cue(16, to(Some(0), path(i)))));
        cues.push(cue(200, to(None, 0.62)));
        cues.extend((1..=4).map(|i| cue(220, to(None, 0.62 + 0.02 * i as f32))));
        cues.push(cue(400, to(Some(1), 0.18)));
        cues.push(cue(200, to(None, 0.18)));
        let (st, what) = state(&format!("controls-{way}"));
        let mut s = Scene::new(st, what);
        s.dirty = topic::SOUND;
        let f = s.play(&cues);
        f.keep(&format!("held-{way}"), false);
        assert!(s.o.tick(Instant::now()).is_none(), "something goes on at rest");
        let mut took: Vec<_> = f.took.iter().map(|t| t.as_micros()).collect();
        took.sort();
        println!("{way}: {} frames, a move takes {} us, at most {}", f.frames.len(), took[took.len() / 2], took[took.len() - 1]);
        assert!(took[took.len() / 2] < 4000, "a move of the finger is painted");
    }
}
/// All of it one after the other, for a moving picture.
#[test]
#[ignore = "needs a desktop; writes films"]
fn web_story() {
    on_stage();
    let (st, what) = state("web-queue");
    let mut cues = vec![cue(900, to("web-search-recent-blank"))];
    for n in 1..=4 {
        cues.push(cue(if n == 1 { 700 } else { 130 }, move |st, _| _ = st.drafts.insert(Field::Song, TextBox::new(&"nine"[..n]))));
    }
    cues.extend([
        cue(200, to("web-search-loading")),
        cue(420, to("web-search")),
        cue(1500, to("web-search-album-loading")),
        cue(250, to("web-search-album")),
        cue(1500, to("web-search-album-liked")),
        cue(900, to("web-queue-liked")),
        cue(900, to("web-queue-liked-mixed")),
    ]);
    Scene::new(st, what).play(&cues).keep("web-story", false);
}
#[test]
#[ignore = "needs a desktop; writes films"]
fn others() {
    on_stage();
    film("update-fetch", "update", &[cue(30, to("updating"))]);
    film("update-stuck", "updating", &[cue(30, to("stuck"))]);
    film("menu-ask", "menu-start", &[cue(30, to("menu-uninstall"))]);
    film("welcome-next", "welcome0", &[cue(30, to("welcome1"))]);
    film(
        "programs-gone",
        "closing",
        &[cue(30, |st, _| {
            st.top.list.remove(1);
            st.top.turn += 1;
        })],
    );
}
/// Who likes it calm has light only in the panels, too.
#[test]
#[ignore = "needs a desktop; writes films"]
fn calm() {
    on_stage();
    let calm = |st: &mut State| st.cfg.look.style = smooth_core::config::MotionStyle::Calm;
    // To the sound it is a long way for the glass.
    for (name, from, page, limit) in [
        ("calm-quick-sound", "quick", "sound", 400.0),
        ("calm-quick-back", "sound", "quick", REST),
        ("calm-album", "spotify-search", "spotify-search-album", REST),
        ("calm-tab", "spotify-queue", "spotify-playlists", REST),
    ] {
        shoot(
            name,
            from,
            &[cue(30, move |st, what| {
                to(page)(st, what);
                calm(st);
            })],
            limit,
        );
    }
}
/// The limits: one goes on, one is back and its account finds another place, and one turns around on its way. The bars
/// take longer than all else on purpose.
#[test]
#[ignore = "needs a desktop; writes films"]
fn limits() {
    on_stage();
    const POURS: f32 = 900.0;
    shoot("limits-spent", "limits-usual", &[cue(30, to("limits-spent"))], POURS);
    // The light on what is back goes last.
    shoot("limits-renewed", "limits-critical", &[cue(30, to("limits-renewed"))], 1300.0);
    shoot("limits-arrive", "limits-loading", &[cue(30, to("limits-usual"))], POURS);
    shoot("limits-turning-back", "limits-usual", &[cue(30, to("limits-critical")), cue(90, to("limits-usual"))], POURS);
    // One plan read in three places: two numbers part, and it becomes two.
    shoot("limits-parted", "limits-real", &[cue(30, to("limits-parted"))], POURS);
}
/// The mixer of BetterTrumpet: it opens its outputs, those of one app, takes another preset, and folds up.
#[test]
#[ignore = "needs a desktop; writes films"]
fn trumpet() {
    use crate::views::trumpet::QUIET;
    on_stage();
    let open = |k: &'static str| move |st: &mut State, _: &mut What| st.unfolded.push(k);
    let list = |who: Option<&'static str>| move |st: &mut State, _: &mut What| st.trumpet.routing = who.map(String::from);
    let shoot = |name: &str, from: &str, cues: &[Cue]| drop(shoot_wide(name, from, None, cues, 400.0));
    // A list is there in one short movement.
    let quick = |name: &str, from: &str, cues: &[Cue]| drop(shoot_wide(name, from, None, cues, 200.0));
    opens("trumpet-open", "trumpet-panel");
    quick("trumpet-outputs", "trumpet-panel-full", &[cue(30, list(Some("")))]);
    quick("trumpet-outputs-close", "trumpet-panel-full-outputs", &[cue(30, list(None))]);
    // The mark at its edge goes away again after a while.
    drop(shoot_wide("trumpet-quiet", "trumpet-panel", None, &[cue(30, open(QUIET))], 700.0));
    quick("trumpet-route", "trumpet-panel-full-back-rest", &[cue(30, list(Some(r"C:\Demo\Spotify.exe")))]);
    quick("trumpet-route-next", "trumpet-panel-full-back", &[cue(30, list(Some(r"C:\Demo\Discord.exe")))]);
    let choose = |st: &mut State, _: &mut What| st.trumpet.known.as_mut().unwrap().presets.iter_mut().for_each(|p| p.last = p.name == "Musique");
    shoot("trumpet-preset", "trumpet-panel", &[cue(30, choose)]);
    shoot("trumpet-output", "trumpet-panel", &[cue(30, |st, _| st.sound.device = "b".into())]);
    shoot("trumpet-name", "trumpet-panel", &[cue(30, to("trumpet-panel-save"))]);
}
