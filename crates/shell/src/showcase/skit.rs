// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Scenes in which more than one thing has its part: a panel and the bar, a pointer, windows. Each follows a short list of what is due
//! when, and once that is through nothing is asked for any more. With animations off all of it is done at once, and one sees how it ends.
use super::props::*;
use super::{tool, *};
use crate::views::{inbox, layouts, overview};
use smooth_compose::parts::{Frame, Hum};
use smooth_core::config::Face;
use smooth_core::kinds::Kind;
use smooth_core::mixer::Loud;
use smooth_core::tips::Tip;

/// What is due next.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Beat {
    /// A mail leaves the main ones; and it has come to its sort.
    Leaves(u32),
    Sorted(u32),
    /// The pointer comes, the choice comes to that picture, and its cross.
    Comes,
    Choose,
    Cross,
    Press,
    Close,
    Arrive,
    /// The mouse is seen; the line takes the place of the song; a notch of the wheel; and all is as before.
    Wheel,
    Line,
    Notch(bool),
    Calm,
    Back,
    /// The grey line on the clock, the menu there, and another face.
    Tip,
    Menu,
    Point,
    Face,
    Tool(tool::Beat),
}
enum Cast {
    Tool(Box<tool::Tool>),
    Mails { panel: Box<Surface>, strip: Strip, user: String, sorts: Vec<(u32, Kind)>, away: Vec<smooth_core::letter::Head>, birds: Vec<(u32, Layer)> },
    Tabs(Box<Tabs>),
    Volume { strip: Strip, hand: Thing, mouse: Mouse, hum: Hum, _veil: Layer },
    Tips { panel: Box<Surface>, menu: Option<Box<Surface>>, hand: Thing, at: Rect },
}
/// Alt+Tab in the middle of the screen, put together as `overlay/centre.rs` does it.
struct Tabs {
    panel: Box<Surface>,
    line: Layer,
    line_at: Slide,
    ring: Frame,
    pics: Vec<Pic>,
    _cross: Layer,
    _hint: Layer,
    /// Where the cross and its words are, in pixels of the desk.
    cross_at: Slide,
    hand: Thing,
    signs: Vec<Option<std::rc::Rc<smooth_compose::Bitmap>>>,
}

pub struct Skit {
    pub scene: Scene,
    pub slide: Slide,
    d: Desk,
    /// Where the little screen lies in the room, in pixels from the corner of that.
    off: (f32, f32),
    cast: Cast,
    script: Vec<(u64, Beat)>,
    done: usize,
    begun: Instant,
    waits: Vec<String>,
    old: Vec<(Visual, Instant)>,
}

/// As far as the bar is from the window above it in the real program.
const VOLUME: (f32, f32) = (62.0, 28.0);
const NOTCHES: (u64, u64) = (17, 7);
const NOTCH: u64 = 110;
/// How long a mail flies.
const FLIES: Duration = Duration::from_millis(470);

