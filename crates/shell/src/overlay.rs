//! One screen: its two windows, the islands and whatever is open above them. The window of the settings is one too, with
//! nothing but a page in it.
use crate::layout::{self, Run};
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::views::bar::START;
use crate::win;
use smooth_compose::glass::{fade, go, zoom};
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::talk::{self, Bubble, Light, Line};
use smooth_compose::thumbs::{Ride, Shot};
use smooth_compose::{tally, Align, Backdrop, Bitmap, Gfx, Glass, GlassStyle, Layer, Shape, TextStyle, Thumbs};
use smooth_core::color::{rgb, Color};
use smooth_core::config::{Edge, Island, Width};
use smooth_core::layout::carried;
use smooth_core::packet::Say;
use smooth_core::zones::Zone;
use smooth_core::{arrange, rect, Rect};
use smooth_motion::{Motion, Spring};
use smooth_platform::taskbar::{self, Place as StripAt, Strip};
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

pub(crate) mod actor;
mod air;
mod arrivals;
mod centre;
mod entrance;
pub(crate) mod guise;
mod pour;
mod switch;
mod table;
pub use table::reaches;
mod wings;
use entrance::Spreading;
pub use entrance::{Show, Waits};
pub use pour::Place as Bed;

/// The way a surface still has to go, for the pictures on it.
fn ride(s: &Surface, time: Duration) -> Ride {
    const STEP: f32 = 1.0 / 60.0;
    // Another compositor moves the pictures, and it is ahead of ours by about a frame. As that is never quite the same,
    // they are kept inside of where the glass is and where it was a moment ago.
    const AHEAD: f32 = 0.012;
    const APART: f32 = 0.03;
    let now = Instant::now();
    let (ax, ay) = s.glass.anchor();
    let at = |t: f32| {
        let then = |by: f32| s.glass.shape(now + Duration::from_secs_f32((t - by).max(0.0))).rect;
        let (r, a, b) = (then(AHEAD), then(0.0), then(APART));
        let (x, y) = (a.x.max(b.x), a.y.max(b.y));
        (t, rect(x, y, a.right().min(b.right()) - x, a.bottom().min(b.bottom()) - y), (r.x + r.w * ax, r.y + r.h * ay))
    };
    let mut steps = vec![at(0.0)];
    while steps.len() < 2 || steps.len() < 90 && !s.glass.settled(now + Duration::from_secs_f32(steps.len() as f32 * STEP)) {
        steps.push(at(steps.len() as f32 * STEP));
    }
    let end = s.glass.target();
    steps.push((steps.len() as f32 * STEP + APART, end.rect, (end.rect.x + end.rect.w * ax, end.rect.y + end.rect.h * ay)));
    Ride { steps, radius: end.radius, time }
}

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island of a screen a panel grows out of, if it does.
pub fn grows_from(st: &State, monitor: isize, w: &What) -> Option<Island> {
    if st.cfg.bar.floats() {
        None
    } else {
        panel_owner(st, monitor, w)
    }
}

/// The island that normally expands, even when the panel is set to float.
pub fn panel_owner(st: &State, monitor: isize, w: &What) -> Option<Island> {
    match w {
        // Whoever has taken the icons or the music off the bar still gets there with the keyboard: every bar has a clock.
        What::Quick(_) if st.row_on(monitor).has(Island::System) => Some(Island::System),
        What::Player if st.bar(monitor).has(Island::Music) => Some(Island::Music),
        What::Player => Some(Island::Status),
        What::Mail if st.mail_apart() => None,
        // Start is not among them: in place of the apps it would take away what it stands over.
        What::Home | What::Notes | What::Timer | What::Mail | What::Code | What::Quick(_) => Some(Island::Status),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Switch)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the clock and the icons, and what they are joined with, because something there has something to say.
    Clock,
    /// Nothing of it, but the windows of Alt+Tab are there, or a picture on the pointer.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Clock,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    /// `out`: what comes out alone.
    pub fn shows(self, out: &[Island], i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Clock => out.contains(&i),
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32)>,
    /// The screen where somebody has a widget or its edge in the hand. The others see what came of it.
    pub hand: Option<isize>,
    pub cargo: Option<Cargo>,
}

/// What is dragged hangs on the pointer by this part of its height, so that the place it goes to can be seen.
const HANGS: f32 = 0.86;

/// How long clicks may go where they went before.
const SOON: Duration = Duration::from_millis(15);

/// The ground under widgets that take up `r` together; in the dock it is a little smaller.
fn under(r: Rect, flat: bool, k: f32) -> Shape {
    let r = if flat { r.inset(2.0, 1.0) } else { r };
    Shape { rect: px(r, k), radius: (r.h / 2.0).min(24.0) * k }
}

/// A widget and where it is.
type Lies = (Island, Rect);
/// How what changes in the bar gets there.
/// How much is left of a shadow at the top of the screen.
const AT_THE_TOP: f32 = 0.6;
/// The picture behind the glass, with what would hide the words taken back.
fn veiled(b: &Rc<Bitmap>, v: smooth_core::color::Veil) -> Rc<Bitmap> {
    if v.is_none() {
        return b.clone();
    }
    let to: Vec<u8> = (0..=255).map(|i| (v.at(i as f32 / 255.0) * 255.0).round() as u8).collect();
    let mut px = b.bgra.to_vec();
    px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| (0..3).for_each(|i| p[i] = to[p[i] as usize]));
    Bitmap::new(b.w, b.h, px)
}

struct Turn {
    /// Where Start is among the apps, if it leaves them now.
    from: Option<Rect>,
    /// The point of the glass that stays while it grows.
    edge: (f32, f32),
    spring: Option<Spring>,
    /// Nothing was there yet.
    first: bool,
    now: Instant,
}

/// What the widgets of one run lie on, and what takes it along with them.
struct Ground {
    run: Run,
    glass: Glass,
    carrier: Carrier,
    /// It is all there is of the dock.
    lone: bool,
    /// How far it sways, if it does.
    swaying: f32,
    /// It goes back under this one, or fades where it is.
    leaving: bool,
    /// When it is out of sight.
    until: Option<Instant>,
}

/// The two windows of a screen. They are there before anything can be painted, so that Explorer can keep the space for the bar
/// free while that is being done.
pub struct Windows {
    m: Monitor,
    show: isize,
    input: isize,
    strip: Option<Strip>,
}
impl Windows {
    pub fn new(m: &Monitor) -> Result<Windows> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Ok(Windows { m: m.clone(), show, input, strip: None })
    }
    pub fn of(&self, m: &Monitor) -> bool {
        self.m == *m
    }
    pub fn reserve(&mut self, st: &State, on: bool) -> Option<StripAt> {
        keep_free(&mut self.strip, st, &self.m, self.show, on)
    }
}
impl Drop for Windows {
    fn drop(&mut self) {
        if self.show != 0 {
            win::destroy(self.input);
            win::destroy(self.show);
        }
    }
}
/// Keep maximised windows off the bar. Says where, if that is news.
fn keep_free(strip: &mut Option<Strip>, st: &State, m: &Monitor, show: isize, on: bool) -> Option<StripAt> {
    if !on {
        *strip = None;
        return None;
    }
    let height = (layout::strip(st) * m.scale * st.size()).round() as i32;
    let place = taskbar::place(show, m, st.cfg.bar.edge == Edge::Top, height);
    strip.get_or_insert_with(|| Strip::new(place, win::STRIP)).moved(place)
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    /// The pictures of Alt+Tab, in the middle of the screen.
    Centre,
    Sheet,
    Pop,
    Bar(Island),
    /// A finished download, in the list over their parcel.
    Arrival(u16),
    /// The page of the welcome, under all of these.
    Table,
    /// The bar, while it is something else.
    Guise,
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    pub input_bounds: (i32, i32, i32, i32),
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    /// What the bar turns into lies just above it.
    front: ContainerVisual,
    guise: Option<Box<Surface>>,
    /// The words and the wave on it, while it dictates.
    voice: Option<guise::Voice>,
    /// The two of them end where the ground does, as long as that has another width; and until when.
    hem: Option<Option<Instant>>,
    /// Between the two: the finished downloads.
    shelf: ContainerVisual,
    arrived: Vec<(u64, Box<Surface>)>,
    /// What they lie in, while there is a list. Those whose parcel has gone fade.
    fan: Option<arrivals::Fan>,
    fans: Vec<(arrivals::Fan, Instant)>,
    /// It was there already, in other colours.
    fan_again: bool,
    touch: Touch,
    /// The dock under the islands, in what takes it over the edge and back.
    slab: ContainerVisual,
    block: Glass,
    block_style: GlassStyle,
    /// Where the dock is, in units of the interface.
    dock: Option<Rect>,
    /// Its other pieces, and the group the block belongs to.
    wings: Vec<wings::Wing>,
    main: Zone,
    /// It has just joined the edge or left it.
    morph: bool,
    style: GlassStyle,
    /// What lies on the dock, and the music, which can be taller than it.
    bare: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    thumbs_for: Vec<Shot>,
    strip: Option<Strip>,
    pub bar: Vec<(Island, Box<Surface>)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    /// Those that sway, and how far.
    swaying: Vec<(Island, f32)>,
    grounds: Vec<Ground>,
    /// What a ground is made of in the dock while its widgets are arranged.
    card: GlassStyle,
    /// Around those that would be joined now.
    offer: Option<Frame>,
    /// Where what is in the hand would land.
    landing: Option<Frame>,
    /// The widgets were arranged when this was last looked at.
    arranged: bool,
    /// The widgets this screen has, wherever there is something to see of them.
    row: Vec<Island>,
    /// What comes out alone.
    out: Vec<Island>,
    pub pop: Option<Box<Surface>>,
    /// The page of a window, or the windows of Alt+Tab.
    sheet: Option<Box<Surface>>,
    /// The row for these, out of sight, and what makes room for it while it is there.
    kept: Option<Box<Surface>>,
    windows_at: Option<views::switcher::Place>,
    /// The same windows as pictures. It is made and kept with the row.
    centre: Option<centre::Centre>,
    /// When the live pictures on it are let go of, if nobody looks at them, and whether some are still to be made.
    wall_at: Option<Instant>,
    /// A window has gone since the windows of Alt+Tab were shown.
    lifted: bool,
    wall_grows: bool,
    menu: Option<Box<Surface>>,
    tip: Option<Box<Surface>>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Box<Surface>>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Box<Surface>, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    /// Where the widgets are when none of them is in a hand.
    slots: Vec<Lies>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    /// When to tell Windows where clicks go, now that something has changed. Until then nothing moves later because of it.
    pub unmasked: Option<Instant>,
    pub side: Side,
    /// The clock is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
    /// How it comes the first time, how tall the taskbar of Windows is that it takes the place of, and how much later than
    /// on the main screen.
    coming: (Show, f32, Duration),
    /// It has not come yet, or only its ground has, and goes on with `enter`.
    waits: Option<Waits>,
    /// How much taller than usual its ground is until then, and until there is room for it.
    tall: f32,
    /// Windows still reach under it.
    cramped: bool,
    /// Until when what lies on it is still rising into its place.
    rising: Option<Instant>,
    /// While the bar is spreading out.
    spreading: Option<Spreading>,
    /// What the packet says, and whether it is still writing.
    talk: Option<(Bubble, bool)>,
    passing: Option<(Line, Instant)>,
    /// The very first opening is on its way here.
    pouring: Option<pour::Pouring>,
    /// The light in the ground that goes with it, and until when.
    lights: Vec<(Light, Instant)>,
    /// The welcome, and whether the bar goes with it at this moment.
    table: Option<table::Table>,
    warm: table::Warm,
    with_body: bool,
}

