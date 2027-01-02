// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The scenes in the notes of a version. Each one is a real panel of this program with made-up things on it, as sharp and as alive as
//! the real one, only a little smaller. There is never more than one, and what it does by itself is done step by step while
//! somebody looks. With animations off it stands still.
use crate::fold::Gone;
use crate::state::*;
use crate::surface::{px, Cx, Surface};
use crate::ui::{Ctx, Ui};
use crate::views::{self, topic};
use smooth_compose::glass::{fade, span, LATE};
use smooth_compose::painter::Shared;
use smooth_compose::parts::Slide;
use smooth_compose::{Align, Backdrop, GlassStyle, Layer};
use smooth_core::config::{Island, Width};
use smooth_core::i18n::{self, tr};
use smooth_core::screens::Reach;
use smooth_core::stash::{Picture, Source, StashKind};
use smooth_core::{rect, theme, Rect};
use smooth_motion::Spring;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

mod block;
mod props;
mod skit;
mod tool;
pub use block::{Block, Perch, Seat};
#[cfg(test)]
pub use props::Pane;
use skit::Skit;

/// Never larger than this: it is there to be seen, not to be mistaken for the real one.
pub const MOST: f32 = 0.82;

/// What a word in the notes stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    Clock,
    Screens,
    Themes,
    Clips,
    Call,
    Calendar,
    Spaces,
    /// Mails that find their sort, and the bar that counts fewer.
    Mails,
    /// A window that is closed from Alt+Tab.
    Tabs,
    /// The wheel over the music.
    Volume,
    /// A gesture that the clock shows, and what it does.
    Tips,
    /// The toolbox opens, an area is taken, and its picture says what can be done with it.
    Shot,
    /// Somebody draws on it.
    Sketch,
    /// It stays on the screen, and goes to another one.
    Pinned,
    /// Words that are said, and where they go.
    Dictation,
}
impl Sight {
    pub fn find(word: &str) -> Option<Sight> {
        Some(match word {
            "clock" => Sight::Clock,
            "screens" => Sight::Screens,
            "themes" => Sight::Themes,
            "clips" => Sight::Clips,
            "call" => Sight::Call,
            "calendar" => Sight::Calendar,
            "spaces" => Sight::Spaces,
            "mails" => Sight::Mails,
            "alt-tab" => Sight::Tabs,
            "volume" => Sight::Volume,
            "tips" => Sight::Tips,
            "toolbox" => Sight::Shot,
            "drawing" => Sight::Sketch,
            "pinned" => Sight::Pinned,
            "dictation" => Sight::Dictation,
            _ => return None,
        })
    }
    /// What it is called in the list of them.
    pub fn name(self) -> &'static str {
        match self {
            Sight::Clock => tr("The clock"),
            Sight::Screens => tr("Your screens"),
            Sight::Themes => tr("Themes"),
            Sight::Clips => tr("Clipboard"),
            Sight::Call => tr("Discord calls"),
            Sight::Calendar => tr("The large calendar"),
            Sight::Spaces => tr("Workspaces"),
            Sight::Mails => tr("Your mails"),
            Sight::Tabs => "Alt+Tab",
            Sight::Volume => tr("The volume"),
            Sight::Tips => tr("The tips"),
            Sight::Shot => tr("Screenshots"),
            Sight::Sketch => tr("Draw on it"),
            Sight::Pinned => tr("Always on the screen"),
            Sight::Dictation => tr("Dictation"),
        }
    }
    /// How long it is there before the next one comes by itself.
    pub fn stays(self) -> Duration {
        Duration::from_millis(match self {
            Sight::Mails => 6400,
            Sight::Tabs => 5400,
            Sight::Volume => 6800,
            Sight::Tips => 7400,
            Sight::Shot => 8000,
            Sight::Sketch => 7400,
            Sight::Pinned => 6600,
            Sight::Dictation => 9400,
            _ => 6200,
        })
    }
    /// More than one thing has its part in it; see `skit.rs`.
    pub fn plays(self) -> bool {
        matches!(self, Sight::Mails | Sight::Tabs | Sight::Volume | Sight::Tips) || self.tools()
    }
    /// One of the tools of the bar; see `tool.rs`.
    fn tools(self) -> bool {
        matches!(self, Sight::Shot | Sight::Sketch | Sight::Pinned | Sight::Dictation)
    }
    /// It is wide, and its words go under it. The others are tall, and have them at their side.
    pub fn wide(self) -> bool {
        self.plays() || matches!(self, Sight::Clock | Sight::Screens | Sight::Clips | Sight::Calendar)
    }
    fn what(self) -> What {
        match self {
            Sight::Clock | Sight::Calendar | Sight::Tips => What::Home,
            Sight::Mails => What::Mail,
            Sight::Tabs => What::Overview,
            Sight::Volume => What::Player,
            Sight::Shot | Sight::Sketch | Sight::Pinned | Sight::Dictation => What::Island(Island::Toolbox),
            Sight::Screens => What::Desk,
            Sight::Themes => What::Quick(Quick::Main),
            Sight::Clips => What::Clips,
            Sight::Call => What::Widget(Island::Discord),
            Sight::Spaces => What::Widget(Island::Spaces),
        }
    }
    /// The screen it believes to be on. Panels take up as much of it as they need.
    fn room(self) -> (f32, f32) {
        match self {
            Sight::Clips => (964.0, 900.0),
            Sight::Calendar => (816.0, 464.0),
            Sight::Mails => (964.0, 430.0),
            Sight::Tabs => (1010.0, 520.0),
            _ => (1920.0, 1080.0),
        }
    }
}