fn script(sight: Sight) -> Vec<(u64, Beat)> {
    let mut v = match sight {
        Sight::Mails => {
            [(99, 1250), (98, 1620), (96, 2230), (95, 2600), (92, 3220)].into_iter().flat_map(|(uid, t)| [(t, Beat::Leaves(uid)), (t + FLIES.as_millis() as u64 - 50, Beat::Sorted(uid))]).collect()
        }
        Sight::Tabs => vec![(700, Beat::Comes), (1120, Beat::Choose), (1340, Beat::Cross), (2350, Beat::Press), (2470, Beat::Close), (2960, Beat::Arrive)],
        Sight::Volume => {
            let mut v = vec![(500, Beat::Comes), (1150, Beat::Wheel), (1500, Beat::Line), (4900, Beat::Calm), (5800, Beat::Back)];
            v.extend((0..NOTCHES.0).map(|i| (1540 + i * NOTCH, Beat::Notch(false))));
            v.extend((0..NOTCHES.1).map(|i| (3900 + i * NOTCH, Beat::Notch(true))));
            v
        }
        Sight::Tips => vec![(1300, Beat::Tip), (3000, Beat::Comes), (3830, Beat::Menu), (4500, Beat::Point), (5350, Beat::Face)],
        s => tool::script(s).into_iter().map(|(t, b)| (t, Beat::Tool(b))).collect(),
    };
    v.sort_by_key(|b| b.0);
    v
}
/// The screen Alt+Tab is on.
const DESK: (f32, f32) = (1010.0, 520.0);
/// The one with the clock.
const LARGE: (f32, f32) = (1280.0, 720.0);
/// So large all of these fit in there, one after the other.
fn fits(all: &[(f32, f32)], room: Rect) -> f32 {
    all.iter().map(|s| (room.w / s.0).min(room.h / s.1)).fold(0.88, f32::min)
}
/// How large a unit of the little screen is, and how many of them it has.
fn frame(st: &mut State, cx: &Cx, sight: Sight, room: Rect) -> (f32, (f32, f32)) {
    let k = match sight {
        Sight::Mails => 0.72,
        Sight::Volume => (room.w / 326.0).min(2.2),
        Sight::Tabs => {
            // Whatever shape the panel has, and with one window less.
            let plan = |st: &State| overview::plan(st, Ctx { w: DESK.0, h: DESK.1, ..cx.ctx }).size;
            let all = plan(st);
            let one = st.switch.remove(1);
            let less = plan(st);
            st.switch.insert(1, one);
            fits(&[all, less], room)
        }
        s if s.tools() => return tool::frame(cx, s, room),
        // The clock beside the calendar, as on any screen that is not a very small one.
        _ => {
            let (w, h) = crate::views::size(st, &cx.gfx.shared, Ctx { w: LARGE.0, h: LARGE.1, ..cx.ctx }, &What::Home);
            (room.w / w).min(room.h / (h + 8.0)).min(MOST)
        }
    };
    let size = match sight {
        Sight::Tabs => DESK,
        Sight::Volume => (720.0, 120.0),
        Sight::Tips => LARGE,
        _ => (room.w / k, room.h / k),
    };
    (k, size)
}
/// What is made up for it.
pub fn made(st: &State, sight: Sight, sign: impl Fn(Pane) -> Option<std::rc::Rc<smooth_compose::Bitmap>>) -> State {
    let mut s = super::made(st, sight);
    let fr = i18n::language_code() == "fr";
    // Nothing else asks for a look on the bar.
    (s.attention, s.badges, s.notes, s.code) = Default::default();
    s.tasks.clear();
    s.cfg.bar = Default::default();
    s.track.iter_mut().for_each(|t| (t.title, t.artist) = if fr { ("Lune basse".into(), "Les Heures lentes".into()) } else { ("Low Moon".into(), "The Slow Hours".into()) });
    match sight {
        Sight::Mails => {
            crate::render::sorted::show(&mut s, "mail-sorted-one");
            s.events.clear();
            s.cfg.bar.order = vec![Island::Apps, Island::Mail, Island::System, Island::Status];
            // All of them lie among the main ones at first, and nobody has written from a service that exists.
            let wanted = [100, 99, 98, 97, 96, 95, 94, 92, 91, 86, 83, 80];
            for b in s.post.boxes.values_mut() {
                b.heads.retain(|h| wanted.contains(&h.uid));
                b.heads.iter_mut().for_each(|h| h.kind = Kind::Main);
            }
        }
        Sight::Volume => {
            s.events.clear();
            s.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
            // It is drawn, not fetched, and has to be there when the line comes.
            let sign = crate::icons::load(crate::icons::TUBE, None).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
            s.icons.borrow_mut().insert(crate::icons::TUBE.into(), sign);
            crate::tune::sample(&mut s, "tab", Loud { volume: VOLUME.0 / 100.0, muted: false });
        }
        Sight::Tabs => {
            (s.wins, s.switch, s.selected) = (vec![], vec![], 0);
            for (i, p) in Pane::ALL.into_iter().enumerate() {
                let (h, id) = (900 + i as isize, format!("scene:{p:?}"));
                s.owner.insert(h, id.clone());
                s.names.insert(id.clone(), String::new());
                s.icons.borrow_mut().insert(id.clone(), sign(p));
                s.wins.push(smooth_platform::wins::Win { hwnd: h, title: p.title(fr).into(), aumid: id, exe: String::new(), pid: 1, minimized: false, monitor: s.main, size: p.size() });
                s.switch.push(h);
            }
            s.shapes = s.wins.iter().map(|w| (w.hwnd, w.size)).collect();
            // Nothing of a window is painted on the panel itself.
            s.closing.lifted = true;
        }
        Sight::Tips => s.cfg.home.face = Face::Dial,
        _ => tool::made(&mut s, sight),
    }
    s
}