impl Overlay {
    /// `covered`: something is full screen there, so it starts out of sight. `game`: as after `vanish`.
    pub fn new(gfx: &Rc<Gfx>, st: &State, mut w: Windows, covered: bool, game: bool) -> Result<Overlay> {
        let mut o = Self::inside(gfx, st, &w.m, w.show, w.input)?;
        o.strip = w.strip.take();
        // From now on they are its own.
        w.show = 0;
        if covered {
            (o.side, o.kept_off) = (Side::Gone, true);
        } else {
            win::visible(o.show, true);
        }
        if !game {
            win::visible(o.input, true);
        }
        Ok(o)
    }
    /// One that nobody sees, and what is on it, to be filmed.
    #[cfg(test)]
    pub fn offstage(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<(Overlay, Visual)> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        let o = Self::inside(gfx, st, m, show, input)?;
        let root = o.off()?;
        Ok((o, root))
    }
    /// All of it, where it is.
    #[cfg(test)]
    pub fn root(&self) -> Result<Visual> {
        self._target.Root()
    }
    /// All of it, out of its window.
    pub fn off(&self) -> Result<Visual> {
        let root = self._target.Root()?;
        self._target.SetRoot(None)?;
        Ok(root)
    }
    /// Inside an ordinary window, which is not a screen and has no bar. It belongs to this from now on. `m` is the inside of the window.
    pub fn window(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        Self::inside(gfx, st, m, m.id, m.id)
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.size();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        let slab = c.CreateContainerVisual()?;
        let block = Glass::new(gfx, (m.w as f32, m.h as f32))?;
        slab.Children()?.InsertAtTop(&block.root)?;
        root.Children()?.InsertAtTop(&slab)?;
        root.Children()?.InsertAtTop(&bars)?;
        let front = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&front)?;
        let shelf = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&shelf)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx {
                docked: false,
                apps: 0,
                monitor: m.id,
                w: m.w as f32 / scale,
                h: m.h as f32 / scale,
                widths: Default::default(),
                room: Default::default(),
                lines: 0,
                runs: 0,
                mail: true,
                night: false,
            },
            m: m.clone(),
            scale,
            show,
            input,
            input_bounds: (0, 0, 1, 1),
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            front,
            guise: None,
            voice: None,
            hem: None,
            shelf,
            arrived: vec![],
            fan: None,
            fans: vec![],
            fan_again: false,
            touch,
            slab,
            block,
            // The colours come with the first look at the settings.
            block_style: GlassStyle::new(gfx, Backdrop::Slab, scale, Self::shadow(st))?,
            dock: None,
            wings: vec![],
            main: layout::main(st, Ctx { docked: false, apps: 0, monitor: m.id, w: 0.0, h: 0.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }),
            morph: false,
            bare: GlassStyle::new(gfx, Backdrop::Bare, scale, 0.0)?,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(gfx, show),
            thumbs_at: None,
            thumbs_for: vec![],
            strip: None,
            bar: vec![],
            carriers: vec![],
            swaying: vec![],
            grounds: vec![],
            card: GlassStyle::new(gfx, Backdrop::Card, scale, 0.0)?,
            offer: None,
            landing: None,
            arranged: false,
            row: st.bar(m.id).order.clone(),
            out: st.sentinels(m.id),
            pop: None,
            sheet: None,
            kept: None,
            windows_at: None,
            centre: None,
            wall_at: None,
            lifted: false,
            wall_grows: false,
            menu: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            fading_drags: vec![],
            held: None,
            slots: vec![],
            region: vec![],
            unmasked: None,
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            hide_at: None,
            coming: Default::default(),
            waits: None,
            tall: 0.0,
            cramped: false,
            rising: None,
            spreading: None,
            talk: None,
            passing: None,
            pouring: None,
            lights: vec![],
            table: None,
            warm: Default::default(),
            with_body: false,
        };
        o.block.style(&o.block_style, &st.pal, Duration::ZERO)?;
        Ok(o)
    }
    /// A picture behind everything, for films of it.
    #[cfg(test)]
    pub fn scenery(&self, b: &Rc<Bitmap>) -> Result<()> {
        let l = self.gfx.layer()?;
        l.paint(self.m.w as f32, self.m.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
        self.bars.Parent()?.Children()?.InsertAtBottom(&l.visual)
    }
    /// How many live pictures there are, and whether they are on their way out.
    #[cfg(test)]
    pub fn pictured(&self) -> (usize, bool) {
        (self.thumbs.count(), self.thumbs.leaving().is_some())
    }
    #[cfg(test)]
    pub fn leaving(&self) -> usize {
        self.leaving.len()
    }
    /// At the top it falls on the windows below, which are often white there, so it is a lighter one.
    pub fn shadow(st: &State) -> f32 {
        st.pal.shade * st.cfg.look.shadow.part() * if st.cfg.bar.edge == Edge::Top { AT_THE_TOP } else { 1.0 }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    /// Pixels of the desktop as units of the interface on this screen.
    pub fn desktop_point(&self, sx: i32, sy: i32) -> (f32, f32) {
        self.point(sx - self.m.x, sy - self.m.y)
    }

    /// How far islands and bar go to be over the edge.
    fn over_edge(&self, st: &State) -> f32 {
        if st.cfg.bar.edge == Edge::Bottom {
            76.0 * self.scale
        } else {
            -76.0 * self.scale
        }
    }
    /// What an island is made of.
    fn stuff<'a>(st: &State, i: Island, [glass, bare]: [&'a GlassStyle; 2]) -> &'a GlassStyle {
        // The buttons for arranging do not lie on the dock.
        if st.cfg.bar.dock() && i != Island::Tools {
            bare
        } else {
            glass
        }
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    /// `time`: how long the old colours take to turn into the new ones, zero for at once.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>, time: Duration) -> Result<()> {
        // Whatever still shows it holds on to it by itself.
        self.wall = None;
        self.forget_row();
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                let b = veiled(b, st.pal.veil);
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(&b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        // At once means that something may be lost, the pictures of the shadows too.
        let again = |old: &GlassStyle, b: Backdrop| if time.is_zero() { GlassStyle::new(&self.gfx, b, self.scale, Self::shadow(st)) } else { Ok(old.like(b, Self::shadow(st))) };
        let slab = if solid || !st.cfg.look.bar_clear { Backdrop::Slab } else { backdrop.clone() };
        let (style, block) = (again(&self.style, backdrop)?, again(&self.block_style, slab)?);
        (self.style, self.block_style) = (style, block);
        if time.is_zero() {
            (self.bare, self.card) = (GlassStyle::new(&self.gfx, Backdrop::Bare, self.scale, 0.0)?, GlassStyle::new(&self.gfx, Backdrop::Card, self.scale, 0.0)?);
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        // As in `refresh`, one that fails does not keep the others from it.
        let mut done = Ok(());
        for (i, s) in &mut self.bar {
            done = done.and(s.redo(&cx, Self::stuff(st, *i, [&self.style, &self.bare]), time));
        }
        for s in [&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten().chain(self.centre.as_mut().map(|c| &mut c.s)) {
            done = done.and(s.redo(&cx, &self.style, time));
        }
        done = done.and(self.restyle_guise(st, motion, time));
        // What is leaving keeps its old looks, so it must not come back.
        for (s, _) in &mut self.leaving {
            s.origin = None;
        }
        self.restyle_arrivals();
        if time.is_zero() {
            self.clear_table();
        } else {
            done = done.and(self.washes(st, motion).map(|_| ()));
        }
        self.block.style(&self.block_style, &st.pal, time)?;
        self.wings.iter().try_for_each(|w| w.glass.style(&self.block_style, &st.pal, time))?;
        for g in &self.grounds {
            g.glass.style(self.ground_style(st), &st.pal, time)?;
        }
        for f in [self.offer.take(), self.landing.take()].into_iter().flatten() {
            self.bars.Children()?.Remove(&f.visual)?;
        }
        self.target = None;
        done
    }

    /// The place that is open for what is in the hand, with those it would be joined with.
    pub fn offered(&self) -> Option<Rect> {
        self.offer.as_ref()?.at().map(|r| px(r, 1.0 / self.scale))
    }
    /// Fill the window with a page.
    pub fn fill(&mut self, st: &State, motion: Motion, what: &What, dirty: u32) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let r = rect(0.0, 0.0, self.ctx.w, self.ctx.h);
        match &mut self.sheet {
            // Under somebody's hand the size of the window changes at once; the page in it does not.
            Some(s) => s.update(&cx, what, r, dirty, views::manner(motion, what).glide.filter(|_| s.rect == r)),
            None => {
                let s = Surface::new(&cx, &self.style, (self.m.w as f32, self.m.h as f32), what, r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.sheet = Some(s);
                Ok(())
            }
        }
    }
    /// The window has this place and size now.
    pub fn fit(&mut self, m: Monitor) {
        (self.ctx.w, self.ctx.h) = (m.w as f32 / self.scale, m.h as f32 / self.scale);
        self.m = m;
        if let Some(s) = &self.sheet {
            let _ = s.glass.resize_overlay(self.m.w as f32, self.m.h as f32);
        }
    }
    /// Where the screen is from here, for the picture of its wallpaper.
    pub fn scene(&self, screen: Rect) {
        if let Some(s) = self.sheet.as_ref().filter(|_| matches!(self.style.backdrop, Backdrop::Wallpaper(_))) {
            let _ = s.glass.scene(screen.offset(-self.m.x as f32, -self.m.y as f32));
        }
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) -> Option<StripAt> {
        keep_free(&mut self.strip, st, &self.m, self.show, on)
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        let (m, h) = (&self.m, ((layout::strip(st) + if st.cfg.bar.dock() { layout::MARGIN } else { 4.0 - layout::MARGIN }) * self.scale).round() as i32);
        match st.cfg.bar.edge {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
        }
    }
    /// A window has come down to the edge here, or the last one has left it. Says whether that is news.
    pub fn join_edge(&mut self, on: bool) -> bool {
        let news = std::mem::replace(&mut self.ctx.docked, on) != on;
        self.morph |= news;
        news
    }
    /// Put the dock under its islands.
    fn lay(&mut self, st: &State, motion: Motion, held: bool, to: Option<(Rect, f32)>, now: Instant) -> Result<()> {
        let Some((r, round)) = to else {
            self.dock = None;
            return self.block.hide();
        };
        let s = self.grown(Shape { rect: px(r, self.scale), radius: round * self.scale });
        // At the edge it lies on nothing; a shadow would be a dark line along the windows above.
        self.block.shade(!self.ctx.docked, if self.dock.is_some() { motion.popover() } else { Duration::ZERO })?;
        if self.dock.replace(r).is_none() {
            self.block.set_anchor(0.5, if st.cfg.bar.edge == Edge::Bottom { 1.0 } else { 0.0 })?;
            self.block.move_to(s, None)?;
            return self.block.show();
        }
        if held {
            return Ok(());
        }
        match self.spreading.filter(|b| now < b.ends) {
            // It lies under the block, and still waits.
            Some(b) if now < b.begins => {
                let by = s.rect.x - self.block.target().rect.x;
                let seed = Shape { rect: b.seed.rect.offset(by, 0.0), ..b.seed };
                self.spreading = Some(Spreading { seed, ..b });
                self.block.spread(seed, s, motion.spread(), b.begins - now)
            }
            Some(_) => self.block.move_at(s, motion.spread().0, now),
            _ if self.waits == Some(Waits::Unseen) => self.block.move_at(s, None, now),
            None if self.with_body => self.block.move_at(s, self.body_spring(st, motion), now),
            None => self.block.move_at(s, if self.morph { motion.dock() } else { motion.room() }, now),
        }
    }
    /// Explorer knows nothing of it, or another copy sees to it.
    pub fn forget_strip(&mut self) {
        if let Some(s) = self.strip.take() {
            s.forget();
        }
    }

    /// Whether somebody could see a timer run here.
    pub fn counts(&self) -> bool {
        self.pop.iter().any(|s| s.page.out.hand.is_some()) || self.bar.iter().any(|(i, s)| self.shows(*i) && s.page.out.hand.is_some())
    }
    /// Nothing is news but that a second has gone by. A song that is looked at needs more than its digits.
    pub fn second(&mut self, st: &State, motion: Motion, shown: &Shown) -> Result<()> {
        if self.bar.iter().map(|b| &b.1).chain(&self.pop).any(|s| views::topics(&s.what) & views::topic::POSITION != 0) {
            return self.refresh(st, motion, shown, views::topic::POSITION);
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().map(|b| &mut b.1).chain(&mut self.pop).try_for_each(|s| s.page.second(&cx))
    }
    /// Paint what shows `news` where it lies. All that has another size or another place afterwards needs `refresh`.
    pub fn again(&mut self, st: &State, motion: Motion, news: u32) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().map(|b| &mut b.1).chain(&mut self.pop).try_for_each(|s| s.again(&cx, news))
    }
    /// What goes on in the notes of a version. Says when that goes on, if it does.
    pub fn perform(&mut self, st: &State, motion: Motion) -> Result<Option<Duration>> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.pop.as_mut().map_or(Ok(None), |s| s.page.showcase.step(&cx))
    }
    /// There is a scene for that.
    pub fn performs(&self) -> bool {
        self.pop.as_ref().is_some_and(|s| s.page.showcase.plays())
    }
    #[cfg(test)]
    pub fn pop_rect(&self) -> Option<Rect> {
        self.pop.as_ref().map(|s| s.rect)
    }
    #[cfg(test)]
    pub fn showcase(&self) -> Option<&crate::showcase::Showcase> {
        self.pop.as_ref().map(|s| &s.page.showcase)
    }
    /// Somebody in the call has begun to speak, or stopped. Nothing is painted.
    pub fn speaks(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().map(|b| &mut b.1).chain(&mut self.pop).try_for_each(|s| s.page.speaks(&cx))
    }
    /// How far programs are, under their icons. Nothing is painted for it.
    pub fn progress(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().filter(|b| b.0 == Island::Apps).try_for_each(|b| b.1.page.far_along(&cx))
    }
    /// The download in the parcel is further. Only that is painted again.
    pub fn further(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let Some((_, s)) = self.bar.iter_mut().find(|b| b.0 == Island::Parcel) else { return Ok(()) };
        let r = s.rect;
        s.update(&cx, &What::Island(Island::Parcel), r, views::topic::PLACES, None)
    }
    /// Only the number in it is another one.
    pub fn count(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let Some((_, s)) = self.bar.iter_mut().find(|b| b.0 == Island::Parcel) else { return Ok(()) };
        s.page.count(&cx)
    }
    /// How loud an app is, wherever this screen says it. Nothing else is painted for it.
    pub fn loud(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let music = self.bar.iter_mut().filter(|b| b.0 == Island::Music).map(|b| &mut b.1);
        music.chain(&mut self.tip).try_for_each(|s| s.page.loud(&cx, &s.what))
    }
    /// The call has got louder or quieter. Nothing is painted.
    pub fn hears(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().map(|b| &mut b.1).chain(&mut self.pop).try_for_each(|s| s.page.hears(&cx))
    }
    /// The same for each app in the mixer. Nothing is painted.
    pub fn glow(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        self.bar.iter_mut().map(|b| &mut b.1).chain(&mut self.pop).try_for_each(|s| s.page.glow(&cx))
    }
    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let mut done = self.set_out(st, motion, shown, dirty);
        while done.is_ok() && self.is_behind() {
            done = self.fill_in(st, motion);
        }
        done
    }
    /// Is there a panel that has set out, and nothing is on it yet?
    pub fn is_behind(&self) -> bool {
        self.bar.iter().map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu, &self.tip, &self.guise].into_iter().flatten()).any(|s| s.is_behind())
            || self.surface(Slot::Table).is_some_and(|s| s.is_behind())
    }
    pub fn fill_in(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let mut all = self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.guise].into_iter().flatten());
        all.try_for_each(|s| s.fill_in(&cx))?;
        self.table.as_mut().and_then(|t| t.page_mut()).map_or(Ok(()), |s| s.fill_in(&cx))
    }
    /// Everything finds its new place. Whoever calls this calls `fill_in` too, as soon as the compositor has heard of it.
    pub fn set_out(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let grown = panel.as_ref().and_then(|p| Some((grows_from(st, self.m.id, &p.what)?, views::size(st, &sh, self.ctx, &p.what))));
        tally::add(tally::What::Refresh, 1);
        self.ctx.mail = !self.alone;
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        // On whole pixels. Between two of them a widget would be a pixel wider here and narrower there, and be painted again
        // for nothing but being pushed aside.
        places.iter_mut().for_each(|p| p.1.x = (p.1.x * self.scale).round() / self.scale);
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let who = panel_owner(st, self.m.id, &What::Quick(Quick::Tray)).unwrap_or(Island::Status);
            let old = self.surface(Slot::Bar(who)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == who)) {
                let dx = old.rect.x - new.x;
                places.retain_mut(|(i, r)| {
                    r.x += dx;
                    *i == who || (r.x >= layout::MARGIN && r.right() <= self.ctx.w - layout::MARGIN)
                });
            }
        }
        self.row.clone_from(&st.bar(self.m.id).order);
        let was_out = std::mem::replace(&mut self.out, st.sentinels(self.m.id));
        if st.parcel_on(self.m.id) {
            self.out.push(Island::Parcel);
        }
        if self.alone {
            layout::gather(st, self.ctx, &mut places, &self.out);
        }
        // What is in the hand takes all along that it is joined with.
        let held = shown.held.filter(|_| shown.hand.is_none_or(|m| m == self.m.id));
        let hand = held.map(|h| st.row_on(self.m.id).mates(h.0)).unwrap_or_default();
        let slots = places.clone();
        if let Some(by) = held.and_then(|h| self.carried(&slots, &hand, h)) {
            places.iter_mut().filter(|p| hand.contains(&p.0)).for_each(|p| p.1.x += by);
        }
        let seen: Vec<Island> = places.iter().map(|p| p.0).filter(|i| !self.alone || self.out.contains(i)).collect();
        if let Some(first) = seen.first().filter(|_| self.alone) {
            // Nothing stands before it now.
            self.ctx.lines &= !(1 << *first as u32);
        }
        let runs = layout::runs(st, self.ctx, &seen, grown.map(|g| g.0), self.alone);
        let in_run = |i: Island| runs.iter().any(|r| r.who.contains(&i));
        // All that moves in the bar sets out at the same moment, however long painting takes.
        let now = Instant::now();
        // One widget that cannot be painted must not take the others with it. Each one stays known, or it could never be taken
        // away again. The first thing that went wrong is told at the end.
        let mut failed = Ok(());
        let mut note = |r: Result<()>| {
            if failed.is_ok() {
                failed = r;
            }
        };
        // Spread over the screen its pieces lie under the places the widgets have, also of what is in the hand: they show where it
        // would land. In one piece it stays as it is until that is let go.
        // The welcome and the bar are one, also while it goes.
        self.with_body = views::welcome::Body::here(st, self.ctx).is_some() || self.is_laid();
        let apart = self.spread_out() || layout::wings(st, self.ctx, &slots).len() + (layout::main(st, self.ctx) != Zone::Centre) as usize > 0;
        let ground = if apart { &slots } else { &places };
        note(self.lay_wings(st, motion, ground, &hand, now));
        let guise = self.guise_at(st, &places);
        let dock = layout::dock(st, self.ctx, ground);
        // Along the edge of the screen the ground stays as it is.
        let dock = match &guise {
            Some((_, r)) if !self.ctx.docked && st.turned(self.m.id).is_some() => dock.map(|d| (layout::under(st, self.ctx, *r), d.1)),
            _ => dock,
        };
        note(self.lay(st, motion, held.is_some() && !apart, dock, now));
        let morph = std::mem::take(&mut self.morph);
        let bottom = st.cfg.bar.edge == Edge::Bottom;
        let edge = if bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        let size = (self.m.w as f32, self.m.h as f32);
        if self.spreading.take_if(|s| now > s.ends).is_some() {
            self.bar.iter().map(|b| &b.1.glass).chain(self.grounds.iter().map(|g| &g.glass)).for_each(|g| note(g.set_anchor(edge.0, edge.1)));
        }
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let shuts = grown.is_none() && self.bar.iter().any(|b| !matches!(b.1.what, What::Island(_)));
        let mut old = std::mem::take(&mut self.bar);
        // A panel or a notification opening swings a little, and pushes the others along.
        let taller = |i: &Island, r: &Rect| old.iter().any(|b| b.0 == *i && r.h > b.1.rect.h);
        let room = match panel {
            // Nobody can see any of it yet.
            _ if self.waits.is_some() => None,
            // The islands ride on the dock, so both move alike.
            // Whatever is new now goes along with the edge. As long as only the block can be seen it is in its place in time.
            _ if self.spreading.is_some() => self.spreading.and_then(|b| b.hurry(now)).or(motion.spread().0),
            _ if self.with_body && !shuts && grown.is_none() => self.body_spring(st, motion),
            _ if morph => motion.dock(),
            _ if shuts => motion.shut(),
            _ if st.cfg.bar.dock() => motion.room(),
            None if !places.iter().any(|(i, r)| taller(i, r)) => motion.room(),
            _ => motion.panel(),
        };
        // A widget that is taken off goes where the gap closes, and a new one comes from where it opens.
        let (mut going, mut coming) = (vec![], vec![]);
        for (b, (_, r)) in old.iter().filter(|b| b.0 != Island::Tools).filter_map(|b| Some((b, places.iter().find(|p| p.0 == b.0 && !hand.contains(&p.0))?))) {
            let (to, live) = (px(*r, self.scale), b.1.glass.shape(now).rect);
            let was = b.1.glass.target().rect;
            going.extend([(was.x, to.x), (was.right(), to.right())]);
            coming.extend([(to.x, live.x), (to.right(), live.right())]);
        }
        [&mut going, &mut coming].into_iter().for_each(|l| l.sort_by(|a, b| a.0.total_cmp(&b.0)));
        // Start leaves the apps when it is joined, and goes back to them. It is one mark on its way, and not one that goes
        // and another that comes.
        let start = [Island::Apps, Island::Start].map(|i| old.iter().position(|b| b.0 == i).filter(|_| self.side.shows(&self.out, i)));
        let mark = |b: &(Island, Box<Surface>)| Some(b.1.glass.shape(now).rect.x + b.1.page.picture_at(START, now)?);
        let mut leaves = None;
        match (start, places.iter().any(|p| p.0 == Island::Start)) {
            ([Some(a), None], true) => {
                leaves = mark(&old[a]);
                old[a].1.page.give_away(START);
            }
            ([Some(a), Some(s)], false) => {
                if let Some(x) = mark(&old[s]) {
                    let x = x - old[a].1.glass.shape(now).rect.x;
                    old[a].1.page.take_over(START, x);
                    note(old[s].1.glass.hide());
                }
            }
            _ => {}
        }
        // The place it sets out from, on the way to the one it gets.
        let from = leaves.zip(places.iter().find(|p| p.0 == Island::Start)).map(|(x, p)| {
            let to = px(p.1, self.scale);
            Rect { x: x - (to.w - st.cfg.bar.icon_size * self.scale) / 2.0, ..to }
        });
        let edges = Turn { from, edge, spring: room.filter(|_| !unseen), first, now };
        let own = self.arrivals_own();
        note(self.lay_grounds(st, motion, &runs, (&places, &slots), &hand, &old, edges));
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now };
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|_| grown.is_some_and(|(owner, _)| owner == *i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = hand.contains(i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    let spring = room.filter(|_| !held && !unseen);
                    note(s.update(&cx, &what, *r, dirty, spring));
                    // All of this in any case: when painting is tried again, it counts as open already.
                    let settle = |s: &mut Surface| -> Result<()> {
                        s.divide(&cx, self.ctx.line(*i))?;
                        // It keeps its glass until the common ground has come to it, so nothing lies bare on the way.
                        let after = if in_run(*i) && !st.cfg.bar.dock() { motion.making_room().mul_f32(0.4) } else { Duration::ZERO };
                        let (time, after) = if unseen { Default::default() } else { (motion.popover(), after) };
                        s.glass.matter(!in_run(*i) && !(own && *i == Island::Parcel), time, after)?;
                        if opens || held {
                            s.glass.lift(0.0, motion.feedback())?;
                            // Panels lie above the other islands.
                            if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                                self.bars.Children()?.Remove(&c.visual)?;
                                self.bars.Children()?.InsertAtTop(&c.visual)?;
                            }
                        }
                        if matches!(i, Island::Apps | Island::Start) {
                            s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                        }
                        s.opened(&cx, panel.as_ref())
                    };
                    note(settle(&mut s));
                    self.bar.push((*i, s));
                }
                None => {
                    let make = || -> Result<(Box<Surface>, Carrier)> {
                        let s = Surface::new(&cx, Self::stuff(st, *i, [&self.style, &self.bare]), size, &what, *r, edge)?;
                        let c = Carrier::new(&self.gfx, &s.glass)?;
                        self.bars.Children()?.InsertAtTop(&c.visual)?;
                        Ok((s, c))
                    };
                    let (mut s, c) = match make() {
                        Ok(v) => v,
                        Err(e) => {
                            note(Err(e));
                            continue;
                        }
                    };
                    let settle = |s: &mut Surface| -> Result<()> {
                        s.divide(&cx, self.ctx.line(*i))?;
                        s.glass.matter(!in_run(*i), Duration::ZERO, Duration::ZERO)?;
                        if *i == Island::Start {
                            s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                        }
                        if let Some((x, on)) = leaves.filter(|_| *i == Island::Start).and_then(|x| Some((x, s.page.picture_at(START, now)?))) {
                            s.glass.show()?;
                            let to = s.glass.target();
                            s.glass.move_at(Shape { rect: Rect { x: x - on, ..to.rect }, ..to }, None, now)?;
                            s.glass.move_at(to, room, now)?;
                        } else if first || !self.side.shows(&self.out, *i) {
                            c.stow()?;
                            s.glass.show()?;
                        } else if self.waits.is_some() {
                            s.glass.show()?;
                        } else if let Some(b) = self.spreading {
                            s.glass.show()?;
                            self.joins(motion, s, !in_run(*i), b, now)?;
                        } else if self.rising.is_some_and(|t| now < t) {
                            s.glass.show()?;
                            s.glass.uncover((0.0, 0.0), None, entrance::MADE, motion.tide().1, true)?;
                        } else {
                            s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover())?;
                            // Not before the others have made way, or it lies over them.
                            fade(&s.glass.root, Some(0.0), 1.0, motion.popover(), motion.making_room().mul_f32(0.4))?;
                            if *i != Island::Tools {
                                let to = s.glass.target();
                                s.glass.move_at(Shape { rect: to.rect.offset(carried(&coming, to.rect.cx()) - to.rect.cx(), 0.0), ..to }, None, now)?;
                                s.glass.move_at(to, room, now)?;
                            }
                        }
                        s.opened(&cx, panel.as_ref())
                    };
                    note(settle(&mut s));
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            if i == Island::Start && !s.glass.visible() {
                // Its mark is with the apps again.
                let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
                self.leaving.push((s, c));
                continue;
            }
            let to = s.glass.target();
            // Where it is, and not in a corner of the screen.
            let mid = to.rect.center_point();
            note(s.glass.root.SetCenterPoint(Vector3 { X: mid.0, Y: mid.1, Z: 0.0 }));
            note(s.glass.pop_out(motion.popover()));
            if i != Island::Tools {
                note(s.glass.move_at(Shape { rect: to.rect.offset(carried(&going, to.rect.cx()) - to.rect.cx(), 0.0), ..to }, room, now));
            }
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }
        note(self.offer(st, motion, &runs, &slots));
        note(self.show_landing(st, motion, &hand, &slots));
        self.slots = slots;
        note(self.sway(st, motion, &hand));
        if self.side == Side::Clock && was_out != self.out {
            let out = self.out.clone();
            self.carry(st, motion, None, |i| Some(out.contains(&i)).filter(|on| *on != was_out.contains(&i)));
        }

        note(self.set_guise(st, motion, guise, dirty));
        if first {
            note(self.arrive(st, motion));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };

        // What floats: at most one popover, one menu, one tooltip.
        let windows = panel.as_ref().is_some_and(|p| in_the_middle(&p.what));
        let floating = panel.clone().filter(|p| grown.is_none() && !windows && !matches!(p.what, What::Welcome(_)));
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify && !st.cfg.bar.dock()).map(|i| i.1);
        // The mixer, and the list that may lie on it.
        let lines = [self.pop.as_ref(), self.bar.iter().find(|b| b.0 == Island::Trumpet).map(|b| &b.1)].into_iter().flatten().find(|s| s.what == crate::trumpet::PANEL).map(|s| s.rect);
        let whole = places
            .iter()
            .map(|i| i.1)
            .chain(self.docks().into_iter().map(|d| d.1))
            .reduce(|a, b| rect(a.x.min(b.x), a.y.min(b.y), a.right().max(b.right()) - a.x.min(b.x), a.bottom().max(b.bottom()) - a.y.min(b.y)))
            .unwrap_or_default();
        let list = self.arrivals_list();
        let tools = self.tools_below();
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                What::Asked => crate::asking::place(cx.ctx, s),
                // As wide as it is, it belongs to the screen, whatever it was opened from.
                What::Clips => layout::popover(st, cx.ctx, Rect { x: cx.ctx.w / 2.0, w: 0.0, ..p.from }, s),
                What::Menu(Menu::Places(who)) => layout::beside(st, cx.ctx, p.from, s, who.is_none(), lines.unwrap_or(p.from)),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                // Magnified apps reach above the bar.
                What::Tip(_) if list.is_some_and(|l| l.on(p.from)) => list.unwrap().beside(p.from, s, self.ctx.h),
                // Below the tools, as the picture is above them.
                What::Tip(_) if tools.is_some_and(|t| t.contains(p.from.cx(), p.from.cy())) => {
                    let (r, free) = (layout::above(st, cx.ctx, p.from, s, 9.0), layout::free(st, cx.ctx));
                    let y = tools.unwrap().bottom() + 6.0;
                    Rect { y: if y + s.1 <= free.bottom() { y } else { tools.unwrap().y - 6.0 - s.1 }, ..r }
                }
                What::Tip(_) | What::Packet | What::Level => layout::above(st, cx.ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 19.0 } else { 9.0 }),
                w if st.cfg.bar.floats() && panel_owner(st, self.m.id, w).is_some() || matches!(w, What::Start | What::Chat | What::Mail) => layout::popover(st, cx.ctx, p.from, s),
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        let dock: Vec<Rect> = self.docks().into_iter().map(|d| d.1).collect();
        // Menus belong to a point, tips are gone before anyone looks.
        let door = |p: &Panel, r: Rect| {
            let bar = places.iter().filter(|i| grown.is_none_or(|(owner, _)| owner != i.0)).map(|i| i.1).chain(dock.iter().copied());
            (!matches!(p.what, What::Menu(_) | What::Tip(_) | What::Packet | What::Level) && p.from != Rect::default()).then(|| layout::door(st.cfg.bar.edge, bar, p.from, r))
        };
        let slots = [(&mut self.pop, floating, edge), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip, edge)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    s.origin = door(&p, r);
                    // A menu somewhere else is another menu. One step further it hangs on the same corner.
                    let corners = |r: Rect| [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())];
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what && corners(r).iter().zip(corners(s.rect)).all(|(a, b)| *a != b);
                    let spring = match &p.what {
                        _ if jump => None,
                        w if s.what == *w => motion.follow().or(motion.panel()),
                        w if views::related(&s.what, w) || views::full(&s.what, w) => views::manner(motion, w).glide,
                        _ => motion.panel(),
                    };
                    note(s.update(&cx, &p.what, r, dirty, spring));
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let origin = door(&p, r);
                    // Called back while it is still on its way out: it turns around.
                    if let Some(i) = self.leaving.iter().position(|(s, _)| s.what == p.what && s.origin.is_some() && s.origin == origin && s.glass.leaving()) {
                        let mut s = self.leaving.remove(i).0;
                        note(s.glass.back(motion.folding()));
                        if !s.page.out.thumbs.is_empty() {
                            self.thumbs.back(motion.folding());
                        }
                        note(s.update(&cx, &p.what, r, u32::MAX, motion.follow()));
                        *slot = Some(s);
                        continue;
                    }
                    // It grows out of the icon it belongs to.
                    let grows = origin.filter(|_| !motion.reduced && p.from.w > 0.0 && !matches!(p.what, What::Windows(_)));
                    let make = || -> Result<Box<Surface>> {
                        let new = if grows.is_some() && !motion.content_out().is_zero() { Surface::empty } else { Surface::new };
                        let s = new(&cx, &self.style, size, &p.what, r, anchor)?;
                        self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                        Ok(s)
                    };
                    let mut s = match make() {
                        Ok(s) => s,
                        Err(e) => {
                            note(Err(e));
                            continue;
                        }
                    };
                    s.origin = origin;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ => origin.map_or((p.from.cx(), if bottom { r.bottom() } else { r.y }), |d| d.at),
                    };
                    if let Some(from) = grows {
                        note(s.unfold(&cx, from));
                        *slot = Some(s);
                        continue;
                    }
                    // What lies on the lines of the panel only gets its light, and nothing shines through it on the way.
                    if matches!(p.what, What::Menu(Menu::Places(_))) {
                        note(s.appear(motion.popover()));
                    } else {
                        note(s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), motion.popover()));
                    }
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    if matches!(s.what, What::Menu(Menu::Places(_))) {
                        note(s.glass.dim(motion.content_out()));
                    } else if !s.fold(&cx).unwrap_or(false) {
                        note(s.glass.pop_out(motion.popover().mul_f32(0.8)));
                    } else if let Some(d) = s.origin.filter(|_| !s.page.out.thumbs.is_empty()) {
                        self.thumbs.leave((d.at.0 * self.scale, d.at.1 * self.scale), motion.folding());
                    }
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        if st.main == self.m.id {
            st.on_bar.replace(places);
        }
        note(self.set_table(st, motion, whole, dirty));
        note(self.arrivals(st, motion, dirty));
        note(self.switch(st, motion, windows, dirty));
        note(self.haul(st, motion, shown.cargo.as_ref(), dirty));
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        // While something is in the hand every click comes to us anyway.
        // Mostly nothing has another place, and nobody has to wake up for that.
        let stays = self.talk.is_none() && self.glassy(st) == self.region;
        self.unmasked = (shown.hand != Some(self.m.id) && !stays).then(|| Instant::now() + SOON);
        failed
    }

    /// How far what is in the `hand` goes when the middle of one of them is at a place, without leaving the screen.
    fn carried(&self, slots: &[Lies], hand: &[Island], (i, x): (Island, f32)) -> Option<f32> {
        let from = slots.iter().find(|p| p.0 == i)?.1.cx();
        let mine = slots.iter().filter(|p| hand.contains(&p.0)).map(|p| p.1);
        let (a, b) = mine.fold((f32::MAX, f32::MIN), |e, r| (e.0.min(r.x), e.1.max(r.right())));
        let least = layout::MARGIN - a;
        Some((x - from).clamp(least, (self.ctx.w - layout::MARGIN - b).max(least)))
    }
    /// What is in the hand follows the pointer. It is painted already and lies on top, so it is only told where it is.
    pub fn carry_on(&mut self, st: &State, held: (Island, f32)) -> Result<()> {
        let hand = st.row_on(self.m.id).mates(held.0);
        let Some(by) = self.carried(&self.slots, &hand, held) else { return Ok(()) };
        let k = self.scale;
        let at = |i: Island| self.slots.iter().find(|p| p.0 == i).map(|p| p.1.offset(by, 0.0));
        for (i, s) in self.bar.iter_mut().filter(|b| hand.contains(&b.0)) {
            if let Some(r) = at(*i) {
                s.rect = r;
                s.glass.carry(px(r, k).x)?;
            }
        }
        let flat = st.cfg.bar.dock() && !self.alone;
        for g in self.grounds.iter().filter(|g| !g.leaving && g.run.who.iter().any(|i| hand.contains(i))) {
            if let Some(r) = g.run.place(at) {
                g.glass.carry(under(r, flat, k).rect.x)?;
            }
        }
        Ok(())
    }

    /// Where everything rests, whatever is in the hand.
    pub fn resting(&self) -> &[(Island, Rect)] {
        &self.slots
    }
    /// Is this widget to be seen here?
    pub fn shows(&self, i: Island) -> bool {
        self.side.shows(&self.out, i) && (matches!(i, Island::Tools | Island::Parcel) || self.row.contains(&i))
    }
    fn ground_style(&self, st: &State) -> &GlassStyle {
        match st.cfg.bar.dock() {
            false => &self.style,
            true if self.alone => &self.block_style,
            true => &self.card,
        }
    }
    /// Put what is joined on one ground. It opens from under one of them to all, and goes back under it, so that joining and
    /// separating are one movement which can turn around at any moment. The glass of each widget lies on it meanwhile and
    /// fades, or comes back. `places`: where the widgets are to be, and where they were if none was in a hand.
    #[allow(clippy::too_many_arguments)]
    fn lay_grounds(&mut self, st: &State, motion: Motion, runs: &[Run], places: (&[Lies], &[Lies]), hand: &[Island], old: &[(Island, Box<Surface>)], t: Turn) -> Result<()> {
        let mut before = std::mem::take(&mut self.grounds);
        let done = self.lay_each(st, motion, runs, places, hand, old, t, &mut before);
        // If something went wrong on the way, the rest stays known as it was.
        self.grounds.append(&mut before);
        done
    }
    #[allow(clippy::too_many_arguments)]
    fn lay_each(
        &mut self,
        st: &State,
        motion: Motion,
        runs: &[Run],
        (places, slots): (&[Lies], &[Lies]),
        hand: &[Island],
        old: &[(Island, Box<Surface>)],
        t: Turn,
        before: &mut Vec<Ground>,
    ) -> Result<()> {
        let dock = st.cfg.bar.dock();
        // Under widgets that are only now arranged, or no longer, it is not there yet, and is nothing to go back to.
        let fades = dock && (std::mem::replace(&mut self.arranged, st.arranges(self.m.id)) != st.arranges(self.m.id) || self.alone || !st.arranges(self.m.id));
        let k = self.scale;
        let time = motion.popover();
        let (ctx, lone) = (self.ctx, dock && self.alone);
        let small = |r: Rect| {
            let (r, round) = layout::lone(st, ctx, r);
            Shape { rect: px(r, k), radius: round * k }
        };
        let shape = |r: Rect| if lone { small(r) } else { under(r, dock, k) };
        let find = |all: &[(Island, Rect)], i: Island| all.iter().find(|p| p.0 == i).map(|p| p.1);
        for run in runs {
            let all = if run.room.is_empty() { places } else { slots };
            let Some(to) = run.place(|i| find(all, i)).map(shape) else { continue };
            let held = run.who.iter().any(|i| hand.contains(i));
            let share = |g: &Ground| g.run.who.iter().filter(|i| run.who.contains(i)).count();
            let same = (0..before.len()).filter(|n| share(&before[*n]) > 0).max_by_key(|n| (share(&before[*n]), !before[*n].leaving));
            let on = t.spring.filter(|_| !held);
            let g = match same {
                Some(n) => {
                    let g = &mut before[n];
                    if g.leaving {
                        g.glass.show()?;
                    }
                    (g.leaving, g.until) = (false, None);
                    g.glass.matter(true, time, Duration::ZERO)?;
                    g.glass.shade(!dock || lone, time)?;
                    g.glass.move_at(to, on, t.now)?;
                    g.run = run.clone();
                    before.remove(n)
                }
                None => {
                    let glass = Glass::new(&self.gfx, (self.m.w as f32, self.m.h as f32))?;
                    glass.style(self.ground_style(st), &st.pal, Duration::ZERO)?;
                    glass.set_anchor(t.edge.0, t.edge.1)?;
                    let carrier = Carrier::new(&self.gfx, &glass)?;
                    glass.shade(false, Duration::ZERO)?;
                    // The one that was there first: the others come to it.
                    let lead = run.who.iter().filter(|i| !hand.contains(i)).find_map(|i| match i {
                        Island::Start if t.from.is_some() => t.from.map(|r| Shape { rect: r, radius: (r.h / 2.0).min(24.0 * k) }),
                        _ => old.iter().find(|o| o.0 == *i).map(|o| o.1.glass.shape(t.now)),
                    });
                    match lead.filter(|_| !fades && t.spring.is_some()) {
                        Some(r) => {
                            let r = if dock { Shape { rect: r.rect.inset(2.0 * k, k), ..r } } else { r };
                            glass.move_to(r, None)?;
                            glass.move_at(to, on, t.now)?;
                        }
                        None => {
                            glass.move_to(to, None)?;
                            if !t.first && t.spring.is_some() {
                                glass.matter(false, Duration::ZERO, Duration::ZERO)?;
                                glass.matter(true, time, Duration::ZERO)?;
                            }
                        }
                    }
                    glass.show()?;
                    glass.shade(!dock || lone, if t.first { Duration::ZERO } else { time })?;
                    if t.first || !run.who.iter().any(|i| self.side.shows(&self.out, *i)) {
                        carrier.stow()?;
                    }
                    self.bars.Children()?.InsertAtBottom(&carrier.visual)?;
                    Ground { run: run.clone(), glass, carrier, lone, swaying: 0.0, leaving: false, until: None }
                }
            };
            self.grounds.push(g);
            let g = &self.grounds[self.grounds.len() - 1];
            for i in &run.who {
                if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                    g.glass.rest(&c.visual.cast()?)?;
                }
            }
            if held {
                self.bars.Children()?.Remove(&g.carrier.visual)?;
                self.bars.Children()?.InsertAtTop(&g.carrier.visual)?;
            }
        }
        for i in places.iter().map(|p| p.0).filter(|i| before.iter().any(|g| g.run.who.contains(i)) && !runs.iter().any(|r| r.who.contains(i))) {
            if let (Some((_, c)), Some((_, s))) = (self.carriers.iter().find(|c| c.0 == i), old.iter().find(|o| o.0 == i)) {
                s.glass.rest(&c.visual.cast()?)?;
            }
        }
        while !before.is_empty() {
            self.grounds.push(before.remove(0));
            let g = self.grounds.last_mut().unwrap();
            if !g.leaving {
                g.leaving = true;
                g.until = Some(t.now + if t.spring.is_none() { Duration::ZERO } else { motion.making_room() });
                let stays = |i: &&Island| places.iter().any(|p| p.0 == **i);
                if g.lone && dock && !lone {
                    // The dock comes back under it. Until it is there this goes along with the widgets, and nothing lies bare.
                    g.glass.matter(false, time, time)?;
                    g.until = g.until.max(Some(t.now + time * 2));
                    if let Some(r) = g.run.place(|i| find(places, i)) {
                        g.glass.move_at(small(r), t.spring, t.now)?;
                    }
                    continue;
                }
                let all_joined = g.run.who.iter().filter(stays).all(|i| runs.iter().any(|r| r.who.contains(i)));
                if fades || all_joined {
                    g.glass.matter(false, time, Duration::ZERO)?;
                }
                // Back under the one that stays where it is.
                let lead = g.run.who.iter().filter(|i| !hand.contains(i)).find_map(|i| find(places, *i));
                if let Some(r) = lead.filter(|_| !fades) {
                    g.glass.move_at(shape(r), t.spring, t.now)?;
                }
            }
        }
        Ok(())
    }
    /// The outline around those that letting go would join.
    fn offer(&mut self, st: &State, motion: Motion, runs: &[Run], slots: &[(Island, Rect)]) -> Result<()> {
        let k = self.scale;
        let to = st.joining.filter(|_| st.arranges(self.m.id)).and_then(|j| {
            let run = runs.iter().find(|r| r.who.contains(&j.1) && !r.room.is_empty())?;
            run.place(|i| slots.iter().find(|p| p.0 == i).map(|p| p.1))
        });
        match (to, &self.offer) {
            (Some(r), f) => {
                if f.is_none() {
                    let f = Frame::new(&self.gfx, (1.5 * k).round().max(1.0), st.pal.accent.alpha(0.8))?;
                    self.bars.Children()?.InsertAtTop(&f.visual)?;
                    self.offer = Some(f);
                }
                let r = if st.cfg.bar.dock() { r.inset(2.0, 1.0) } else { r };
                self.offer.as_ref().unwrap().go(px(r, k), (r.h / 2.0).min(24.0) * k, motion.room(), motion.popover())
            }
            (None, Some(f)) => f.hide(motion.popover()),
            (None, None) => Ok(()),
        }
    }

    /// The place that is kept for what is in the hand, wherever that is. It lies below all widgets, and glides from one place to the next.
    fn show_landing(&mut self, st: &State, motion: Motion, hand: &[Island], slots: &[Lies]) -> Result<()> {
        let k = self.scale;
        let mine = slots.iter().filter(|p| st.arranges(self.m.id) && st.joining.is_none() && hand.contains(&p.0)).map(|p| p.1);
        let Some(r) = mine.reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h)) else {
            return self.landing.as_ref().map_or(Ok(()), |f| f.hide(motion.popover()));
        };
        if self.landing.is_none() {
            let f = Frame::new(&self.gfx, (1.5 * k).round().max(1.0), st.pal.accent.alpha(0.45))?;
            self.bars.Children()?.InsertAtBottom(&f.visual)?;
            self.landing = Some(f);
        }
        let r = if st.cfg.bar.dock() { r.inset(2.0, 1.0) } else { r };
        self.landing.as_ref().unwrap().go(px(r, k), (r.h / 2.0).min(24.0) * k, motion.room(), motion.popover())
    }

    /// While the widgets are arranged they sway, except what is in the hand. Those that are joined sway as one, around the
    /// middle of their ground. Only begun and ended here; the compositor does the rest.
    fn sway(&mut self, st: &State, motion: Motion, hand: &[Island]) -> Result<()> {
        if !st.arranges(self.m.id) && self.swaying.is_empty() {
            return Ok(());
        }
        let on = st.arranges(self.m.id) && !motion.reduced && self.side == Side::Here;
        let mut joined: Vec<Island> = vec![];
        for g in self.grounds.iter_mut().filter(|g| !g.leaving) {
            joined.extend(&g.run.who);
            let still = !on || g.run.who.iter().any(|i| hand.contains(i));
            let s = arrange::sway(g.run.who[0] as usize, g.glass.target().rect.w / self.scale);
            let mine = |x: &(Island, f32)| g.run.who.contains(&x.0);
            // All of them begin together, or they would not stay together.
            let alike = g.swaying != 0.0 && (g.swaying / s.angle - 1.0).abs() <= 0.25 && g.run.who.iter().all(|i| self.swaying.contains(&(*i, g.swaying)));
            if still && g.swaying == 0.0 && !self.swaying.iter().any(mine) || !still && alike {
                continue;
            }
            let how = (!still).then_some((s.angle, Duration::from_secs_f32(s.period), s.phase));
            g.swaying = if still { 0.0 } else { s.angle };
            self.swaying.retain(|x| !g.run.who.contains(&x.0));
            g.carrier.sway(how, motion.retreat())?;
            for (i, c) in self.carriers.iter().filter(|c| g.run.who.contains(&c.0)) {
                c.sway(how, motion.retreat())?;
                self.swaying.extend((!still).then_some((*i, s.angle)));
            }
        }
        for g in self.grounds.iter_mut().filter(|g| g.leaving && g.swaying != 0.0) {
            g.swaying = 0.0;
            g.carrier.sway(None, motion.retreat())?;
        }
        for (i, c) in self.carriers.iter().filter(|c| !joined.contains(&c.0)) {
            let w = self.bar.iter().find(|b| b.0 == *i).map(|b| b.1.rect.w).filter(|_| on && !matches!(i, Island::Tools | Island::Parcel) && !hand.contains(i));
            let was = self.swaying.iter().position(|s| s.0 == *i);
            match (w, was) {
                (Some(w), _) => {
                    let s = arrange::sway(*i as usize, w);
                    // A little wider or narrower is no reason to begin again.
                    if was.is_none_or(|k| (self.swaying[k].1 / s.angle - 1.0).abs() > 0.25) {
                        c.sway(Some((s.angle, Duration::from_secs_f32(s.period), s.phase)), None)?;
                        self.swaying.retain(|x| x.0 != *i);
                        self.swaying.push((*i, s.angle));
                    }
                }
                (None, Some(k)) => {
                    c.sway(None, motion.retreat())?;
                    self.swaying.remove(k);
                }
                (None, None) => {}
            }
        }
        // One that was taken off has gone together with its movement.
        let carriers = &self.carriers;
        self.swaying.retain(|s| carriers.iter().any(|c| c.0 == s.0));
        Ok(())
    }
    /// The widths a widget can be given, on this screen.
    pub fn widths(&self, st: &State, i: Island) -> Vec<(Width, f32)> {
        let sh = &self.gfx.shared;
        st.cfg
            .widths(i)
            .iter()
            .map(|w| {
                let mut ctx = self.ctx;
                ctx.widths[i as usize] = *w;
                (*w, views::bar::size(st, sh, ctx, i).0)
            })
            .collect()
    }
    /// The one that was pressed long enough gives way and comes back: from now on it can be moved.
    pub fn taken(&self, i: Island, motion: Motion) {
        if !motion.reduced {
            self.one(i).for_each(|g| _ = g.press(false, motion.bounce()));
        }
    }
    /// The glass of a widget, and of all that is one with it.
    fn one(&self, i: Island) -> impl Iterator<Item = &Glass> {
        let ground = self.grounds.iter().find(move |g| !g.leaving && g.run.who.contains(&i));
        let all = move |x: Island| x == i || ground.is_some_and(|g| g.run.who.contains(&x));
        self.bar.iter().filter(move |b| all(b.0)).map(|b| &b.1.glass).chain(ground.map(|g| &g.glass))
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, st: &State, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let all = views::widgets::carried(st, c.win)?.1.all;
        let r = rect(x - c.grip.0, y - c.grip.1, all.w, all.h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, st: &State, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(st, c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(st, c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                let shown = s.glass.show();
                self.cargo = Some(s);
                shown?;
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                let gone = s.glass.pop_out(motion.popover());
                self.leaving.push((s, None));
                self.thumbs.clear();
                self.thumbs_for.clear();
                gone?;
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            self.thumbs_for.clear();
            let list = self.wanted_pictures();
            self.thumbs.show(&list, None);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), smooth_core::previews::CARD * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = if st.cfg.bar.edge == Edge::Bottom { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Drop the thumbnail composition device after a display or graphics reset and refresh any open preview.
    pub fn recover_thumbs(&mut self) {
        self.thumbs.recover();
        self.hang_again();
        self.thumbs_for.clear();
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs_at = None;
        } else {
            self.thumbs_for = list;
            self.thumbs_at = Some(Instant::now());
        }
    }
    /// After the screen was off: nothing may be left halfway.
    pub fn settle(&self) {
        for s in self.bar.iter().map(|b| &b.1).chain([&self.pop, &self.sheet, &self.kept, &self.menu, &self.tip, &self.cargo].into_iter().flatten()) {
            let _ = s.glass.settle();
        }
        for g in &self.grounds {
            let _ = g.glass.settle();
        }
        let _ = self.block.settle();
    }
    /// Start the pictures afresh only when what they are made with has been lost.
    pub fn check_thumbs(&mut self) {
        if !self.thumbs.healthy() {
            self.recover_thumbs();
        }
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            // Those that leave with their glass are cleared away when they are gone.
            self.thumbs_at = self.thumbs.leaving();
            self.thumbs_for.clear();
            if self.thumbs_at.is_none() {
                self.thumbs.clear();
            }
        } else if let Some(ride) = self.pop.as_ref().filter(|_| self.thumbs.count() > 0 && self.thumbs.leaving().is_none()).map(|s| ride(s, motion.content_in())) {
            // From one app to the next, or a window less: the glass takes the pictures along.
            self.thumbs.show(&list, Some(&ride));
            self.thumbs_at = self.thumbs.missing.then(|| Instant::now() + Duration::from_millis(250));
            self.thumbs_for = list;
        } else {
            let now = Instant::now();
            let delay = motion.popover() / 3;
            match plan_thumbs(&list, self.thumbs.shows(&list), self.thumbs_at, &self.thumbs_for, now, delay) {
                ThumbPlan::Shown => self.thumbs_at = None,
                ThumbPlan::Keep => {}
                ThumbPlan::Wait(at) => self.thumbs_at = Some(at),
            }
            self.thumbs_for = list;
        }
    }
    fn wanted_pictures(&self) -> Vec<Shot> {
        let k = self.scale;
        [&self.pop, &self.cargo]
            .into_iter()
            .flatten()
            .flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r, q)| Shot { source: *h, at: px(r.offset(s.rect.x, s.rect.y), k), radius: q * k }))
            .collect()
    }

    /// Where there is glass, and clicks are taken.
    fn glassy(&self, st: &State) -> Vec<(i32, i32, i32, i32, i32)> {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if st.asked.is_some() {
            // Of the bar there is nothing to be seen yet, and what is there belongs to Windows.
            v.extend(self.pop.iter().map(|s| (px(s.rect, k), views::radius(&st.pal, &s.what, s.rect.h) * k)).map(|(r, q)| (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, q as i32)));
            return v;
        }
        if let Some(g) = self.guise.as_ref().filter(|_| self.is_turned()) {
            // What is under it cannot be used, and nothing else is open but a menu.
            let all =
                self.docks().into_iter().map(|d| (d.1, 0.0)).take(1).chain([(self.guise_edge(st, g.rect), 0.0)]).chain(self.menu.iter().map(|s| (s.rect, views::radius(&st.pal, &s.what, s.rect.h))));
            v.extend(all.map(|(r, q)| (px(r, k), q * k)).map(|(r, q)| ((r.x as i32).max(0), (r.y as i32).max(0), (r.right() as i32).min(self.m.w), (r.bottom() as i32).min(self.m.h), q as i32)));
            return v;
        }
        if let Some(r) = self.tools_below().map(|r| px(r, k)) {
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::guise::PLATE * k) as i32));
        }
        v.extend(self.body_area(st));
        if let Some(r) = self.actor_area() {
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        if self.side != Side::Here && !self.kept_off {
            // A thread at the edge brings the bar back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            let y = if st.cfg.bar.edge == Edge::Bottom { self.m.h - strip } else { 0 };
            v.push((0, y, self.m.w, y + strip, 0));
        }
        if st.cfg.bar.dock() && self.side == Side::Here {
            // A click between the islands must not end up in what is behind the dock.
            for r in self.docks().into_iter().map(|d| px(d.1, k)) {
                v.push(((r.x as i32).max(0), (r.y as i32).max(0), (r.right() as i32).min(self.m.w), (r.bottom() as i32).min(self.m.h), 0));
            }
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| self.to_the_edge(st, b.0, b.1.rect)).collect();
        for r in resting {
            let r = px(r, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&st.pal, &s.what, s.rect.h) * k) as i32));
        }
        if let Some(r) = self.arrivals_area().map(|r| px(r, k)) {
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        if let Some(s) = self.surface(Slot::Centre) {
            // It gets smaller when a window is closed. The second half of a double click must not fall through beside it.
            let r = px(self.widest(s.rect), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::overview::PANEL * k) as i32));
        }
        if let Some(r) = self.talk.as_ref().and_then(|(b, writes)| b.place(!writes).ok()) {
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        if let Some(r) = self.pouring.as_ref().map(|p| p.pill) {
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        v
    }
    /// Take clicks exactly there.
    pub fn mask(&mut self, st: &State) {
        self.unmasked = None;
        if let (Some(p), Some((b, _))) = (self.packet(), &mut self.talk) {
            let _ = b.follow(p.cx() * self.scale);
        }
        let v = self.glassy(st);
        if v != self.region {
            let bounds = smooth_core::layout::input_bounds(&v, self.m.w, self.m.h);
            if bounds != self.input_bounds {
                win::place(self.input, self.m.x + bounds.0, self.m.y + bounds.1, bounds.2, bounds.3);
                self.input_bounds = bounds;
            }
            win::region(self.input, (bounds.0, bounds.1), &v);
            self.region = v;
        }
    }

    /// Be where the screen is, should Windows have moved the windows.
    pub fn stand(&mut self, st: &State) {
        let m = &self.m;
        if win::place_of(self.show) != Some((m.x, m.y, m.w, m.h)) {
            win::place(self.show, m.x, m.y, m.w, m.h);
        }
        let b = self.input_bounds;
        if !self.region.is_empty() && win::place_of(self.input) != Some((m.x + b.0, m.y + b.1, b.2, b.3)) {
            (self.region, self.input_bounds) = Default::default();
            self.mask(st);
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar. The button for the
    /// desktop has all of its corner.
    fn to_the_edge(&self, st: &State, i: Island, r: Rect) -> Rect {
        if i == Island::Tools {
            return r;
        }
        if st.bar(self.m.id).spread() {
            // Whoever stands at the side of the screen has that edge as well, and the corner: nothing is easier to hit.
            let far = layout::MARGIN + 2.0;
            let (a, b) = (if r.x <= far { 0.0 } else { r.x }, if r.right() >= self.ctx.w - far { self.ctx.w } else { r.right() });
            if (a, b) != (r.x, r.right()) {
                let (y0, y1) = if st.cfg.bar.edge == Edge::Bottom { (r.y, self.ctx.h) } else { (0.0, r.bottom()) };
                return rect(a, y0, b - a, y1 - y0);
            }
        }
        let corner = i == Island::ShowDesktop && r.right() > self.ctx.w - layout::MARGIN - 1.0;
        let r = if corner { rect(r.x, r.y, self.ctx.w - r.x, r.h) } else { r };
        match st.cfg.bar.edge {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu), (Slot::Guise, &mut self.guise)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten().chain(self.arrived.iter_mut().map(|a| &mut a.1)) {
            s.swapped = false;
        }
        if let Some(s) = self.table.as_mut().and_then(|t| t.page_mut()) {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Table);
            }
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_deref(),
            Slot::Centre => self.centre.as_ref().filter(|c| c.on).map(|c| &*c.s),
            Slot::Sheet => self.sheet.as_deref(),
            Slot::Pop => self.pop.as_deref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &*b.1),
            Slot::Arrival(n) => self.arrived.iter().find(|a| a.0 == n as u64).map(|a| &*a.1),
            Slot::Table => self.table.as_ref()?.page(),
            Slot::Guise => self.guise.as_deref(),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let ctx = Ctx { night: s == Slot::Guise && self.tools_below().is_some(), ..self.ctx };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Centre => self.centre.as_mut().filter(|c| c.on).map(|c| &mut c.s),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
            Slot::Arrival(n) => self.arrived.iter_mut().find(|a| a.0 == n as u64).map(|a| &mut a.1),
            Slot::Table => self.table.as_mut().and_then(|t| t.page_mut()),
            Slot::Guise => self.guise.as_mut(),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        if let Some(g) = self.guise.as_ref().filter(|_| self.is_turned()) {
            if let Some(m) = self.menu.as_ref() {
                if let Some((x, y)) = m.local(x, y) {
                    return Some((Slot::Menu, m.page.hit(x, y)));
                }
            }
            return self.guise_edge(st, g.rect).contains(x, y).then(|| (Slot::Guise, g.page.hit(x - g.rect.x, (y - g.rect.y).clamp(0.5, g.rect.h - 0.5))));
        }
        let mut slots = vec![Slot::Menu, Slot::Guise, Slot::Centre, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)).chain([Slot::Table]));
        let line = |(s, (x, y)): (Slot, (f32, f32))| Some((s, self.surface(s)?.page.hit(x, y)));
        let found = slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            // With controls in it, what is nearest counts: from the timeline to the edge nothing changes any more.
            let near = |y: f32| if f.page.out.morph.as_ref().is_some_and(|m| m.on) { (y - f.rect.y).clamp(0.5, f.rect.h - 0.5) } else { f.rect.h / 2.0 };
            let below = || {
                let What::Island(i) = f.what else { return None };
                self.to_the_edge(st, i, f.rect).contains(x, y).then(|| Self::at_the_end(i, f, x - f.rect.x, near(y)))
            };
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        });
        found.or_else(|| self.hit_arrival(x, y).and_then(line))
    }
    /// A point beside a widget at the side of the screen is one at its end: on the first or the last of what is in it.
    fn at_the_end(i: Island, f: &Surface, x: f32, y: f32) -> (f32, f32) {
        // Before the first app and after the last there is air. A widget that is one button has none.
        let all = f.page.out.spots.iter().filter(|_| i == Island::Apps);
        let (a, b) = all.fold((f.rect.w, 0.0f32), |e, s| (e.0.min(s.r.x), e.1.max(s.r.right())));
        let (a, b) = if a < b { (a + 1.0, b - 1.0) } else { (1.0, f.rect.w - 1.0) };
        (x.clamp(a, b), y)
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    /// What stands for a new version, if it can be seen here.
    pub fn packet(&self) -> Option<Rect> {
        let f = self.surface(Slot::Bar(Island::Status)).filter(|f| matches!(f.what, What::Island(_)) && self.side == Side::Here && self.shows(Island::Status) && self.waits.is_none())?;
        let s = f.page.out.sprites.iter().find(|s| s.key == views::bar::PACKET)?;
        Some(s.r.offset(f.rect.x, f.rect.y))
    }
    /// The packet says this. `free`: whether nothing is there that must not be covered. Returns for how long it writes.
    pub fn say(&mut self, st: &State, motion: Motion, say: Say, free: impl Fn(Rect) -> bool) -> Result<Option<Duration>> {
        self.hush(motion)?;
        let Some(p) = self.packet() else { return Ok(None) };
        let (k, below) = (self.scale, st.cfg.bar.edge == Edge::Top);
        let bar = self.dock.or_else(|| Some(self.surface(Slot::Bar(Island::Status))?.rect)).unwrap_or(p);
        let tip = (p.cx() * k, if below { (bar.bottom() + 3.0) * k } else { (bar.y - 3.0) * k });
        let (cells, text) = (talk::Cells::new(k), say.text());
        const SIZE: f32 = 11.5;
        let words = (self.gfx.shared.measure(text, SIZE, 600, None).0 * k).ceil() + 2.0;
        let pad = (8.0 * k).round();
        let wide = cells.width(words + 2.0 * pad);
        let way = talk::Way { right: tip.0 - wide < 8.0 * k, below };
        let ink = talk::Ink { fill: rgb(0xf3e9c9), low: rgb(0xdccb9b), dot: rgb(0x7d7359) };
        let (ms, rounds) = say.writes();
        let pace = if motion.reduced {
            talk::Pace { writes: Duration::ZERO, rounds: 0, widens: Duration::ZERO, pop: None, fades: Duration::from_millis(160) }
        } else {
            talk::Pace { writes: motion.frame(ms), rounds: rounds as i32, widens: motion.frame(180), pop: Some(Spring { omega: 26.0, zeta: 0.85 }), fades: motion.frame(80) }
        };
        let high = cells.height();
        let all = rect(if way.right { tip.0 - 20.0 * k } else { tip.0 + 20.0 * k - wide }, if below { tip.1 } else { tip.1 - high }, wide, high);
        if !free(rect(all.x / k, all.y / k, all.w / k, all.h / k)) {
            return Ok(None);
        }
        let b = Bubble::new(&self.gfx, tip, cells, way, words, pad, ink, pace, |p| {
            p.text(text, p.area(), TextStyle { size: SIZE, weight: 600, color: rgb(0x2b2720), align: Align::Center, wrap: false });
        })?;
        self.panels.Children()?.InsertAtTop(&b.root)?;
        self.talk = Some((b, !pace.writes.is_zero()));
        self.mask(st);
        Ok(Some(pace.writes + pace.widens))
    }
    /// It has written, and says it: now it is as wide as it gets.
    pub fn said(&mut self, st: &State) {
        if let Some(t) = &mut self.talk {
            t.1 = false;
            self.mask(st);
        }
    }
    /// Back into the packet.
    pub fn hush(&mut self, motion: Motion) -> Result<()> {
        let Some((b, _)) = self.talk.take() else { return Ok(()) };
        let time = if motion.reduced { Duration::from_millis(160) } else { motion.frame(120) };
        b.leave((!motion.reduced).then_some(Spring { omega: 34.0, zeta: 1.0 }), time)?;
        self.fading_drags.push((b.root.clone(), Instant::now() + time + Duration::from_millis(60)));
        self.unmasked = Some(Instant::now());
        Ok(())
    }
    pub fn on_talk(&self, x: f32, y: f32) -> bool {
        self.talk.as_ref().and_then(|(b, writes)| b.place(!writes).ok()).is_some_and(|r| r.contains(x * self.scale, y * self.scale))
    }
    #[cfg(test)]
    pub fn talks(&self) -> bool {
        self.talk.is_some()
    }
    #[cfg(test)]
    pub fn tip_rect(&self) -> Option<Rect> {
        self.tip.as_ref().map(|t| t.rect)
    }
    #[cfg(test)]
    pub fn butters(&self) -> bool {
        self.passing.is_some()
    }
    /// How many grounds are lit, and whether the light sweeps over them.
    #[cfg(test)]
    pub fn lights(&self) -> (usize, bool) {
        (self.lights.len(), self.lights.iter().any(|l| l.0.sweeps))
    }
    /// An update is done: the block lands at the end of the bar, a line of butter runs along it to the other end, and what
    /// stands on it rises a little as it passes. Nothing waits for it. Returns how long all of it takes.
    pub fn butter(&mut self, st: &State, motion: Motion) -> Result<Duration> {
        if motion.reduced || self.packet().is_none() {
            return Ok(Duration::ZERO);
        }
        let k = self.scale;
        let beds: Vec<(Rect, f32)> = match self.dock {
            Some(_) => {
                let one = |g: &Glass| {
                    let s = g.target();
                    // At the edge its ground is larger than the screen, and the line lies where the screen ends.
                    let (on, whole) = (s.rect.meet(rect(0.0, 0.0, self.m.w as f32, self.m.h as f32)), s.rect);
                    (on, if on == whole { s.radius } else { 0.0 })
                };
                self.docks().into_iter().map(|d| one(d.0)).collect()
            }
            None => {
                let shown = self.bar.iter().filter(|b| self.shows(b.0) && matches!(b.1.what, What::Island(_)));
                shown.map(|b| (px(b.1.rect, k), views::radius(&st.pal, &b.1.what, b.1.rect.h) * k)).collect()
            }
        };
        let (time, after) = (motion.frame(1000), motion.frame(250));
        let cols = [0xfffbe6, 0xfff0b0, 0xfdd96e, 0xf2bf52].map(rgb);
        let line = Line::new(&self.gfx, &beds, k, cols, time, after)?;
        self.bars.Children()?.InsertAtTop(&line.root)?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: k, lens: &self.lens, now: Instant::now() };
        for (_, f) in &mut self.bar {
            f.page.gives_way(&cx, |x| after + line.passes(x + f.rect.x * k))?;
            if let Some(p) = f.page.packet() {
                p.land(&cx)?;
            }
        }
        let lights = self.light_up(st, motion, &line, beds[0].0)?;
        let all = after + line.time();
        let now = Instant::now();
        self.lights.extend(lights.into_iter().map(|l| {
            let end = now + l.time + Duration::from_millis(100);
            (l, end)
        }));
        let end = Instant::now() + all + Duration::from_millis(100);
        self.fading_drags.push((line.root.clone(), end));
        self.passing = Some((line, end));
        Ok(all)
    }
    /// Its ground takes the light of the butter. On a bar at the edge that sweeps along with the line; what floats gives one beat of it, and
    /// islands do so one after the other, as the line gets to them.
    fn light_up(&self, st: &State, motion: Motion, line: &Line, bed: Rect) -> Result<Vec<Light>> {
        let k = self.scale;
        // Light glass has no room to get brighter, so there it gets warmer.
        let col = if st.pal.dark { rgb(0xffdca0).alpha(0.30) } else { rgb(0xffc83d).alpha(0.38) };
        if self.dock.is_some() && self.ctx.docked {
            return Ok(vec![Light::sweep(&self.block, line, bed, k, col, motion.frame(240))?]);
        }
        // It is there for a shorter time, and nothing moves to draw the eye.
        let all_over = col.alpha(col.a * 1.25);
        let grounds = || self.grounds.iter().filter(|g| !g.leaving);
        let all: Vec<&Glass> = if self.dock.is_some() {
            self.docks().into_iter().map(|d| d.0).collect()
        } else {
            let alone = self.bar.iter().filter(|b| self.shows(b.0) && !grounds().any(|g| g.run.who.contains(&b.0))).map(|b| &b.1.glass);
            alone.chain(grounds().filter(|g| g.run.who.iter().any(|i| self.shows(*i))).map(|g| &g.glass)).collect()
        };
        let block = self.packet().map_or(0.0, |p| p.cx() * k);
        let one = |g: &Glass| {
            let r = g.target().rect;
            // The one with the block has it from there, just when that lands. The others have it from where the line comes in.
            let (at, when) = if (r.x..=r.right()).contains(&block) { ((block - r.x) / r.w, motion.frame(190)) } else { (1.0, motion.frame(250) + line.passes(r.right())) };
            Light::beat(g, at, all_over, motion.frame(800), when)
        };
        all.into_iter().map(one).collect()
    }
    /// For the log.
    pub fn lies(&self) -> &'static str {
        match (self.dock.is_some(), self.ctx.docked) {
            (true, true) => "along the edge of the screen",
            (true, false) => "under a bar that floats",
            _ => "under islands",
        }
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&self, x: Option<f32>, motion: Motion) {
        let _ = match x {
            Some(x) => self.lens.follow(x * self.scale),
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let _ = self.lens.follow(x * self.scale);
    }

    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.shows(b.0) && b.1.page.has_wave()) || self.pop.iter().any(|p| p.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens, now: Instant::now() };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        let dy = self.over_edge(st);
        // The clock alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        // Those on one ground, and the ground, go as one.
        let ground = |i: Island| self.grounds.iter().find(|g| !g.leaving && g.run.who.contains(&i));
        let whole = |i: Island, s: &Surface| ground(i).map_or(s.rect, |g| px(g.glass.target().rect, 1.0 / self.scale));
        let mut list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((Some((*i, s)), whole(*i, s), &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        for g in &self.grounds {
            if let Some(on) = g.run.who.iter().find_map(|i| which(*i)) {
                list.push((None, px(g.glass.target().rect, 1.0 / self.scale), &g.carrier, on));
            }
        }
        let (first, last) = list.iter().map(|l| far(l.1)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (who, r, c, on) in list {
            if st.cfg.bar.dock() {
                // One piece with the bar: together, straight, and without a swing.
                let way = Away { x: 0.0, y: dy, scale: 1.0 };
                let _ = if on { c.enter(way, motion.sink(), Duration::ZERO, Duration::ZERO) } else { c.leave(way, motion.sink(), Duration::ZERO, motion.popover() * 2) };
                longest = motion.popover();
                continue;
            }
            let f = far(r);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone { 0.0 } else { ((x - r.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if let Some((Island::Apps, s)) = who {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull, y: dy, scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6, y: dy, scale: 0.72 }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        let out = self.out.clone();
        if side.shows(&out, Island::Status) {
            let alone = side == Side::Clock;
            self.unseen |= !was.shows(&out, Island::Status) && self.alone != alone;
            self.alone = alone;
        }
        if st.cfg.bar.dock() && (side == Side::Here) != (was == Side::Here) {
            let to = if side == Side::Here { 0.0 } else { self.over_edge(st) };
            let _ = go(&self.slab, h!("Offset.Y"), None, to, motion.sink(), Duration::ZERO);
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(&out, i)).filter(|on| *on != was.shows(&out, i)));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, st: &State, motion: Motion, x: f32) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 } else { 0.0 }, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        if st.cfg.bar.dock() || i == Island::Apps || up && !self.surface(Slot::Bar(i)).is_some_and(|s| matches!(s.what, What::Island(_))) {
            return;
        }
        let dy = if st.cfg.bar.edge == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        // What is joined rises as one.
        let _ = self.one(i).try_for_each(|g| g.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow()));
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * HANGS), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self
            .bar
            .iter_mut()
            .map(|b| &mut b.1)
            .chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo, &mut self.guise].into_iter().flatten())
            .chain(self.arrived.iter_mut().map(|a| &mut a.1))
        {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => s.glass.root.Parent().and_then(|p| p.Children()?.Remove(&s.glass.root)),
                };
            }
            keep
        });
        let bars = &self.bars;
        self.grounds.retain(|g| {
            let gone = g.until.is_some_and(|t| now >= t);
            if gone {
                let _ = bars.Children().and_then(|k| k.Remove(&g.carrier.visual));
            }
            !gone
        });
        soon(self.grounds.iter().filter_map(|g| g.until).min());
        soon(self.tick_wings(now));
        soon(self.tick_guise(now));
        soon(self.tick_arrivals(now));
        soon(self.tick_table(now));
        for g in self.grounds.iter().map(|g| &g.glass).chain([&self.block]) {
            soon(g.tick(now).ok().flatten());
        }
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            self.thumbs_for.clear();
            let list = self.wanted_pictures();
            let ride = self.pop.as_ref().map(|s| ride(s, Duration::from_millis(180)));
            self.thumbs.show(&list, ride.as_ref());
            // A window that was never drawn has no picture at first: ask again, for as long as it is wanted.
            if self.thumbs.missing {
                self.thumbs_at = Some(now + Duration::from_millis(250));
            }
        }
        soon(self.thumbs_at);
        soon(self.thumbs.tick(now));
        soon(self.wall_tick(now));
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = v.Parent().and_then(|p| p.Children()?.Remove(v));
            }
            now < *t
        });
        if self.passing.as_ref().is_some_and(|p| p.1 <= now) {
            self.passing = None;
        }
        soon(self.fading_drags.iter().map(|f| f.1).min());
        self.lights.retain(|(l, t)| {
            if now >= *t {
                let _ = l.end();
            }
            now < *t
        });
        soon(self.lights.iter().map(|l| l.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        if self.show != self.input {
            win::destroy(self.show);
        }
    }
}