/// Where the notes want it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub sight: Sight,
    /// It lies in the middle of this, as large as it fits.
    pub room: Rect,
    /// And never larger than this.
    pub most: f32,
    /// Where the name of what is shown just now goes, if it has one.
    pub name: Rect,
}
/// The line beside the list that says which one is there, and how long it will be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    pub r: Rect,
    /// Which one, and how often somebody has come to it.
    pub page: (usize, u32),
    /// It goes on by itself, after so long.
    pub runs: bool,
    pub stays: Duration,
}

/// What is made up on it. It is called when it is shown, so it must not take long.
fn made(st: &State, sight: Sight) -> State {
    let fr = i18n::language_code() == "fr";
    let say = |f: &str, e: &str| if fr { f } else { e }.to_string();
    let mut s = crate::render::demo(st.pal.dark, None, None);
    // As everything looks here, and as the clock is written here.
    (s.cfg.look, s.pal, s.accent) = (st.cfg.look.clone(), st.pal, st.accent);
    s.cfg.general.clock = st.cfg.general.clock;
    s.look = st.look;
    match sight {
        Sight::Clock | Sight::Calendar => {
            s.cfg.home.face = st.cfg.home.face;
            let by = st.today().days() - s.today().days();
            (s.now, s.day) = (st.now, st.today());
            for e in &mut s.events {
                (e.start, e.end) = (e.start + by * 1440, e.end + by * 1440);
            }
            s.own.iter_mut().for_each(|e| e.start += by * 1440);
            s.todos.iter_mut().for_each(|t| t.day = t.day.add(by));
            s.cal.big = sight == Sight::Calendar;
        }
        Sight::Screens => {
            crate::render::desk(&mut s);
            // Side by side, and their bars large enough to be seen from here.
            for (m, (x, y, w, h)) in s.displays.iter_mut().zip([(0, 0, 2560, 1440), (-2560, -210, 2560, 1440), (2560, -430, 1080, 1920)]) {
                (m.x, m.y, m.w, m.h, m.scale) = (x, y, w, h, 1.75);
            }
            s.tasks.truncate(4);
            // The picture is the one everybody has behind their own windows.
            s.wallpaper.clone_from(&st.wallpaper);
            s.cfg.bar.order = FULL.to_vec();
            s.cfg.bar.sizes.clear();
            [Island::Github, Island::Cpu, Island::System].into_iter().for_each(|i| s.cfg.bar.resize(i, Width::Compact));
            // Without animations there is only how it ends.
            lighten(&mut s, usize::MAX);
        }
        Sight::Themes => {
            s.wifi_ask = None;
            s.net.failed = None;
        }
        Sight::Clips => {
            s.stash = Default::default();
            let from = |id: &str, name: &str| Some(Source { program: id.into(), name: name.into() });
            let edge = || from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "Microsoft Edge");
            let at = smooth_platform::util::now();
            let picture = r"C:\Windows\Web\Wallpaper\Windows\img19.jpg";
            s.stash.push_from(
                StashKind::Files(vec![say(r"C:\Voilerie\Rapport.pdf", r"C:\Sails\Report.pdf"), say(r"C:\Voilerie\Plan.pdf", r"C:\Sails\Plan.pdf")]),
                at - 1500,
                None,
                from(r"C:\Windows\explorer.exe", &say("Explorateur", "Explorer")),
            );
            s.stash.push_from(StashKind::Text("https://harbour-shop.example/sails".into()), at - 540, None, edge());
            if std::path::Path::new(picture).exists() {
                s.stash.push(StashKind::Image(picture.into()), at - 360, Some(Picture { w: 3840, h: 2400, bytes: 1_200_000, shot: false }));
            }
            s.stash.push_from(StashKind::Text("482 913".into()), at - 180, None, edge());
            let letter = say(
                "Bonjour,\nVous trouverez ci-joint le devis pour la réfection de la toiture, avec le détail des matériaux. Je reste joignable jusqu’à vendredi.",
                "Hello,\nPlease find attached the quote for the new roof, with a list of all materials. You can reach me until Friday.",
            );
            s.stash.push_from(StashKind::Text(letter), at - 20, None, from(r"C:\Windows\notepad.exe", &say("Bloc-notes", "Notepad")));
            s.clips = s.stash.find("", s.sort);
            s.selected = 0;
        }
        Sight::Call => {
            crate::render::call(&mut s, "on", 64);
            crate::render::company(&mut s, 3);
            crate::render::devices(&mut s, false);
        }
        Sight::Spaces => crate::sample::desks(&mut s),
        _ => {
            let by = st.today().days() - s.today().days();
            (s.now, s.day) = (st.now, st.today());
            s.events.iter_mut().for_each(|e| (e.start, e.end) = (e.start + by * 86_400, e.end + by * 86_400));
            s.own.iter_mut().for_each(|e| e.start += by * 86_400);
            s.todos.iter_mut().for_each(|t| t.day = t.day.add(by));
        }
    }
    s
}