impl Skit {
    pub fn new(cx: &Cx, host: &ContainerVisual, scene: Scene) -> Result<Skit> {
        let (sight, room) = (scene.sight, scene.room);
        let signs: Vec<_> = Pane::ALL.map(|p| if sight == Sight::Tabs { p.sign(cx.gfx) } else { None }).to_vec();
        let mut st = Box::new(made(cx.st, sight, |p| signs[p as usize].clone()));
        let (k, size) = frame(&mut st, cx, sight, room);
        let mut d = Desk::new(cx, st, size, k)?;
        let slide = Slide::new(cx.gfx)?;
        let whole = (room.w * cx.scale, room.h * cx.scale);
        let mut off = (((whole.0 - size.0 * d.scale) / 2.0).round(), 0.0);
        let all = slide.visual.Children()?;
        let outside = (whole.0 * 0.62, whole.1 + 40.0 * cx.scale);
        let cast = match sight {
            Sight::Mails => {
                let strip = Strip::new(cx, &mut d)?;
                let from = strip.bar.iter().find(|b| b.0 == Island::Mail).map(|b| b.1.rect).unwrap_or_default();
                let size = d.size(cx, &What::Mail);
                let panel = d.panel(cx, &What::Mail, crate::layout::popover(&d.st, d.ctx, from, size), (0.5, 1.0))?;
                all.InsertAtTop(&d.root)?;
                let user = d.st.cfg.mail.accounts.first().map(|a| a.user.clone()).unwrap_or_default();
                let sorts = vec![(99, Kind::Promotions), (98, Kind::Updates), (96, Kind::Social), (95, Kind::Promotions), (92, Kind::Updates)];
                Cast::Mails { panel, strip, user, sorts, away: vec![], birds: vec![] }
            }
            Sight::Volume => {
                let strip = Strip::new(cx, &mut d)?;
                let music = strip.bar.iter().find(|b| b.0 == Island::Music).map(|b| b.1.rect).unwrap_or_default();
                // The song at the left, and beside it the sound of the computer, which stays as it is.
                off = ((-(music.x - 8.0) * d.scale).round(), (whole.1 / 2.0 - strip.dock.cy() * d.scale).round());
                let wrap = cx.gfx.compositor.CreateContainerVisual()?;
                wrap.SetSize(Vector2 { X: whole.0, Y: whole.1 })?;
                wrap.Children()?.InsertAtTop(&d.root)?;
                let (soft, _veil) = softened(cx.gfx, &wrap, whole, 30.0 * cx.scale)?;
                all.InsertAtTop(&soft)?;
                let foot = whole.1 / 2.0 + (strip.dock.h / 2.0) * d.scale;
                let mouse = Mouse::new(cx, &slide.visual, (off.0 + (music.x + music.w * 0.6) * d.scale + 20.0 * cx.scale, foot + 14.0 * cx.scale))?;
                // It is over with the scene, and nothing moves any more.
                let hum = Hum::new(cx.gfx, if cx.motion.follow().is_some() { sight.stays() } else { Duration::ZERO })?;
                sings(&strip, &hum)?;
                Cast::Volume { hum, strip, mouse, hand: pointer(cx, &slide.visual, (outside.0, outside.1))?, _veil }
            }
            Sight::Tabs => {
                off.1 = ((whole.1 - size.1 * d.scale) / 2.0).round();
                all.InsertAtTop(&d.root)?;
                Cast::Tabs(Box::new(Tabs::new(cx, &d, &slide.visual, outside, signs)?))
            }
            s if s.tools() => {
                off = (0.0, 0.0);
                all.InsertAtTop(&d.root)?;
                Cast::Tool(Box::new(tool::Tool::new(cx, &mut d, &slide.visual, s)?))
            }
            _ => {
                let size = d.size(cx, &What::Home);
                let at = rect(((d.ctx.w - size.0) / 2.0).round(), ((d.ctx.h - size.1) / 2.0).round(), size.0, size.1);
                let panel = d.panel(cx, &What::Home, at, (0.5, 0.5))?;
                off.1 = ((whole.1 - d.ctx.h * d.scale) / 2.0).round();
                all.InsertAtTop(&d.root)?;
                Cast::Tips { panel, menu: None, hand: pointer(cx, &slide.visual, (outside.0, outside.1))?, at }
            }
        };
        d.root.SetOffset(Vector3 { X: off.0, Y: off.1, Z: 0.0 })?;
        host.Children()?.InsertAtTop(&slide.visual)?;
        let mut s = Skit { scene, slide, d, off, cast, script: script(sight), done: 0, begun: Instant::now(), waits: vec![], old: vec![] };
        s.ask(cx);
        if let Cast::Tabs(t) = &mut s.cast {
            t.lay(cx, &s.d, None)?;
        }
        Ok(s)
    }
    /// Its upper left corner, in pixels.
    pub fn at(&self, k: f32) -> (f32, f32) {
        ((self.scene.room.x * k).round(), (self.scene.room.y * k).round())
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        self.old.retain(|(v, t)| {
            if now >= *t {
                let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(v));
            }
            now < *t
        });
        let more = match &mut self.cast {
            Cast::Mails { panel, strip, .. } => [panel.tick(now), strip.tick(now)],
            Cast::Volume { strip, .. } => [strip.tick(now), None],
            Cast::Tabs(t) => [t.panel.tick(now), None],
            Cast::Tool(t) => [t.tick(now), None],
            Cast::Tips { panel, menu, .. } => [panel.tick(now), menu.as_mut().and_then(|m| m.tick(now))],
        };
        self.old.iter().map(|o| o.1).chain(more.into_iter().flatten()).min()
    }
    /// The pictures it needs come from where all others do.
    fn ask(&mut self, cx: &Cx) {
        for k in self.d.st.wanted.borrow_mut().drain().filter(|k| !k.starts_with("scene:")) {
            if !self.waits.contains(&k) {
                if !cx.st.icons.borrow().contains_key(&k) {
                    cx.st.wanted.borrow_mut().insert(k.clone());
                }
                self.waits.push(k);
            }
        }
    }
    fn fetch(&mut self, cx: &Cx) -> Result<()> {
        let was = self.waits.len();
        let all = cx.st.icons.borrow();
        self.waits.retain(|k| {
            let Some(Some(b)) = all.get(k) else { return true };
            self.d.st.icons.borrow_mut().insert(k.clone(), Some(b.clone()));
            false
        });
        drop(all);
        if self.waits.len() != was {
            self.paint(cx, topic::ICONS | topic::LISTS | topic::APPS)?;
        }
        Ok(())
    }
    /// All of it as it is now.
    fn paint(&mut self, cx: &Cx, news: u32) -> Result<()> {
        let on = cx.motion.follow();
        let d = &mut self.d;
        match &mut self.cast {
            Cast::Mails { panel, strip, .. } => {
                strip.refresh(cx, d, news, cx.motion.room())?;
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Mail, r, news, on)
            }
            Cast::Volume { strip, hum, .. } => {
                strip.refresh(cx, d, news, cx.motion.room())?;
                sings(strip, hum)
            }
            Cast::Tabs(t) => t.lay(cx, d, None),
            Cast::Tool(t) => t.paint(cx, d, news),
            Cast::Tips { panel, .. } => {
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Home, r, news, on)
            }
        }
    }
    /// What is due by now. Says when there is more.
    pub fn step(&mut self, cx: &Cx) -> Result<Option<Duration>> {
        let ms = Duration::from_millis;
        if !self.waits.is_empty() {
            self.fetch(cx)?;
        }
        let still = cx.motion.follow().is_none();
        while let Some((at, b)) = self.script.get(self.done).copied() {
            let left = ms(at).saturating_sub(self.begun.elapsed());
            if !still && !left.is_zero() {
                return Ok(Some(self.soon().map_or(left, |s| s.min(left))));
            }
            self.done += 1;
            self.beat(cx, b, still)?;
            self.ask(cx);
        }
        Ok(self.soon())
    }
    /// A picture it waits for is looked for again after so long, but not for ever.
    fn soon(&self) -> Option<Duration> {
        (!self.waits.is_empty() && self.begun.elapsed() < Duration::from_millis(7000)).then_some(Duration::from_millis(60))
    }
    fn beat(&mut self, cx: &Cx, b: Beat, still: bool) -> Result<()> {
        let (off, k) = (self.off, cx.scale);
        let d = &mut self.d;
        let out = |x: f32, y: f32, s: f32| (off.0 + x * s, off.1 + y * s);
        let on = cx.motion.follow();
        let time = |ms: u64| if still { Duration::ZERO } else { Duration::from_millis(ms) };
        match (&mut self.cast, b) {
            (Cast::Mails { panel, strip, user, sorts, away, birds }, Beat::Leaves(uid)) => {
                let find = |s: &Surface, act: &dyn Fn(&Act) -> bool| {
                    let page = &s.page;
                    let all = page.order();
                    all.into_iter().find(|p| page.spot(*p).is_some_and(|s| act(&s.act))).and_then(|p| page.place(p))
                };
                let row = find(panel, &|a| matches!(a, Act::Post(crate::post::Post::Read(_, u)) if *u == uid));
                let kind = sorts.iter().find(|s| s.0 == uid).map(|s| s.1).unwrap_or_default();
                let chip = find(panel, &|a| matches!(a, Act::Post(crate::post::Post::Kind(q)) if *q == kind));
                let Some(b) = d.st.post.boxes.get_mut(user) else { return Ok(()) };
                let Some(i) = b.heads.iter().position(|h| h.uid == uid) else { return Ok(()) };
                let head = b.heads.remove(i);
                if let (Some(row), Some(chip), false) = (row, chip, still) {
                    const SIZE: f32 = 36.0;
                    let l = cx.gfx.layer()?;
                    {
                        let inner = d.cx(cx);
                        l.paint(SIZE, SIZE, inner.scale, |p| {
                            let ui = Ui::new(p, inner.st, inner.ctx);
                            inbox::face(&ui, &head, ui.p.area());
                        })?;
                    }
                    let (p, s) = (panel.rect, d.scale);
                    let from = out(p.x + row.x + 16.0 + SIZE / 2.0, p.y + row.cy(), s);
                    let to = out(p.x + chip.x + 9.0 + 7.5, p.y + chip.cy(), s);
                    self.slide.visual.Children()?.InsertAtTop(&l.visual)?;
                    flies(&l.visual.cast()?, SIZE * s, from, to, 11.0 / SIZE, 20.0 * k, FLIES)?;
                    birds.push((uid, l));
                }
                away.push(head);
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Mail, r, topic::NOTES | topic::LISTS | topic::VIEW, on)?;
                strip.refresh(cx, d, topic::PILL, cx.motion.room())
            }
            (Cast::Mails { panel, strip, user, sorts, away, birds }, Beat::Sorted(uid)) => {
                let Some(i) = away.iter().position(|h| h.uid == uid) else { return Ok(()) };
                let mut head = away.remove(i);
                head.kind = sorts.iter().find(|s| s.0 == uid).map(|s| s.1).unwrap_or_default();
                if let Some(b) = d.st.post.boxes.get_mut(user) {
                    b.heads.push(head);
                    b.heads.sort_by_key(|h| std::cmp::Reverse(h.uid));
                }
                if let Some(i) = birds.iter().position(|b| b.0 == uid) {
                    let v = birds.remove(i).1;
                    self.old.push((v.visual.cast()?, cx.now + Duration::from_millis(120)));
                }
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Mail, r, topic::NOTES | topic::LISTS | topic::VIEW, on)?;
                strip.refresh(cx, d, topic::PILL, cx.motion.room())
            }

            (Cast::Tool(t), Beat::Tool(b)) => t.beat(cx, d, b, still),

            (Cast::Tabs(t), Beat::Comes) => {
                let to = t.target(d, 1).unwrap_or_default();
                t.hand.seen(true, time(120))?;
                t.hand.go(out(to.0, to.1, d.scale), time(560))
            }
            (Cast::Tabs(t), Beat::Choose) => {
                d.st.selected = 1;
                t.lay(cx, d, None)
            }
            (Cast::Tabs(t), Beat::Cross) => t.crosses(cx, d, true),
            (Cast::Tabs(t), Beat::Press) => press(&t.hand, true, on),
            (Cast::Tabs(t), Beat::Close) => {
                press(&t.hand, false, on)?;
                t.crosses(cx, d, false)?;
                let gone = d.st.switch.remove(1);
                d.st.wins.retain(|w| w.hwnd != gone);
                if let Some(i) = t.pics.iter().position(|p| p.source == gone) {
                    let p = t.pics.remove(i);
                    let time = cx.motion.folding();
                    p.leaves(time)?;
                    self.old.push((p.root.cast()?, cx.now + time + LATE));
                }
                let spring = cx.motion.shut();
                t.lay(cx, d, spring.or(on))?;
                // The hand follows what has come under it, but only a little: it need not go anywhere.
                let to = t.target(d, 1).unwrap_or_default();
                t.hand.go(out(to.0, to.1, d.scale), time(420))
            }
            (Cast::Tabs(t), Beat::Arrive) => t.crosses(cx, d, true),

            (Cast::Volume { strip, hand, .. }, Beat::Comes) => {
                let r = strip.of(Island::Music).map(|s| s.rect).unwrap_or_default();
                hand.seen(true, time(120))?;
                hand.go(out(r.x + r.w * 0.6, r.y + r.h * 0.42, d.scale), time(560))
            }
            (Cast::Volume { mouse, .. }, Beat::Wheel) => mouse.body.seen(true, time(180)),
            (Cast::Volume { mouse, .. }, Beat::Calm) => mouse.body.seen(false, time(240)),
            (Cast::Volume { strip, hum, .. }, Beat::Line | Beat::Back) => {
                let tuned = d.st.tuned();
                let line = tuned.map(|t| Level { app: t.icon, note: t.note, monitor: d.ctx.monitor, loud: Some(t.loud), over: true });
                d.st.level = line.filter(|_| b == Beat::Line);
                strip.refresh(cx, d, topic::PILL, cx.motion.room())?;
                sings(strip, hum)
            }
            (Cast::Volume { strip, mouse, .. }, Beat::Notch(up)) => {
                let Some(l) = d.st.level.as_mut().and_then(|l| l.loud.as_mut()) else { return Ok(()) };
                l.volume = (l.volume + if up { 0.02 } else { -0.02 }).clamp(0.0, 1.0);
                let now = *l;
                mouse.turns(up, k, time(NOTCH - 5))?;
                d.st.tune.tab = Some(now);
                let inner = d.cx(cx);
                strip.of(Island::Music).map_or(Ok(()), |s| s.page.loud(&inner, &What::Island(Island::Music)))
            }

            (Cast::Tips { panel, .. }, Beat::Tip) => {
                d.st.tip = Some(Tip::Faces);
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Home, r, topic::VIEW, on)
            }
            (Cast::Tips { hand, at, .. }, Beat::Comes) => {
                hand.seen(true, time(120))?;
                hand.go(out(at.x + HAND.0, at.y + HAND.1, d.scale), time(620))
            }
            (Cast::Tips { panel, menu, hand, at }, Beat::Menu) => {
                d.st.tip = None;
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Home, r, topic::VIEW, on)?;
                press(hand, true, on)?;
                let what = What::Menu(Menu::Face);
                let size = d.size(cx, &what);
                let r = rect(at.x + HAND.0 + 2.0, ((d.ctx.h - size.1) / 2.0).max(at.y + HAND.1 - size.1 * 0.5).round(), size.0, size.1);
                let s = d.panel(cx, &what, r, (0.0, 0.5))?;
                if !still {
                    s.glass.pop_in((r.x * d.scale, (at.y + HAND.1) * d.scale), cx.motion.popover())?;
                }
                *menu = Some(s);
                Ok(())
            }
            (Cast::Tips { menu: Some(m), hand, .. }, Beat::Point) => {
                press(hand, false, on)?;
                let Some(p) = ring_of(m) else { return Ok(()) };
                let r = m.page.place(p).unwrap_or_default().offset(m.rect.x, m.rect.y);
                hand.go(out(r.x + r.w * 0.5, r.cy() + 2.0, d.scale), time(520))?;
                m.page.hover(&d.cx(cx), Some(p))
            }
            (Cast::Tips { panel, menu, hand, .. }, Beat::Face) => {
                if let Some(m) = menu.take() {
                    let time = cx.motion.popover();
                    m.glass.pop_out(time)?;
                    self.old.push((m.glass.root.cast()?, cx.now + time + LATE));
                }
                hand.seen(false, time(260))?;
                d.st.cfg.home.face = Face::Ring;
                let r = panel.rect;
                full(panel, &d.cx(cx), &What::Home, r, topic::VIEW | topic::CLOCK, on)
            }
            _ => Ok(()),
        }
    }
    /// Where the block may not be, and what the tests look at.
    #[cfg(test)]
    pub fn over(&self) -> bool {
        self.done >= self.script.len()
    }
}
/// The song of the scene plays.
fn sings(s: &Strip, to: &Hum) -> Result<()> {
    s.bar.iter().filter(|b| b.0 == Island::Music).try_for_each(|b| b.1.page.hums(to))
}
/// Where the hand comes down on the clock.
const HAND: (f32, f32) = (214.0, 138.0);
/// The line of the menu that puts the ring on.
fn ring_of(m: &Surface) -> Option<crate::surface::Place> {
    m.page.order().into_iter().find(|p| m.page.spot(*p).is_some_and(|s| s.label == layouts::face_name(Face::Ring)))
}