#[derive(Debug, PartialEq)]
enum ThumbPlan {
    Shown,
    Keep,
    Wait(Instant),
}

/// Decide whether live window previews need a new reveal timer. Repeated refreshes while a popover
/// is still opening must keep the first deadline instead of pushing it forward indefinitely.
fn plan_thumbs(list: &[Shot], shown: bool, pending_at: Option<Instant>, pending_for: &[Shot], now: Instant, delay: Duration) -> ThumbPlan {
    if shown {
        return ThumbPlan::Shown;
    }
    if pending_at.is_some() && pending_for == list {
        return ThumbPlan::Keep;
    }
    ThumbPlan::Wait(now + delay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::topic;
    #[test]
    fn refreshes_do_not_starve_pending_window_previews() {
        let t0 = Instant::now();
        let delay = Duration::from_millis(180);
        let shot = |source| [Shot { source, at: rect(10.0, 20.0, 160.0, 90.0), radius: 8.0 }];
        let (a, b) = (shot(1), shot(2));

        assert_eq!(plan_thumbs(&a, false, None, &[], t0, delay), ThumbPlan::Wait(t0 + delay));
        // Another refresh arrives before the reveal deadline: keep the original deadline.
        assert_eq!(plan_thumbs(&a, false, Some(t0 + delay), &a, t0 + Duration::from_millis(80), delay), ThumbPlan::Keep);
        // Once shown on a healthy device, no extra timer is armed.
        assert_eq!(plan_thumbs(&a, true, None, &[], t0 + delay, delay), ThumbPlan::Shown);
        // Switching to another app reschedules for the new target.
        assert_eq!(plan_thumbs(&b, false, Some(t0 + delay), &a, t0 + Duration::from_millis(100), delay), ThumbPlan::Wait(t0 + Duration::from_millis(100) + delay));
        // If the preview device is lost (`shown == false`), a refresh schedules recovery immediately.
        assert_eq!(plan_thumbs(&a, false, None, &[], t0 + Duration::from_secs(5), delay), ThumbPlan::Wait(t0 + Duration::from_secs(5) + delay));
    }
    /// A bar on a screen that nobody sees.
    fn bar() -> (Rc<Gfx>, State, Overlay, Visual) {
        let gfx = Gfx::new().unwrap();
        let st = crate::render::demo(true, None, None);
        let m = Monitor { id: 1, name: String::new(), x: -20000, y: -20000, w: 1600, h: 900, scale: 1.0, primary: true };
        let (o, root) = Overlay::offstage(&gfx, &st, &m).unwrap();
        (gfx, st, o, root)
    }
    #[test]
    fn a_widget_that_cannot_be_painted_does_not_take_the_others_with_it() {
        use crate::surface::BROKEN;
        crate::reel::on_stage();
        let (_gfx, st, mut o, _root) = bar();
        let (motion, shown) = (Motion::default(), Shown::default());
        let seen = |o: &Overlay| (o.bar.iter().map(|b| b.0).collect::<Vec<_>>(), o.carriers.len(), o.grounds.len(), o.bars.Children().unwrap().Count().unwrap());
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        let all = seen(&o);
        assert!(all.0.len() > 2, "{all:?}");
        let broken = all.0[1];
        BROKEN.set(Some(What::Island(broken)));
        for _ in 0..3 {
            assert!(o.refresh(&st, motion, &shown, topic::ALL).is_err());
            assert_eq!(seen(&o), all, "each is known, and there is only one of each");
            assert!(o.restyle(&st, motion, true, None, Duration::ZERO).is_err());
        }
        BROKEN.set(None);
        o.restyle(&st, motion, true, None, Duration::ZERO).unwrap();
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        assert_eq!(seen(&o), all);
        // Not even the first time.
        let (_gfx, st, mut o, _root) = bar();
        BROKEN.set(Some(What::Island(broken)));
        assert!(o.refresh(&st, motion, &shown, topic::ALL).is_err());
        assert_eq!(o.bar.len(), all.0.len() - 1);
        BROKEN.set(None);
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        assert_eq!(seen(&o).0.len(), all.0.len());
    }
    #[test]
    fn a_bar_that_was_pushed_aside_goes_back() {
        crate::reel::on_stage();
        let (_gfx, st, mut o, _root) = bar();
        o.refresh(&st, Motion::default(), &Shown::default(), topic::ALL).unwrap();
        o.mask(&st);
        let was = [o.show, o.input].map(win::place_of);
        for h in [o.show, o.input] {
            win::place(h, -30000, -30000, 640, 480);
        }
        o.stand(&st);
        assert_eq!([o.show, o.input].map(win::place_of), was);
    }
    /// The pieces of the dock are there when the widgets stand apart, and one again when they do not.
    #[test]
    fn the_dock_comes_apart_and_together() {
        use smooth_core::zones::Ready;
        crate::reel::on_stage();
        let (_gfx, mut st, mut o, _root) = bar();
        let motion = Motion::default();
        let mut shown = Shown::default();
        let lies = |o: &Overlay| {
            let docks: Vec<Rect> = o.docks().into_iter().map(|d| d.1).collect();
            for (g, r) in o.docks() {
                let t = g.target().rect;
                assert!((t.x - r.x).abs() < 1.0 && (t.w - r.w).abs() < 1.5, "the glass is where it is said to be: {t:?} {r:?}");
            }
            for (i, s) in o.bar.iter().filter(|b| b.0 != Island::Tools) {
                assert!(docks.iter().any(|d| d.x <= s.rect.x + 1.0 && s.rect.right() <= d.right() + 1.0), "{i:?} lies on nothing: {:?} {docks:?}", s.rect);
            }
            docks.len()
        };
        o.refresh(&st, motion, &shown, topic::ALL).unwrap();
        assert_eq!((lies(&o), o.spread_out()), (1, false));
        for (ready, n) in [(Ready::Windows, 2), (Ready::Spread, 3), (Ready::Windows, 2), (Ready::Spread, 3), (Ready::Centre, 1)] {
            st.cfg.bar.ready(ready);
            o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
            assert_eq!(lies(&o), n, "{ready:?}");
            o.tick(Instant::now() + Duration::from_secs(5));
            assert_eq!(o.wings.len() + 1, n, "{ready:?}");
        }
        // Along the edge they are one strip, and all of it takes clicks.
        st.cfg.bar.ready(Ready::Spread);
        o.join_edge(true);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        assert_eq!((o.docks().len(), o.wings.len()), (1, 2));
        o.join_edge(false);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        assert_eq!(lies(&o), 3);
        // The corners belong to the outermost widgets, and the gaps to what is behind them.
        let h = o.ctx.h;
        let mut docks: Vec<Rect> = o.docks().into_iter().map(|d| d.1).collect();
        docks.sort_by(|a, b| a.x.total_cmp(&b.x));
        let gap = (docks[0].right() + docks[1].x) / 2.0;
        for (x, y, who) in [(0.0, h - 1.0, Some(Island::Apps)), (0.0, h - 30.0, Some(Island::Apps)), (o.ctx.w - 1.0, h - 1.0, Some(Island::Status)), (gap, h - 20.0, None)] {
            let slot = o.hit(&st, x, y).map(|s| s.0);
            assert_eq!(slot, who.map(Slot::Bar), "{x} {y}");
        }
        let (slot, place) = o.hit(&st, 0.0, h - 1.0).unwrap();
        assert!(matches!(o.spot(slot, place.unwrap()).unwrap().0.act, Act::Open(What::Start) | Act::Toggle(What::Start)), "Start has the corner");
        // In the hand: the piece it would come to is there at once, and it goes with the widget.
        st.cfg.bar.ready(Ready::Centre);
        st.arranging = Some(1);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        o.tick(Instant::now() + Duration::from_secs(5));
        (shown.held, shown.hand, st.held) = (Some((Island::Status, 1500.0)), Some(1), Some(Island::Status));
        st.cfg.bar.stand(Island::Status, Zone::Right);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        assert_eq!(o.docks().len(), 2);
        let at = o.landing.as_ref().unwrap().at().unwrap();
        assert!(at.right() > 1580.0 && (o.island(Island::Status).unwrap().cx() - 1500.0).abs() < 1.0, "{at:?}");
        // The apps go somewhere else, and those they leave keep the ground they have.
        (shown, st.held, st.arranging) = (Shown::default(), None, None);
        st.cfg.bar.stand(Island::Apps, Zone::Left);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        assert_eq!((lies(&o), o.main), (3, Zone::Left));
        st.cfg.bar.stand(Island::Apps, Zone::Right);
        o.refresh(&st, motion, &shown, topic::PLACES).unwrap();
        assert_eq!((lies(&o), o.main), (2, Zone::Right));
    }
    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        for floating in [false, true, false] {
            st.cfg.bar.style = smooth_core::config::BarStyle::Islands;
            st.cfg.bar.floating_panels = floating;
            for what in [What::Home, What::Notes, What::Timer, What::Mail, What::Code] {
                assert_eq!(grows_from(&st, 1, &what), (!floating).then_some(Island::Status));
            }
            // From its own widget the inbox opens there, but only as long as that is on the bar.
            st.post.apart = true;
            assert_eq!(grows_from(&st, 1, &What::Mail), (!floating).then_some(Island::Status));
            st.cfg.bar.add(Island::Mail);
            assert_eq!(grows_from(&st, 1, &What::Mail), None);
            st.cfg.bar.remove(Island::Mail);
            st.post.apart = false;
            assert_eq!(grows_from(&st, 1, &What::Player), (!floating).then_some(Island::Music));
            assert_eq!(grows_from(&st, 1, &What::Start), None, "it stands over its button");
            assert_eq!(grows_from(&st, 1, &What::Quick(Quick::Main)), (!floating).then_some(Island::System));
            assert_eq!(grows_from(&st, 1, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Clock);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        let out = [Island::System, Island::Status];
        assert!(Side::Clock.shows(&out, Island::Status) && !Side::Clock.shows(&out, Island::Apps) && !Side::Clock.shows(&out, Island::Music));
    }
}