/// The bar of every screen before the others are lightened.
const FULL: [Island; 6] = [Island::Music, Island::Github, Island::Apps, Island::Cpu, Island::System, Island::Status];
/// Take so many widgets from the screens at the side, one after the other. Says whether there was any left to take.
fn lighten(s: &mut State, n: usize) -> bool {
    let plugs = s.plugs.clone();
    let away: Vec<_> = FULL.iter().filter(|i| !matches!(i, Island::Apps | Island::Status)).flat_map(|i| plugs.iter().filter(|p| !p.main).map(|p| (p.monitor, *i))).collect();
    s.cfg.bar.screens.clear();
    for (m, i) in away.iter().take(n) {
        s.cfg.bar.arrange(&plugs, *m, Reach::Here, |r| r.order.retain(|o| o != i));
    }
    n < away.len()
}

/// A scene as it is at first, for whoever shows it.
pub struct Exposed {
    pub st: Box<State>,
    pub what: What,
    pub ctx: Ctx,
    pub size: (f32, f32),
    /// How large it is beside the notes, and where.
    pub k: f32,
    pub at: Rect,
}
impl Exposed {
    /// `scale`: pixels in a unit, so that it lies on whole ones. `look`: another theme than the one that is worn.
    pub fn new(st: &State, sh: &Shared, ctx: Ctx, s: &Scene, scale: f32, look: Option<&str>) -> Exposed {
        let mut made = Box::new(if s.sight.plays() { skit::made(st, s.sight, |_| None) } else { made(st, s.sight) });
        if look.is_some() {
            // How tall a panel is may depend on it too.
            crate::render::dress(&mut made, look, st.pal.dark);
        }
        let (w, h) = s.sight.room();
        let ctx = Ctx { docked: false, monitor: made.main, w, h, ..ctx };
        let what = s.sight.what();
        let size = views::size(&made, sh, ctx, &what);
        let k = s.most.min(s.room.w / size.0).min(s.room.h / size.1);
        let (w, h) = (size.0 * k, size.1 * k);
        let at = rect(((s.room.cx() - w / 2.0) * scale).round() / scale, ((s.room.cy() - h / 2.0) * scale).round() / scale, w, h);
        Exposed { st: made, what, ctx, size, k, at }
    }
    /// What is shown just now, where that has a name.
    pub fn name(&self) -> &'static str {
        if matches!(self.what, What::Quick(_)) {
            tr(theme::find(&self.st.cfg.look.scheme).name)
        } else {
            ""
        }
    }
}