impl Tabs {
    fn new(cx: &Cx, d: &Desk, host: &ContainerVisual, outside: (f32, f32), signs: Vec<Option<std::rc::Rc<smooth_compose::Bitmap>>>) -> Result<Tabs> {
        let r = Self::place(d);
        let panel = d.panel(cx, &What::Overview, r, (0.5, 0.5))?;
        let (line, ring, line_at) = (cx.gfx.layer()?, Frame::new(cx.gfx, (overview::RING * d.scale).round(), d.st.pal.chosen)?, Slide::new(cx.gfx)?);
        let all = d.root.Children()?;
        line_at.visual.Children()?.InsertAtTop(&line.visual)?;
        all.InsertAtTop(&line_at.visual)?;
        all.InsertAtTop(&ring.visual)?;
        let pics = d.st.switch.iter().map(|h| Pic::new(cx, &d.root, *h)).collect::<Result<Vec<_>>>()?;
        let cross_at = Slide::new(cx.gfx)?;
        let (cross, hint) = (cx.gfx.layer()?, cx.gfx.layer()?);
        let side = (overview::CROSS * d.scale).round();
        cross.paint(side, side, 1.0, |p| overview::draw_cross(p, d.scale, true))?;
        let says = Self::says();
        let (w, h) = overview::hint_size(&cx.gfx.shared, &says);
        let (w, h) = ((w * d.scale).round(), (h * d.scale).round());
        hint.paint(w, h, 1.0, |p| overview::draw_hint(p, d.scale, &says))?;
        hint.visual.SetOffset(Vector3 { X: -(6.0 * d.scale).round() - w, Y: 0.0, Z: 0.0 })?;
        cross_at.visual.Children()?.InsertAtTop(&cross.visual)?;
        cross_at.visual.Children()?.InsertAtTop(&hint.visual)?;
        cross_at.visual.SetOpacity(0.0)?;
        all.InsertAtTop(&cross_at.visual)?;
        let hand = pointer(cx, host, outside)?;
        Ok(Tabs { panel, line, line_at, ring, pics, _cross: cross, _hint: hint, cross_at, hand, signs })
    }
    fn says() -> String {
        format!("{} · {}", tr("Close"), crate::ui::keys("Del"))
    }
    fn place(d: &Desk) -> Rect {
        overview::place(overview::plan(&d.st, d.ctx).size, d.ctx, 0.0, false)
    }
    /// The cross on a picture, in units of the desk.
    fn cross_of(&self, d: &Desk, i: usize) -> Option<Rect> {
        let (plan, r) = (overview::plan(&d.st, d.ctx), Self::place(d));
        overview::cross(plan.pictures.get(i)?.offset(r.x, r.y)).map(|c| c.0)
    }
    /// Where the tip of the pointer goes for that.
    fn target(&self, d: &Desk, i: usize) -> Option<(f32, f32)> {
        self.cross_of(d, i).map(|c| (c.cx() + 1.0, c.cy() + 2.0))
    }
    /// The panel for the windows there are: what `Overlay::centre` does.
    fn lay(&mut self, cx: &Cx, d: &Desk, glide: Option<Spring>) -> Result<()> {
        let (plan, r, k, inner) = (overview::plan(&d.st, d.ctx), Self::place(d), d.scale, d.cx(cx));
        full(&mut self.panel, &inner, &What::Overview, r, topic::VIEW, glide)?;
        let fr = i18n::language_code() == "fr";
        let chosen = d.st.switch.get(d.st.selected).copied();
        for p in overview::pieces(&d.st, &plan, r, k) {
            let Some(pic) = self.pics.iter_mut().find(|q| q.source == p.source) else { continue };
            let pane = Pane::ALL[(p.source - 900) as usize % 6];
            let sign = self.signs[pane as usize].clone();
            pic.place(p.at, p.radius, p.badge.as_ref().map(|(b, r)| (&**b, *r)), glide, |q| {
                let a = q.area();
                q.small(a, a.w / pane.size().0, |q| pane.draw(q, fr, sign.as_deref()));
            })?;
            let first = self.line_at.target() == (0.0, 0.0);
            pic.dims(if Some(p.source) == chosen { 0.0 } else { 1.0 - p.rest }, if first { Duration::ZERO } else { cx.motion.content_in() })?;
        }
        if let Some((q, round)) = overview::mark(&plan, d.st.selected, r, k) {
            if self.ring.at() != Some(q) {
                // It lies below the pictures, and comes when the one it goes around is there.
                self.ring.go(q, round, None, Duration::ZERO)?;
                self.ring.await_it(if glide.is_some() { Duration::from_millis(190) } else { Duration::ZERO }, cx.motion.content_in())?;
            }
        }
        self.line.paint(plan.line.w, plan.line.h, k, |p| overview::line(p, &d.st, d.ctx))?;
        let (at, l) = (px(r, k), px(plan.line, k));
        self.line_at.go(at.x + l.x, at.y + l.y, glide, cx.now)
    }
    /// The cross on the chosen one, and beside it what it does.
    fn crosses(&mut self, cx: &Cx, d: &Desk, on: bool) -> Result<()> {
        if let Some(c) = self.cross_of(d, d.st.selected).filter(|_| on) {
            let r = px(c, d.scale);
            self.cross_at.go(r.x, r.y, None, cx.now)?;
        }
        fade(&self.cross_at.visual, None, on as u8 as f32, if on { cx.motion.content_in() } else { cx.motion.content_out() }, Duration::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Whatever the shape of the real panel is, before a window closes and after it, all of it is on the stage.
    #[test]
    fn any_shape_of_the_panel_fits() {
        for room in [rect(0.0, 0.0, 690.0, 312.0), rect(0.0, 0.0, 422.0, 226.0)] {
            for all in [[(787.0, 325.0), (787.0, 352.0)], [(300.0, 480.0), (300.0, 410.0)], [(420.0, 420.0), (380.0, 500.0)], [(200.0, 100.0); 2]] {
                let k = fits(&all, room);
                assert!(k > 0.2 && k <= 0.88 && all.iter().all(|s| s.0 * k <= room.w + 0.1 && s.1 * k <= room.h + 0.1), "{k} for {all:?} in {room:?}");
            }
        }
    }
    /// Each scene is through before the next one comes, with time to look at how it ends.
    #[test]
    fn there_is_time_for_all_of_it() {
        for s in [Sight::Mails, Sight::Tabs, Sight::Volume, Sight::Tips, Sight::Shot, Sight::Sketch, Sight::Pinned, Sight::Dictation] {
            let last = script(s).last().unwrap().0;
            assert!(last + 900 < s.stays().as_millis() as u64, "{s:?}: {last}");
        }
    }
}