struct Play {
    scene: Scene,
    slide: Slide,
    surface: Box<Surface>,
    st: Box<State>,
    ctx: Ctx,
    scale: f32,
    size: (f32, f32),
    begun: Instant,
    beat: u32,
    /// Pictures that are on their way.
    waits: Vec<String>,
    name: Option<Layer>,
}
struct Lit {
    rail: Rail,
    slide: Slide,
    track: SpriteVisual,
    fill: SpriteVisual,
}
/// One panel, or several things that play together.
enum Show {
    Play(Box<Play>),
    Skit(Box<Skit>),
}
impl Show {
    fn new(cx: &Cx, host: &ContainerVisual, scene: Scene) -> Result<Show> {
        Ok(if scene.sight.plays() { Show::Skit(Box::new(Skit::new(cx, host, scene)?)) } else { Show::Play(Box::new(Play::new(cx, host, scene, None)?)) })
    }
    fn scene(&mut self) -> &mut Scene {
        match self {
            Show::Play(p) => &mut p.scene,
            Show::Skit(s) => &mut s.scene,
        }
    }
    fn slide(&self) -> &Slide {
        match self {
            Show::Play(p) => &p.slide,
            Show::Skit(s) => &s.slide,
        }
    }
    fn at(&self, k: f32) -> (f32, f32) {
        match self {
            Show::Play(p) => p.at(k),
            Show::Skit(s) => s.at(k),
        }
    }
    fn tick(&mut self, now: Instant) -> Option<Instant> {
        match self {
            Show::Play(p) => p.surface.tick(now),
            Show::Skit(s) => s.tick(now),
        }
    }
    fn remove(&self) {
        let v = &self.slide().visual;
        let _ = v.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(v));
    }
}
#[derive(Default)]
pub struct Showcase {
    play: Option<Show>,
    /// Those on their way out, and until when.
    old: Vec<(Show, Instant)>,
    lit: Option<Lit>,
    /// The butter that is the dot of the number.
    block: Block,
}
impl Showcase {
    /// Bring it to what the page says now. The rest is as with `Whirls::update`.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        cx: &Cx,
        host: &ContainerVisual,
        (new, rail, perch): (Option<Scene>, Option<Rail>, Option<Perch>),
        by: (f32, f32),
        on: Option<Spring>,
        now: Instant,
        gone: &mut Gone,
    ) -> Result<()> {
        self.rail(cx, host, rail, by, on, now, gone)?;
        self.block.update(cx, host, perch, gone)?;
        let first = self.play.is_none() && self.old.is_empty();
        if let Some(p) = self.play.take_if(|p| {
            let was = *p.scene();
            new.is_none_or(|n| (n.sight, n.room.w, n.room.h) != (was.sight, was.room.w, was.room.h))
        }) {
            let time = cx.motion.content_out();
            fade(&p.slide().visual, None, 0.0, time, Duration::ZERO)?;
            self.old.push((p, Instant::now() + time + LATE));
        }
        let Some(scene) = new else { return Ok(()) };
        match &mut self.play {
            Some(p) => {
                *p.scene() = scene;
                let (x, y) = p.at(cx.scale);
                p.slide().ride((x, y), by, on, now)
            }
            none => {
                let p = none.insert(Show::new(cx, host, scene)?);
                let (x, y) = p.at(cx.scale);
                let still = cx.motion.follow().is_none();
                // The first one opens with the panel. Another one rises a little into its place.
                p.slide().go(x, if first || still { y } else { y + 12.0 * cx.scale }, None, now)?;
                p.slide().go(x, y, cx.motion.follow(), now)?;
                if !first {
                    fade(&p.slide().visual, Some(0.0), 1.0, cx.motion.content_in(), cx.motion.content_out().mul_f32(0.5))?;
                }
                Ok(())
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn rail(&mut self, cx: &Cx, host: &ContainerVisual, new: Option<Rail>, by: (f32, f32), on: Option<Spring>, now: Instant, gone: &mut Gone) -> Result<()> {
        let Some(rail) = new else {
            if let Some(l) = self.lit.take() {
                gone.push((host.clone(), l.slide.visual.cast()?, now));
            }
            return Ok(());
        };
        let r = px(rail.r, cx.scale);
        let c = &cx.gfx.compositor;
        let was = self.lit.as_ref().map(|l| l.rail);
        let l = match &mut self.lit {
            Some(l) => l,
            none => {
                let slide = Slide::new(cx.gfx)?;
                let make = |col| -> Result<SpriteVisual> {
                    let v = c.CreateSpriteVisual()?;
                    v.SetBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(col))?)?;
                    slide.visual.Children()?.InsertAtTop(&v)?;
                    Ok(v)
                };
                let (track, fill) = (make(cx.st.pal.track)?, make(cx.st.pal.text)?);
                host.Children()?.InsertAtTop(&slide.visual)?;
                slide.go(r.x, r.y, None, now)?;
                none.insert(Lit { rail, slide, track, fill })
            }
        };
        l.rail = rail;
        for v in [&l.track, &l.fill] {
            v.SetSize(Vector2 { X: r.w.max(1.0), Y: r.h })?;
        }
        if was.is_some_and(|w| w.r != rail.r) || by != (0.0, 0.0) {
            l.slide.ride((r.x, r.y), by, on.or(cx.motion.follow()), now)?;
        }
        if was.is_some_and(|w| (w.page, w.runs) == (rail.page, rail.runs)) {
            return Ok(());
        }
        // The compositor fills it, however long it takes.
        let a = c.CreateScalarKeyFrameAnimation()?;
        let line = c.CreateLinearEasingFunction()?;
        if rail.runs {
            a.InsertKeyFrame(0.0, 0.0)?;
        }
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &line)?;
        a.SetDuration(span(if rail.runs { rail.stays } else { cx.motion.content_in().max(Duration::from_millis(1)) }))?;
        l.fill.StartAnimation(h!("Scale.Y"), &a)
    }
    /// One step of what goes on in it. Says when the next one is due, if there is one.
    pub fn step(&mut self, cx: &Cx) -> Result<Option<Duration>> {
        let (next, look) = match &mut self.play {
            Some(Show::Play(p)) => p.step(cx)?,
            Some(Show::Skit(s)) => return s.step(cx),
            None => return Ok(None),
        };
        if let Some(look) = look {
            self.wear(cx, look)?;
        }
        Ok(next)
    }
    /// The panel in another theme takes the place of the one before: it comes to light over it, and may be of another size.
    fn wear(&mut self, cx: &Cx, look: &str) -> Result<()> {
        let was = match self.play.take() {
            Some(Show::Play(p)) => p,
            other => {
                self.play = other;
                return Ok(());
            }
        };
        let host: ContainerVisual = was.slide.visual.Parent()?;
        let mut p = Play::new(cx, &host, was.scene, Some(look))?;
        (p.begun, p.beat) = (was.begun, was.beat);
        let (x, y) = p.at(cx.scale);
        p.slide.go(x, y, None, Instant::now())?;
        const TIME: Duration = Duration::from_millis(420);
        fade(&p.slide.visual, Some(0.0), 1.0, TIME, Duration::ZERO)?;
        fade(&was.slide.visual, None, 0.0, TIME.mul_f32(0.5), TIME.mul_f32(0.5))?;
        // One name after the other, or both could be read at once.
        if let (Some(a), Some(b)) = (&was.name, &p.name) {
            fade(&a.visual, None, 0.0, TIME.mul_f32(0.35), Duration::ZERO)?;
            fade(&b.visual, Some(0.0), 1.0, TIME.mul_f32(0.5), TIME.mul_f32(0.35))?;
        }
        self.old.push((Show::Play(was), Instant::now() + TIME + LATE));
        self.play = Some(Show::Play(Box::new(p)));
        Ok(())
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        self.old.retain(|(p, t)| {
            if now >= *t {
                p.remove();
            }
            now < *t
        });
        self.old.iter().map(|o| o.1).chain(self.play.as_mut().and_then(|p| p.tick(now))).chain(self.block.tick(now)).min()
    }
    pub fn plays(&self) -> bool {
        self.play.is_some()
    }
    #[cfg(test)]
    pub fn shows(&self) -> Option<Sight> {
        self.play.as_ref().map(|p| match p {
            Show::Play(p) => p.scene.sight,
            Show::Skit(s) => s.scene.sight,
        })
    }
    /// All that was due in it has been done.
    #[cfg(test)]
    pub fn over(&self) -> bool {
        self.play.as_ref().is_some_and(|p| matches!(p, Show::Skit(s) if s.over()))
    }
    /// Where the block is.
    #[cfg(test)]
    pub fn seat(&self) -> Option<Seat> {
        self.block.seat()
    }
    /// How many there are, with those on their way out.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.play.is_some() as usize + self.old.len()
    }
}
/// What the panel in a scene is painted with: its own state, on a screen of its own.
fn inside<'a>(cx: &'a Cx, st: &'a State, ctx: Ctx, scale: f32) -> Cx<'a> {
    Cx { gfx: cx.gfx, st, motion: cx.motion, ctx, scale, lens: cx.lens, now: Instant::now() }
}
impl Play {
    fn new(cx: &Cx, host: &ContainerVisual, scene: Scene, look: Option<&str>) -> Result<Play> {
        let Exposed { st, what, ctx, size, k, .. } = Exposed::new(cx.st, &cx.gfx.shared, cx.ctx, &scene, cx.scale, look);
        let scale = cx.scale * k;
        let inner = inside(cx, &st, ctx, scale);
        let style = GlassStyle::new(cx.gfx, Backdrop::Solid, scale, 0.6 * cx.st.pal.shade)?;
        let surface = Surface::new(&inner, &style, (size.0 * scale, size.1 * scale), &what, rect(0.0, 0.0, size.0, size.1), (0.5, 0.5))?;
        let slide = Slide::new(cx.gfx)?;
        slide.visual.Children()?.InsertAtTop(&surface.glass.root)?;
        surface.glass.show()?;
        host.Children()?.InsertAtTop(&slide.visual)?;
        let mut p = Play { scene, slide, surface, st, ctx, scale, size, begun: Instant::now(), beat: 0, waits: vec![], name: None };
        p.ask(cx);
        p.call_it(cx)?;
        Ok(p)
    }
    /// Its upper left corner, in pixels.
    fn at(&self, k: f32) -> (f32, f32) {
        let (r, w, h) = (self.scene.room, self.size.0 * self.scale, self.size.1 * self.scale);
        ((r.cx() * k - w / 2.0).round(), (r.cy() * k - h / 2.0).round())
    }
    /// The pictures it needs are asked for as all others are, and come from there.
    fn ask(&mut self, cx: &Cx) {
        for k in self.st.wanted.borrow_mut().drain() {
            if self.waits.contains(&k) {
                continue;
            }
            if !cx.st.icons.borrow().contains_key(&k) {
                cx.st.wanted.borrow_mut().insert(k.clone());
            }
            self.waits.push(k);
        }
    }
    /// Those that have come. Says whether there are any.
    fn fetch(&mut self, cx: &Cx) -> bool {
        let all = cx.st.icons.borrow();
        let was = self.waits.len();
        self.waits.retain(|k| {
            let Some(Some(b)) = all.get(k) else { return true };
            self.st.icons.borrow_mut().insert(k.clone(), Some(b.clone()));
            false
        });
        self.waits.len() != was
    }
    fn paint(&mut self, cx: &Cx, news: u32) -> Result<()> {
        let (what, r) = (self.surface.what.clone(), self.surface.rect);
        let on = cx.motion.follow();
        let inner = inside(cx, &self.st, self.ctx, self.scale);
        self.surface.update(&inner, &what, r, news, on)?;
        while self.surface.is_behind() {
            self.surface.fill_in(&inner)?;
        }
        self.ask(cx);
        Ok(())
    }
    /// The name of what is shown just now, beside it.
    fn call_it(&mut self, cx: &Cx) -> Result<()> {
        if self.scene.sight != Sight::Themes || self.scene.name.w <= 0.0 {
            return Ok(());
        }
        let (k, r) = (cx.scale, self.scene.name);
        let says = tr(theme::find(&self.st.cfg.look.scheme).name);
        let l = cx.gfx.layer()?;
        l.paint(r.w, r.h, k, |p| p.text(says, p.area(), Ui::style(14.0, 600, cx.st.pal.text, Align::Left)))?;
        let (at, to) = (self.at(k), px(r, k));
        l.visual.SetOffset(Vector3 { X: to.x - at.0, Y: to.y - at.1, Z: 0.0 })?;
        self.slide.visual.Children()?.InsertAtTop(&l.visual)?;
        self.name = Some(l);
        Ok(())
    }
    /// When the next step is due, and the theme it wants to be seen in.
    fn step(&mut self, cx: &Cx) -> Result<(Option<Duration>, Option<&'static str>)> {
        let ms = Duration::from_millis;
        if !self.waits.is_empty() && self.fetch(cx) {
            self.paint(cx, topic::ICONS | topic::LISTS)?;
        }
        // Only until the pictures are there.
        let soon = (!self.waits.is_empty() && self.begun.elapsed() < ms(4000)).then_some(ms(60));
        if cx.motion.follow().is_none() {
            return Ok((soon, None));
        }
        let mut look = None;
        let t = self.begun.elapsed();
        let next = match self.scene.sight {
            Sight::Themes => {
                let due = ms(1700) + ms(1900) * self.beat;
                if t < due {
                    return Ok((Some(soon.map_or(due - t, |s| s.min(due - t))), None));
                }
                self.beat += 1;
                let now = theme::ALL.iter().position(|x| x.id == self.st.cfg.look.scheme).unwrap_or(0);
                look = Some(theme::ALL[(now + 1) % theme::ALL.len()].id);
                Some(ms(1900))
            }
            Sight::Clips => {
                // Three are chosen, one after the other, and then none any more.
                const AT: [u64; 5] = [1100, 1800, 2500, 5600, 6400];
                let round = t.as_millis() as u64 % 7000;
                let n = AT.iter().take_while(|a| **a <= round).count();
                let picked: Vec<u64> = if n > 3 { vec![] } else { [0, 2, 3].iter().take(n).filter_map(|i| self.st.clips.get(*i).copied()).collect() };
                if picked != self.st.picked {
                    self.st.picked = picked;
                    self.paint(cx, topic::LISTS | topic::VIEW)?;
                }
                Some(ms(AT.get(n).map_or(7000 + AT[0], |a| *a) - round))
            }
            Sight::Screens => {
                // All of them have everything, then one widget after the other melts away at the sides. After a while it begins again.
                const FIRST: u64 = 1000;
                const EACH: u64 = 330;
                const ROUND: u64 = 9000;
                let round = t.as_millis() as u64 % ROUND;
                let n = if round < FIRST { 0 } else { (round - FIRST) / EACH + 1 };
                let mut more = true;
                if self.beat != n as u32 + 1 {
                    self.beat = n as u32 + 1;
                    more = lighten(&mut self.st, n as usize);
                    self.paint(cx, topic::VIEW)?;
                }
                Some(ms(if more { FIRST + n * EACH } else { ROUND } - round))
            }
            Sight::Call => {
                self.beat += 1;
                let s = t.as_secs_f32();
                // One of them speaks, then somebody answers.
                let turn = (s / 2.4) as usize % 3;
                let loud = |on: bool, f: f32| if on { (12.0 + 9.0 * (s * f).sin() + 5.0 * (s * f * 2.3).sin()).clamp(3.0, 26.0) as u8 } else { 0 };
                self.st.levels = [loud(turn == 1, 6.1), loud(turn != 1, 5.3)];
                let who = vec![["1001", "1000", "1002"][turn].to_string()];
                let news = who != self.st.company.speaking;
                self.st.company.speaking = who;
                let inner = inside(cx, &self.st, self.ctx, self.scale);
                self.surface.page.hears(&inner)?;
                if news {
                    self.surface.page.speaks(&inner)?;
                }
                if self.beat % 8 == 0 {
                    self.surface.page.second(&inner)?;
                }
                Some(ms(125))
            }
            _ => None,
        };
        Ok(([soon, next].into_iter().flatten().min(), look))
    }
}
