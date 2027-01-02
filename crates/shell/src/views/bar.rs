//! The bar: the widgets, the music, and the clock with what goes on beside it.
use crate::layout::{DOCK_PAD, DOCK_ROUND};
use crate::says::Is;
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::agents::Phase;
use smooth_core::call::Talk;
use smooth_core::centre::{self, Room, Thing};
use smooth_core::color::{Color, Palette};
use smooth_core::company::Person;
use smooth_core::config::{Ai, Count, Detail, DiskShows, Island, Width};
use smooth_core::controls::{self, shift, wide, Can, Tray, Wide};
use smooth_core::date::{countdown, minutes, Date};
use smooth_core::feeds::Sky;
use smooth_core::guide::{Provider, Trouble};
use smooth_core::i18n::{plural, span, tr, weekday_short};
use smooth_core::join::RHYTHM;
use smooth_core::pass::Pass;
use smooth_core::screens::Reach;
use smooth_core::spotify::Ask;
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window, LITTLE};
use smooth_core::voice::{Says, Switch, Voice};
use smooth_core::{inner, rect, Rect};
use std::time::{Duration, Instant};

pub const H: f32 = 40.0;
/// There is one ground in the bar, for whatever is pointed at, has its panel open, or goes on beside the clock: a tile of
/// this height, `EDGE` inside its widget. In the dock that lies `DOCK_PAD` inside the dock, whose corners count.
const LIT: f32 = 34.0;
pub(super) const EDGE: f32 = 3.0;
/// From what a widget shows to the edge of the tile around it. Of two that are joined the tiles are `NEXT` apart.
const PAD: f32 = RHYTHM / 2.0 - 1.0;
const NEXT: f32 = RHYTHM - 2.0 * PAD;
/// From what a widget shows to its own edge.
pub(super) const AIR: f32 = EDGE + PAD;
/// The corners of that tile: they have the same centre as those of what it lies in.
pub(super) fn lit_round(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        inner(DOCK_ROUND, DOCK_PAD + EDGE)
    } else {
        inner(H / 2.0, EDGE)
    }
}
/// The tile from `x` on, `w` wide, in a widget that is `h` high.
pub(super) fn tile(x: f32, w: f32, h: f32) -> Rect {
    rect(x, (h - LIT) / 2.0, w, LIT)
}
/// The same around one small picture. An island is round at its ends, so there it lies around the picture alone.
fn small_tile(st: &State, r: Rect, w: f32, side: f32) -> (Rect, f32) {
    if st.cfg.bar.dock() {
        return (r.center(w, LIT), lit_round(st));
    }
    (r.center(side, side), soft(side))
}
/// The air around a ring: an island with nothing else in it is a circle around that.
fn ring_air(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        AIR
    } else {
        (H - 24.0) / 2.0
    }
}
/// The same around a single sign.
fn sign_air(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        AIR
    } else {
        (H - SIGN) / 2.0
    }
}
/// Before the first app and after the last one.
pub fn ends(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        3.0
    } else {
        5.0
    }
}
pub const PILL_H: f32 = 46.0;
/// How wide one app is in the bar: its icon and the air around it. Small icons sit closer together.
pub fn slot(st: &State) -> f32 {
    (st.cfg.bar.icon_size + 14.0).max(34.0)
}

/// The tile behind an app while it is pressed or has the keyboard, and its corners. In the dock it holds the icon and the
/// mark under it; an island is round at its ends, so there it lies around the icon alone. `r`: the place of the app.
fn icon_tile(st: &State, r: Rect) -> (Rect, f32) {
    let (lit, round) = small_tile(st, r, r.w - 4.0, (st.cfg.bar.icon_size + 6.0).min(LIT));
    (if st.cfg.bar.dock() { lit } else { lit.offset(0.0, -1.0) }, round)
}

/// How tall the islands and the music are. In the dock everything is a little lower.
pub fn island_h(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        36.0
    } else {
        H
    }
}
pub fn pill_h(st: &State) -> f32 {
    if st.cfg.bar.dock() {
        40.0
    } else {
        PILL_H
    }
}
/// The sprite of the mark, among those of the apps.
pub const START: &str = "start:";
/// The packet, and how large it is.
pub const PACKET: &str = "packet:";
pub const PACKED: f32 = 22.0;
/// What goes on beside the clock can always be seen, so it keeps a little more away from whatever is next to it.
const BESIDE: f32 = 6.0;
/// The time, where it stands on one line, and what a timer has left beside it.
const CLOCK: f32 = 13.5;
/// The signs of the system: all of one size, so that their lines are equally thick and sharp, and how far they are apart.
const SIGN: f32 = 16.0;
const SIGNS: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
pub(super) struct Flow<'u, 'a, 'p> {
    pub ui: Option<&'u mut Ui<'a, 'p>>,
    pub sh: &'u Shared,
    pub c: Palette,
    pub x: f32,
    pub h: f32,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    pub fn gap(&mut self, w: f32) {
        self.x += w;
    }
    pub fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    pub fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
    /// One of the signs. It takes the room that can be seen of it: some leave a part of their square empty.
    fn sign(&mut self, glyph: char, col: Color) {
        let (off, w) = match glyph {
            g::MIC => (2.0, 12.0),
            _ if g::BATTERY.contains(&glyph) || g::CHARGING.contains(&glyph) => (2.0, 13.0),
            _ => (0.0, SIGN),
        };
        self.add(w, |ui, r| ui.p.icon(glyph, rect(r.x - off, r.y, SIGN, r.h), SIGN, col));
    }
    /// How well the network is heard, and how loud it is: what is missing there is faint, so the sign is always as wide.
    fn net(&mut self, st: &State) {
        let (glyph, x) = (net_glyph(st), self.x);
        if g::WIFI.contains(&glyph) {
            self.sign(g::WIFI[4], self.c.faint);
            self.x = x;
        }
        self.sign(glyph, if st.net.online { self.c.text } else { self.c.dim });
    }
    fn volume(&mut self) {
        self.add(SIGN, |ui, r| ui.say(Is::Sign(SIGN), r));
    }
    /// How loud it is. All numbers of two digits are as wide.
    fn loud(&mut self, st: &State, size: f32, weight: u16, col: Color) {
        let wide = |v: f32| self.sh.measure(&percent(v), size, weight, None).0;
        let w = wide(st.sound.volume).max(wide(0.88)).ceil() + 1.0;
        self.add(w, |ui, r| ui.say(Is::Number(size, weight, col), r));
    }
    /// No longer than `most`; what does not fit is cut.
    pub fn short(&mut self, s: &str, most: f32, size: f32, weight: u16, col: Color) {
        let w = (self.sh.measure(s, size, weight, None).0.ceil() + 1.0).min(most);
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    /// Something with a name of its own: when the widget changes it glides to its new place, or fades if it is new. `live`:
    /// it changes all the time, so its news are just there.
    pub fn part(&mut self, key: impl std::hash::Hash, live: bool, draw: &dyn Fn(&mut Flow)) -> Rect {
        let mut dry = Flow { ui: None, sh: self.sh, c: self.c, x: self.x, h: self.h };
        draw(&mut dry);
        let r = rect(self.x, 0.0, dry.x - self.x, self.h);
        if let Some(ui) = &mut self.ui {
            ui.begin(key, r);
            if live {
                ui.live();
            }
        }
        draw(self);
        if let Some(ui) = &mut self.ui {
            ui.end();
        }
        r
    }
}

/// The buttons a widget has while the bar is arranged: how much room they take before and after what it shows.
const TAKE_OFF: f32 = 21.0;
const RESIZE: f32 = 31.0;
/// The same for what fills its widget from edge to edge.
const SNUG: f32 = 6.0;
fn frame(st: &State, ctx: Ctx, i: Island) -> (f32, f32) {
    if !st.arranges(ctx.monitor) || matches!(i, Island::Apps | Island::Start | Island::Tools | Island::Parcel) {
        return (0.0, 0.0);
    }
    let snug = match i {
        Island::Status | Island::System | Island::Music => 0.0,
        Island::Ai if ctx.width(i) != Width::Wide && st.cfg.ai.detail == Detail::Rings => SNUG,
        Island::Wallpaper | Island::Tray => SNUG,
        _ if ctx.width(i) == Width::Compact => SNUG,
        _ => 0.0,
    };
    (if st.keeps(ctx.monitor, i) { 0.0 } else { TAKE_OFF + snug }, if st.cfg.widths(i).len() > 1 { RESIZE + snug } else { 0.0 })
}

/// Where they are in a widget of `w`×`h`.
pub fn buttons(st: &State, ctx: Ctx, i: Island, w: f32, h: f32) -> (Option<Rect>, Option<Rect>) {
    let (before, after) = frame(st, ctx, i);
    ((before > 0.0).then(|| rect(7.0, h / 2.0 - 9.0, 18.0, 18.0)), (after > 0.0).then(|| rect(w - 34.0, h / 2.0 - 11.0, 26.0, 22.0)))
}

/// How much air a widget has before and after what it shows. Two that are joined come so much closer that there is the
/// same space between all that is in them.
pub fn air(st: &State, ctx: Ctx, i: Island) -> (f32, f32) {
    let icon = ends(st) + (slot(st) - st.cfg.bar.icon_size) / 2.0;
    match i {
        Island::Music if st.track.is_none() || st.guest_on(ctx.monitor).is_some() => (AIR, AIR),
        Island::Music => (8.0, if ctx.width(i) == Width::Wide { 10.0 } else { 16.0 }),
        Island::Apps | Island::Start => (icon, icon),
        Island::Memory | Island::Cpu | Island::Disk if ctx.width(i) == Width::Compact => (ring_air(st), ring_air(st)),
        Island::Ai if ringed(st, ctx) => (ring_air(st), ring_air(st)),
        Island::ShowDesktop | Island::Chat | Island::Clips | Island::Toolbox => (sign_air(st), sign_air(st)),
        Island::Spaces if ctx.width(i) == Width::Compact => (sign_air(st), sign_air(st)),
        Island::Mail if mail_bare(st, ctx) => (sign_air(st), sign_air(st)),
        // The tile of the code ends as far from the end as from above and below.
        Island::Mail if ctx.code_by_mail(st) => (AIR, EDGE),
        Island::Trumpet if ctx.width(i) == Width::Compact || !crate::trumpet::awake(st) => (sign_air(st), sign_air(st)),
        Island::Discord if st.call.is_none() && !st.arranges(ctx.monitor) => (sign_air(st), sign_air(st)),
        _ => (AIR, AIR),
    }
}
/// The line between two widgets of the dock.
pub fn line(h: f32) -> Rect {
    rect(0.0, (h - 16.0) / 2.0, 1.0, 16.0)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let h = if i == Island::Music { pill_h(st) } else { island_h(st) };
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h };
    island(&mut f, st, ctx, i);
    let (before, after) = frame(st, ctx, i);
    // One with nothing in it is not there, buttons or not.
    (if f.x > 0.0 { f.x.ceil() + before + after } else { 0.0 }, h)
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    if st.arranges(ctx.monitor) {
        return arranged(ui, i);
    }
    let guest = st.guest_on(ctx.monitor).filter(|_| i == Island::Music);
    ui.out.steady = super::quick::steady(st, &What::Island(i));
    if let Some(whole) = whole(st, i).filter(|_| guest.is_none()) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, lit_round(st), whole.1);
        s.ground = Some(tile(EDGE, a.w - 2.0 * EDGE, a.h));
        s.alt = Act::Open(What::Menu(Menu::Bar(Some(i))));
        s.detail = detail(st, i);
        if i == Island::Music && st.puts_on() {
            s.tip = Some(st.source_name());
        } else if i == Island::Music {
            // Nothing lights up behind it. Its cover comes towards the pointer instead, as the others do.
            (s.glow, s.pic) = (None, Some(song_key(st)));
            if is_wide(st, ctx) {
                // Only the part with the song; the panel opens from its cover.
                let p = wide_now(st, a.h);
                (s.r, s.origin, s.zone) = (p.left, Some(p.cover), Zone::Playing);
            }
        }
        // Without words on it, it says them when pointed at.
        s.tip = match i {
            Island::Ai if ctx.width(i) != Width::Wide && st.cfg.ai.detail == Detail::Rings => Some(s.detail.clone()),
            Island::ShowDesktop | Island::Clips => Some(s.label.clone()),
            Island::Keyboard => Some(s.detail.clone()),
            Island::Chat => Some(if s.detail.is_empty() { s.label.clone() } else { s.detail.clone() }),
            Island::Music => s.tip.take(),
            Island::Wallpaper => None,
            // What is wrong has no words on it as long as there is mail to show.
            Island::Mail if mail_trouble(st).is_some() => Some(format!("{}: {}", s.label, s.detail)),
            // And neither has the mailbox a mail came to.
            Island::Mail if st.several() && st.post.count() > 0 => Some(s.detail.clone()),
            Island::Trumpet if !crate::trumpet::awake(st) => Some(format!("{}: {}", s.label, s.detail)),
            _ => (ctx.width(i) == Width::Compact && !s.detail.is_empty()).then(|| format!("{}: {}", s.label, s.detail)),
        };
    }
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h }, st, ctx, i);
}

/// A widget while it is being arranged: what it shows, and beside it the buttons to take it off and to change its size.
/// Nothing sticks out, so nothing covers a neighbour.
fn arranged(ui: &mut Ui, i: Island) {
    let (st, ctx, c, a) = (ui.st, ui.ctx, ui.c, ui.p.area());
    let sh = ui.p.shared();
    if i == Island::Tools {
        return tools(ui);
    }
    let chip = a.inset(2.0, 1.0);
    // What is joined lies on one ground, which is not painted here.
    let alone = !ctx.in_run(i);
    if st.cfg.bar.dock() && alone {
        let held = st.held == Some(i);
        if held || st.bar(ctx.monitor).spread() {
            // It passes over the others and over the wallpaper between them, so it needs a ground of its own, and keeps it until it has landed.
            ui.p.fill(chip, chip.h / 2.0, c.solid);
        }
        if held {
            ui.p.stroke(chip.inset(0.5, 0.5), chip.h / 2.0, 1.0, c.rim);
        }
        // On the solid bar nothing else says where one ends and the next begins.
        ui.p.fill(chip, chip.h / 2.0, c.card);
    }
    if !st.look.animations && alone {
        // Without movement a line says that they can be moved.
        ui.p.stroke(chip, chip.h / 2.0, 1.4, c.accent.alpha(0.6));
    }
    let name = super::settings::island_name(i);
    let s = ui.spot(a, name, 0.0, Act::None);
    (s.glow, s.alt, s.detail) = (None, Act::Open(What::Menu(Menu::Bar(Some(i)))), tr("Drag to move").into());
    let (before, after) = frame(st, ctx, i);
    let mut out = Out::default();
    ui.p.inner(rect(before, 0.0, a.w - before - after, a.h), |p| {
        let h = p.area().h;
        let mut inside = Ui::new(p, st, ctx);
        island(&mut Flow { ui: Some(&mut inside), sh, c, x: 0.0, h }, st, ctx, i);
        out = inside.out;
    });
    // Of all that only what moves is taken over; a click means the widget now.
    ui.out.sprites.extend(out.sprites.into_iter().map(|s| Sprite { r: s.r.offset(before, 0.0), magnify: false, ..s }));
    ui.out.faces.extend(out.faces.into_iter().map(|f| Face { r: f.r.offset(before, 0.0), ..f }));
    ui.out.wave = out.wave.map(|(r, c)| (r.offset(before, 0.0), c));
    ui.out.marquee = out.marquee.map(|(r, t, s)| (r.offset(before, 0.0), t, s));
    let (off, resize) = buttons(st, ctx, i, a.w, a.h);
    if let Some(r) = off {
        ui.p.circle(r.cx(), r.cy(), 9.0, c.text.alpha(0.9));
        ui.p.icon(g::CLOSE, r, 8.5, c.on_text);
        let s = ui.spot(rect(2.0, 2.0, 27.0, a.h - 4.0), tr("Remove from the bar"), 0.0, Act::Row(std::rc::Rc::new(move |r| r.take_off(i))));
        (s.glow, s.detail, s.tip) = (None, name.into(), Some(tr("Remove from the bar").into()));
    }
    if let Some(r) = resize {
        ui.p.fill(r, 8.0, c.track);
        // The widget itself, in its size.
        let now = st.width_on(ctx.monitor, i);
        let w = match now {
            Width::Compact => 6.0,
            Width::Normal => 11.0,
            Width::Wide => 16.0,
        };
        ui.p.stroke(r.center(16.0, 7.0), 3.0, 1.0, c.faint);
        ui.p.fill(rect(r.cx() - 8.0, r.cy() - 3.5, w, 7.0), 3.0, c.text);
        let mut says = format!("{}: {}", tr("Size"), super::settings::width_name(now));
        if ctx.width(i) != now {
            says += &format!(" ({})", tr("no room for it here"));
        }
        let s = ui.spot(r, tr("Size"), 8.0, Act::Resize(i));
        (s.detail, s.tip) = (format!("{name}, {}", super::settings::width_name(now)), Some(says));
    }
}

/// How high the buttons for arranging are, and what is around them.
pub const TOOLS: f32 = 44.0;
const ROUND_TOOLS: f32 = 7.0;
/// What is changed counts for this screen or for all of them. Nothing where that is the same.
fn reaches(st: &State, monitor: isize) -> Option<[String; 2]> {
    let bar = &st.cfg.bar;
    let others: Vec<isize> = st.plugs.iter().map(|p| p.monitor).filter(|m| *m != monitor && bar.on(&st.plugs, *m)).collect();
    let mut like: Vec<isize> = others.clone();
    // What happens on the main screen also happens on those that are like it, and then it says so.
    like.retain(|m| st.plugs.iter().any(|p| p.monitor == monitor && p.main) && bar.follows(&st.plugs, *m));
    if like.len() == others.len() {
        return None;
    }
    let here = match &like[..] {
        [] => tr("This screen").to_string(),
        [m] => format!("{} + {}", tr("This screen"), super::desk::name(st, *m)),
        all => tr("This screen + {} others").replace("{}", &all.len().to_string()),
    };
    Some([here, tr("Every screen").into()])
}
/// The widths of the two choices, of the button that adds and of the one that ends it.
fn tools_wide(st: &State, sh: &Shared, monitor: isize) -> [f32; 3] {
    let wide = |t: &str| sh.measure(t, 13.0, 600, None).0.ceil();
    let two = reaches(st, monitor).map_or(0.0, |v| 2.0 * v.iter().map(|t| wide(t)).fold(0.0, f32::max) + 2.0 * 24.0 + 9.0);
    [two, wide(tr("Add")) + 46.0, wide(tr("Done")) + 30.0]
}
/// Over the bar: what a change counts for, what else there is, and the way out.
fn tools(ui: &mut Ui) {
    let (st, m) = (ui.st, ui.ctx.monitor);
    let (two, add, done) = tools_wide(st, ui.p.shared(), m).into();
    let mut a = ui.p.area().inset(ROUND_TOOLS, ROUND_TOOLS);
    if let Some([here, all]) = reaches(st, m) {
        let on = |r| (st.reach == r, Act::Reach(r));
        let ((a0, b0), (a1, b1)) = (on(Reach::Here), on(Reach::Everywhere));
        ui.segments(a.cut_left(two), &[(here, a0, b0), (all, a1, b1)]);
        a.cut_left(ROUND_TOOLS);
    }
    ui.button(a.cut_left(add), Some(g::ADD), tr("Add"), Kind::Normal, Act::Open(What::Menu(Menu::Add))).detail = tr("Add a widget").into();
    a.cut_left(ROUND_TOOLS);
    ui.button(a.cut_left(done), None, tr("Done"), Kind::Primary, Act::Arrange(false));
}

/// What an island says, in words.
pub fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {}", d.letter, tr("{} free").replace("{}", &bytes(d.free))),
            DiskShows::Activity => format!("{}: {}", d.letter, tr("{} active").replace("{}", &percent(d.busy))),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Spaces => st.spaces.here.and_then(|id| st.spaces.get(id)).map_or(String::new(), |s| s.name.clone()),
        Island::Discord => st.call.as_ref().map_or(String::new(), |t| {
            let voice = match t.says {
                Some(Says::Voice(_, v)) => Some(v),
                _ => st.company.voice,
            };
            let state = match voice {
                Some(v) if v.deafened => tr("sound off"),
                Some(v) if v.muted => tr("microphone off"),
                _ => "",
            };
            [lasts(t).unwrap_or_else(|| tr("In a call").into()), state.into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
        }),
        Island::Chat => super::chat::news(&st.chat).into(),
        Island::Keyboard => st.keyboard.layout().map_or(String::new(), |l| if l.keyboard().is_empty() { l.name.clone() } else { format!("{}, {}", l.name, l.keyboard()) }),
        Island::Trumpet if !crate::trumpet::awake(st) => tr("not running").into(),
        Island::Trumpet => {
            let on = st.sound.devices.iter().find(|d| d.id == st.sound.device).map_or(tr("No output"), |d| smooth_core::line::named(&d.name).0);
            format!("{on}, {}", if st.sound.muted { tr("Muted").into() } else { percent(st.sound.volume) })
        }
        Island::System => {
            let net = match &st.net.name {
                n if !n.is_empty() => n,
                _ if st.links.air.is_some_and(|a| a.flight) => tr("Airplane mode"),
                _ => tr("Not connected"),
            };
            let all = format!("{net}, {}", percent(st.sound.volume));
            all + &st.awake.map_or(String::new(), |a| format!(", {}, {}", tr("Screen kept on"), super::quick::awake_for(&a)))
        }
        Island::Mail => {
            // With several of them it is said where, too.
            let of = |user: &str| if st.several() { format!("{} · ", st.box_name(user)) } else { String::new() };
            let last = st.post.newest().filter(|_| !st.watched()).map(|(user, h)| format!("{}{}, {}", of(user), h.name, super::inbox::subject(h)));
            let trouble = mail_ill(st).map(|(user, t)| format!("{}{}", of(user), super::mail::complaint(Provider::Other, t).0));
            let each = st.cfg.mail.accounts.iter().filter(|a| a.enabled).map(|a| (a, st.post.count_of(&a.user))).filter(|x| x.1 > 0);
            let each: Vec<_> = each.map(|(a, n)| format!("{} {n}", st.box_name(&a.user))).collect();
            let says = if each.len() > 1 { format!("{} ({})", mail_says(st), each.join(", ")) } else { mail_says(st) };
            let mut all = says;
            for s in [last, trouble].into_iter().flatten() {
                all += if all.ends_with(['.', '!', '?', '…']) { " " } else { ". " };
                all += &s;
            }
            all
        }
        _ => String::new(),
    }
}
/// What is wrong with a mailbox, first of all what somebody has to do something about.
fn mail_ill(st: &State) -> Option<(&str, Trouble)> {
    let all = || st.cfg.mail.accounts.iter().filter_map(|a| Some((a.user.as_str(), super::mail::trouble(st.mail.get(&a.user)?)?)));
    all().find(|(_, t)| !t.passes()).or_else(|| all().next())
}
fn mail_trouble(st: &State) -> Option<Trouble> {
    mail_ill(st).map(|(_, t)| t)
}
/// How it is with the mail, in a few words.
fn mail_says(st: &State) -> String {
    match st.post.count() {
        _ if st.cfg.mail.accounts.is_empty() => tr("Connect a mailbox").into(),
        _ if !st.post.known() && mail_trouble(st).is_none() => tr("Connecting…").into(),
        _ if !st.post.known() => tr("No mail yet").into(),
        0 => tr("All read").into(),
        n => plural(n as u64, "unread mail", "unread mails"),
    }
}
/// Only its sign, and nothing beside it.
fn mail_bare(st: &State, ctx: Ctx) -> bool {
    ctx.width(Island::Mail) == Width::Compact && st.post.count() == 0 && !ctx.code_by_mail(st)
}
/// The mail: its sign, how many are unread, who wrote last and what about. A code that has just come stands there to be
/// copied, for as long as it would stand beside the clock.
fn mail(f: &mut Flow, st: &State, ctx: Ctx) {
    /// The longest a name gets, and the subject behind it.
    const NAME: f32 = 130.0;
    const ABOUT: f32 = 210.0;
    let (i, c) = (Island::Mail, f.c);
    let (small, wide) = (ctx.width(i) == Width::Compact, ctx.width(i) == Width::Wide);
    let (n, trouble, code) = (st.post.count(), mail_trouble(st), ctx.code_by_mail(st));
    let known = st.post.known();
    let side = air(st, ctx, i);
    f.gap(side.0);
    let (x, mid) = (f.x, f.h / 2.0);
    f.part("sign", false, &|f| f.icon(g::MAIL, SIGN, if known { c.text } else { c.dim }));
    if let (Some(t), Some(ui)) = (trouble, f.ui.as_mut()) {
        let r = rect(x + SIGN - 3.0, mid - 11.0, 8.0, 8.0);
        ui.part("trouble", r, |ui| ui.p.circle(r.cx(), r.cy(), 3.5, if t.passes() { c.warn } else { c.bad }));
    }
    if n > 0 {
        f.gap(6.0);
        let many = if n > 99 { "99+".into() } else { n.to_string() };
        f.part(("many", &many), false, &|f| f.text(&many, 13.0, 600, c.text));
    }
    let last = st.post.newest().filter(|_| known);
    if code {
        // A link is good or bad by who wrote, so that is always the one who did. With little room its chip says it.
        let way = st.offer().filter(|k| k.way.is_some());
        let who = way.map(|k| (k.way.as_ref().map_or(0, |w| w.uid), &k.from)).or_else(|| last.map(|(_, h)| (h.uid, &h.name)));
        if let Some((uid, name)) = who.filter(|_| !small && !st.watched()) {
            f.gap(8.0);
            f.part(("who", uid, name), false, &|f| f.short(name, NAME, 13.0, 400, c.text));
        }
        f.gap(8.0);
        chip(f, st, ctx, Thing::Code);
        // It is not the clock whose menu that is.
        if let Some(s) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
            s.alt = Act::Open(What::Menu(Menu::Bar(Some(i))));
        }
    } else if !small && !(last.is_some() && st.watched()) {
        // While somebody records the screen, how many there are is all that is said.
        f.gap(8.0);
        match last {
            Some((user, h)) => {
                let (name, about) = (h.name.as_str(), super::inbox::subject(h));
                f.part(("who", user, h.uid), false, &|f| f.short(name, NAME, 13.0, if wide { 600 } else { 400 }, c.text));
                if wide {
                    f.gap(7.0);
                    let w = (f.sh.measure(about, 13.0, 400, None).0.ceil() + 1.0).min(ABOUT);
                    f.part(("about", user, h.uid), false, &|f| {
                        f.add(w, |ui, r| {
                            let line = rect(r.x, r.cy() - 9.0, r.w, 18.0);
                            ui.p.text_fading(about, line, Ui::style(13.0, 400, c.dim, Align::Left), 28.0);
                        })
                    });
                }
            }
            None => {
                // What is wrong matters more than that there is nothing new.
                let says = trouble.map_or_else(|| mail_says(st), |t| super::mail::complaint(Provider::Other, t).0.to_string());
                f.part(("says", &says), false, &|f| f.short(&says, NAME + 60.0, 13.0, 400, c.dim));
            }
        }
    }
    f.gap(side.1);
}

/// The sound, under the sign of BetterTrumpet: how loud it is, and where it plays. Without BetterTrumpet only its sign is left,
/// as pale as a program that sleeps.
fn trumpet(f: &mut Flow, st: &State, ctx: Ctx) {
    /// The longest the name of an output gets.
    const NAME: f32 = 150.0;
    const SIDE: f32 = 22.0;
    let (i, c) = (Island::Trumpet, f.c);
    let (awake, muted) = (crate::trumpet::awake(st), st.sound.muted);
    let side = air(st, ctx, i);
    f.gap(side.0);
    let much = if awake && !muted { 1.0 } else { 0.45 };
    f.part(("sign", awake, muted), false, &|f| {
        f.add(SIDE, |ui, r| {
            crate::logo::popper(ui.p, rect(r.x, r.cy() - SIDE / 2.0, SIDE, SIDE), much);
            if awake && muted {
                super::company::strike(ui.p, r.cx(), r.cy(), 8.0, c.text, c.solid);
            }
        })
    });
    if awake && ctx.width(i) != Width::Compact {
        f.gap(8.0);
        if ctx.width(i) == Width::Wide {
            let on = st.sound.devices.iter().find(|d| d.id == st.sound.device).map_or(tr("No output"), |d| smooth_core::line::named(&d.name).0);
            f.part(("output", on), false, &|f| f.short(on, NAME, 13.0, 400, c.text));
            f.gap(8.0);
        }
        let ink = if muted { c.dim } else { c.text };
        f.loud(st, 13.0, 600, ink);
    }
    f.gap(side.1);
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Music if st.puts_on() => Some((tr("Put on some music").into(), Act::PutOn)),
        Island::Music => st.track.as_ref().map(|t| (format!("{} – {}", t.title, t.artist), Act::Toggle(What::Player))),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Spaces => w("Workspaces"),
        Island::ShowDesktop => Some((super::settings::island_name(i).into(), Act::ShowDesktop)),
        Island::Chat => Some((super::settings::island_name(i).into(), Act::Toggle(What::Chat))),
        Island::Mail => Some((super::settings::island_name(i).into(), Act::Toggle(What::Mail))),
        Island::Clips => Some((super::settings::island_name(i).into(), Act::Toggle(What::Clips))),
        Island::Trumpet => Some((super::settings::island_name(i).into(), Act::Toggle(What::Widget(i)))),
        Island::Keyboard => st.keyboard.layout().map(|_| (super::settings::island_name(i).into(), Act::Open(What::Menu(Menu::Keyboard)))),
        Island::Status | Island::System | Island::Start | Island::Apps | Island::Tray | Island::Discord | Island::Toolbox | Island::Tools | Island::Parcel => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&Plan, Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    smooth_core::i18n::percent((v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.level
    }
}
/// The colour of a limit that needs attention: little is left, or it goes too fast. The bar and the panel say the same.
pub fn tone(c: &Palette, p: &Plan, w: &Window, now: i64) -> Option<Color> {
    match w.used {
        u if u >= LITTLE => Some(if u > 92.0 { c.bad } else { c.warn }),
        _ => (!p.stale(now) && w.hurries(now)).then_some(c.warn),
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}{}", bytes(v as u64), tr("/s"))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() && st.links.air.is_some_and(|a| a.flight) {
        g::AIRPLANE
    } else if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
/// What the bar says of the sound. While it is turned that is the same for many pictures of the screen.
pub fn heard(st: &State) -> u64 {
    let s = &st.sound;
    // What fills the sign for a moment goes along with every step.
    let shown = st.volume_shown().then_some(s.volume.to_bits());
    smooth_compose::painter::mark((volume_glyph(s), percent(s.volume), s.muted, &s.device, shown))
}
/// What such a place on a widget says of the sound to somebody who cannot see it.
pub fn tells(st: &State, w: &What, act: &Act) -> Option<String> {
    match (w, act) {
        (What::Island(Island::System), Act::Toggle(What::Quick(Quick::Main))) => Some(detail(st, Island::System)),
        (What::Island(Island::Status), Act::Toggle(What::Quick(Quick::Main))) => Some(percent(st.sound.volume)),
        (What::Island(Island::Trumpet), Act::Toggle(What::Widget(Island::Trumpet))) => Some(detail(st, Island::Trumpet)),
        _ => None,
    }
}
pub fn volume_glyph(s: &smooth_platform::audio::Sound) -> char {
    glyph_of(smooth_core::mixer::Loud { volume: s.volume, muted: s.muted })
}
pub fn glyph_of(s: smooth_core::mixer::Loud) -> char {
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().flat_map(|key| st.tray.iter().enumerate().filter(move |(_, t)| t.available() && t.pin_key == *key).map(|(i, _)| i))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = ((ctx.w * 0.18 / 32.0) as usize).max(2);
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(AIR - 8.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| {
            super::quick::tray_sprite(ui, i, r.center(32.0, LIT));
            let (lit, round) = small_tile(st, r, 30.0, 28.0);
            if let Some(s) = ui.out.spots.last_mut() {
                (s.ground, s.glow) = (Some(lit), Some(round));
            }
        });
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, LIT);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            let (lit, round) = small_tile(st, r, 34.0, 28.0);
            ui.spot(q, tr("In the background"), round, Act::Open(What::Quick(Quick::Main))).ground = Some(lit);
        });
    }
    f.gap(AIR - 8.0);
}

/// How long a call has lasted, in minutes. Seconds would only make the bar restless.
pub fn lasts(t: &Talk) -> Option<String> {
    Some(span((t.since?.elapsed().as_secs() as i64 / 60).max(1) * 60))
}
/// What has a place in the widget of Discord.
pub fn call_key(st: &State) -> String {
    format!("{:?}", st.call.as_ref().map(|t| (t.since.is_some(), can_leave(t), !st.company.others().is_empty())))
}
/// Is there a way out of the call, or could there be one as soon as Discord answers?
fn can_leave(t: &Talk) -> bool {
    t.leave.is_some() || !matches!(t.says, Some(Says::Voice(..)))
}
/// What a call is like, for whoever arranges the bar or chooses what is on it.
pub fn sample_call() -> Talk {
    Talk { exe: String::new(), since: Instant::now().checked_sub(Duration::from_secs(12 * 60)), says: Some(Says::Voice(0, Voice { muted: false, deafened: false })), leave: Some(0) }
}
/// The pictures of the others in the call, and how far it is from one to the next: they overlap a little.
const FACE: f32 = 22.0;
const STEP: f32 = 19.0;
/// So many are shown. One more is shown too: “+1” would take the same room and say less.
const FACES: usize = 5;
pub fn face(st: &State, p: &Person, r: Rect, loose: bool) -> Face {
    let quiet = if p.deafened { Some(g::HEADPHONES) } else { p.muted.then_some(g::MIC) };
    Face { id: p.id.clone(), r, loose, pic: st.icon(&format!("{}{}", crate::icons::PERSON, p.picture)), letter: p.letter(), quiet, app: false }
}
/// Who else is in the call. The panel has their names.
fn faces(f: &mut Flow, st: &State, all: &[&Person]) {
    let n = if all.len() > FACES + 1 { FACES } else { all.len() };
    let c = f.c;
    f.gap(5.0);
    for (i, p) in all[..n].iter().enumerate() {
        let r = rect(f.x + i as f32 * STEP, (f.h - FACE) / 2.0, FACE, FACE);
        if let Some(ui) = &mut f.ui {
            let face = face(st, p, r, true);
            ui.out.faces.push(face);
        }
    }
    f.gap(FACE + (n - 1) as f32 * STEP);
    let more = all.len() - n;
    if more > 0 {
        f.gap(5.0);
        f.part("more", true, &|f| f.text(&format!("+{more}"), 12.0, 600, c.dim));
    }
    f.gap(5.0);
}
/// The official mark is wider than high. This is its square.
const DISCORD: f32 = 18.0;
/// And of the tile it lies on during a call.
const CALLS: f32 = 22.0;
/// One of the buttons in it, and how far it is to the next.
const KEY: f32 = 28.0;
const BETWEEN: f32 = 4.0;

/// The call in Discord: its mark, how long it lasts and who is there, which open the panel, and the switches as they really are.
/// What is not known for sure is faint and cannot be pressed.
fn discord(f: &mut Flow, st: &State, ctx: Ctx) {
    let (i, c) = (Island::Discord, f.c);
    let mark = |f: &mut Flow| f.add(DISCORD, |ui, r| ui.part("mark", r.center(DISCORD, DISCORD), |ui| services::draw(ui, Mark::Discord, r.center(DISCORD, DISCORD))));
    let lead = |ui: &mut Ui, r: Rect, ground: Rect, to: Act| {
        let s = ui.spot(r, "Discord", lit_round(st), to);
        (s.ground, s.alt, s.detail) = (Some(ground), Act::Open(What::Menu(Menu::Bar(Some(i)))), detail(st, i));
        if s.detail.is_empty() {
            s.tip = Some(s.label.clone());
        }
    };
    let Some(t) = st.call.clone().or_else(|| st.arranges(ctx.monitor).then(sample_call)) else {
        if st.cfg.bar.discord_stays {
            let air = (sign_air(st) - 1.0).max(0.0);
            let badge = st.discords().find_map(|w| st.badges.get(&w.hwnd)).cloned();
            if let Some(ui) = &mut f.ui {
                let a = ui.p.area();
                lead(ui, a, tile(EDGE, a.w - 2.0 * EDGE, a.h), st.to_discord());
            }
            f.gap(air);
            let x = f.x;
            mark(f);
            if let Some(b) = badge {
                f.x = x + DISCORD - 7.0;
                f.add(12.0, |ui, r| ui.part("badge", r, |ui| ui.p.image_fit(&b, rect(r.x, r.cy() - 1.0, 12.0, 12.0), 1.0)));
                f.x = x + DISCORD;
            }
            f.gap(air);
        }
        return;
    };
    let (small, wide) = (ctx.width(i) == Width::Compact, ctx.width(i) == Width::Wide);
    let (window, voice) = match t.says {
        Some(Says::Voice(w, v)) => (w, Some(v)),
        _ => (0, None),
    };
    // Discord itself may know better than its window, which says nothing while it is minimised.
    let seen = voice.or(st.company.voice);
    let others = if wide && st.call.is_some() { st.company.others() } else { vec![] };
    let head = |f: &mut Flow| {
        f.gap(AIR - 1.0);
        f.add(CALLS, |ui, r| ui.part("mark", r.center(CALLS, CALLS), |ui| services::tile(ui, Mark::Discord, r.center(CALLS, CALLS))));
        if !small {
            f.gap(8.0);
            let says = lasts(&t).unwrap_or_else(|| tr("In a call").into());
            f.part("time", true, &|f| f.text(&says, 13.0, 600, c.good));
        }
        f.gap(3.0);
        if !others.is_empty() {
            faces(f, st, &others);
        }
        f.gap(3.0);
    };
    let mut dry = Flow { ui: None, sh: f.sh, c, x: 0.0, h: f.h };
    head(&mut dry);
    if let Some(ui) = &mut f.ui {
        let a = ui.p.area();
        // With nothing to press beside it, all of it leads there.
        let w = if voice.is_some() { dry.x } else { a.w };
        let ground = tile(EDGE, if voice.is_some() { w - EDGE } else { w - 2.0 * EDGE }, a.h);
        lead(ui, rect(0.0, 0.0, w, a.h), ground, Act::Toggle(What::Widget(i)));
        if let (Some(Says::Nothing(why)), Some(s)) = (t.says, ui.out.spots.last_mut()) {
            s.tip = Some(super::widgets::silent(why).into());
        } else if let Some(s) = ui.out.spots.last_mut().filter(|_| small) {
            s.tip = Some(format!("Discord: {}", s.detail));
        }
    }
    head(f);
    let off = seen.unwrap_or(Voice { muted: false, deafened: false });
    let keys: &[Switch] = match small {
        // There is room for one. Without headphones nothing else matters.
        true if off.deafened => &[Switch::Deafen],
        true => &[Switch::Mute],
        false => &[Switch::Mute, Switch::Deafen],
    };
    let ground = |r: Rect| (r.center(KEY, KEY), soft(KEY));
    for (n, s) in keys.iter().enumerate() {
        let on = seen.is_some() && off.on(*s);
        f.gap(if n > 0 { BETWEEN } else { 0.0 });
        let (glyph, names) = super::widgets::call_key(*s);
        let ink = match seen {
            None => c.faint,
            Some(_) if on => c.solid,
            Some(_) => c.text,
        };
        let plate = if on { c.bad } else { c.track };
        f.add(KEY, |ui, r| {
            let (lit, round) = ground(r);
            ui.plate(("off", s), lit, round, plate);
            ui.part(("call", s), lit, |ui| {
                ui.p.icon(glyph, r, SIGN, ink);
                if on {
                    super::company::strike(ui.p, r.cx(), r.cy(), 7.0, ink, plate);
                }
            });
            if voice.is_some() {
                let s = ui.spot(r, names[on as usize], round, Act::Discord(window, *s, !on));
                (s.ground, s.role, s.tip, s.alt) = (Some(lit), Role::Toggle(on), Some(s.label.clone()), Act::Open(What::Menu(Menu::Bar(Some(i)))));
            }
        });
    }
    if wide && can_leave(&t) {
        f.gap(BETWEEN);
        f.add(KEY, |ui, r| {
            let (lit, round) = ground(r);
            ui.plate("leave", lit, round, c.track);
            ui.part("leave", lit, |ui| ui.p.icon(g::HANG_UP, r, SIGN, if t.leave.is_some() { c.bad } else { c.faint }));
            if let Some(w) = t.leave {
                let s = ui.spot(r, tr("Leave the call"), round, Act::HangUp(w));
                (s.ground, s.tip, s.alt) = (Some(lit), Some(s.label.clone()), Act::Open(What::Menu(Menu::Bar(Some(i)))));
            }
        });
    }
    // As far from the end as from above and below.
    f.gap((f.h - KEY) / 2.0 + 1.0);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    let (small, wide) = (ctx.width(i) == Width::Compact, ctx.width(i) == Width::Wide);
    match i {
        Island::Music => return music(f, st, ctx),
        Island::Apps => return apps(f, st, ctx),
        Island::Start => {
            f.gap(ends(st));
            start(f, st, ctx);
            return f.gap(ends(st));
        }
        Island::Tray => return tray(f, st, ctx),
        Island::Parcel => {
            let (w, h) = (super::arrivals::wide(small), f.h);
            // One place, whatever is in it: its picture and its name have places of their own, and another one in them comes gently.
            f.part("parcel", false, &|f| f.add(w, |ui, r| super::arrivals::parcel(ui, rect(r.x, 0.0, w, h))));
            return;
        }
        Island::Discord => return discord(f, st, ctx),
        Island::Mail => return mail(f, st, ctx),
        Island::Trumpet => return trumpet(f, st, ctx),
        Island::Toolbox => return super::toolbox::draw(f, st, ctx),
        Island::Tools => {
            // Drawn by `tools`; here it is only as wide as its words.
            let all = tools_wide(st, f.sh, ctx.monitor);
            let between = all.iter().filter(|w| **w > 0.0).count() as f32 + 1.0;
            return f.gap(all.iter().sum::<f32>() + between * ROUND_TOOLS);
        }
        Island::Chat => {
            f.gap(sign_air(st));
            let busy = st.chat.busy();
            let r = f.x;
            f.icon(g::CHAT, SIGN, if busy { c.accent } else { c.text });
            if let Some(ui) = f.ui.as_mut().filter(|_| st.chat.calls() && !busy) {
                ui.p.circle(r + SIGN + 1.0, f.h / 2.0 - 7.5, 3.5, c.accent);
            }
            return f.gap(sign_air(st));
        }
        Island::Spaces => {
            let side = if small { sign_air(st) } else { AIR };
            f.gap(side);
            let here = st.spaces.here.and_then(|id| st.spaces.get(id));
            let (gl, col) = here.map_or((g::SPACES, c.dim), |s| (super::spaces::sign(s.sign).0, c.text));
            f.part(("sign", gl), false, &|f| f.sign(gl, col));
            if !small {
                f.gap(8.0);
                let name = here.map_or(tr("Workspaces"), |s| &s.name);
                f.part(("name", name), false, &|f| f.short(name, 150.0, 13.0, 600, if here.is_some() { c.text } else { c.dim }));
            }
            return f.gap(side);
        }
        Island::Keyboard => {
            const SIZE: f32 = 13.0;
            let now = &st.keyboard;
            let Some(l) = now.layout() else { return };
            let wide = |s: &str| f.sh.measure(s, SIZE, 600, None).0;
            // As wide as the widest of them, so that the clock stays where it is.
            let w = now.layouts.iter().map(|l| wide(&l.short)).fold(now.sign.map_or(0.0, wide), f32::max).ceil() + 1.0;
            let says = now.sign.unwrap_or(&l.short);
            f.gap(AIR);
            f.part(("types", says), false, &|f| f.add(w, |ui, r| ui.center(says, r, SIZE, 600, c.text)));
            return f.gap(AIR);
        }
        Island::Clips => {
            f.gap(sign_air(st));
            f.icon(g::STASH, SIGN, c.text);
            return f.gap(sign_air(st));
        }
        Island::ShowDesktop => {
            f.gap(sign_air(st));
            f.icon(g::DESKTOP, SIGN, c.text);
            return f.gap(sign_air(st));
        }
        Island::Status => return status(f, st, ctx),
        Island::System => return system(f, st, ctx),
        _ => {}
    }
    if small {
        return compact(f, st, i);
    }
    f.gap(AIR);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), &percent(0.88), 13.0, 600, c.text);
            if wide {
                f.gap(9.0);
                history(f, &st.memory, 60, 76.0, load_color(&c, v));
                f.gap(9.0);
                f.sized(&format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)), &format!("{0} / {0}", bytes(s.mem_total)), 12.5, 400, c.dim);
            } else {
                f.gap(6.0);
                f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
            }
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 15.0, c.dim);
            f.gap(7.0);
            f.sized(&percent(v), &percent(0.88), 13.0, 600, c.text);
            f.gap(8.0);
            if wide {
                history(f, &st.cpu, 60, 120.0, load_color(&c, v));
                f.gap(9.0);
                let most = st.cpu.iter().copied().fold(v, f32::max);
                f.sized(&format!("{} {}", tr("max."), percent(most)), &format!("{} {}", tr("max."), percent(1.0)), 12.5, 400, c.dim);
            } else {
                history(f, &st.cpu, 30, 52.0, load_color(&c, v));
            }
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), &percent(0.88), 13.0, 600, c.text);
                }
            }
            if wide {
                let first = st.cfg.bar.disk == DiskShows::Free;
                f.gap(if first { 5.0 } else { 7.0 });
                f.text(&if first { format!("/ {}", bytes(d.total)) } else { format!("{} {}", bytes(d.free), tr("free")) }, 12.5, 400, c.dim);
                f.gap(10.0);
                history(f, &st.disk, 60, 76.0, c.accent);
                if first {
                    f.gap(8.0);
                    f.sized(&percent(d.busy), &percent(0.88), 12.5, 400, c.dim);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
            if wide {
                f.gap(8.0);
                f.add(96.0, |ui, r| {
                    let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
                    for (up, col) in [(false, c.accent), (true, c.good)] {
                        let mut h = vec![0.0; 60usize.saturating_sub(st.traffic.len())];
                        h.extend(st.traffic.iter().map(|t| if up { t.1 } else { t.0 } / peak));
                        ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h, 1.6, col, !up);
                    }
                });
                f.gap(9.0);
                f.icon(net_glyph(st), 13.0, c.dim);
                f.gap(6.0);
                let name = if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name };
                let w = f.sh.measure(name, 12.5, 400, None).0.min(110.0).ceil() + 1.0;
                f.add(w, |ui, r| ui.text(name, r, 12.5, 400, c.dim));
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if ringed(st, ctx) {
                f.x = 0.0;
                return rings(f, st);
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                marked(f, st, p, &w);
                f.gap(7.0);
                if cfg.detail == Detail::Names || wide {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), &percent(0.88), 13.0, 600, c.text);
                let left = w.resets_at - utc(st);
                if wide && left > 0 {
                    // How long until it is full again.
                    f.gap(6.0);
                    f.icon(g::RESTART, 10.0, c.faint);
                    f.gap(3.0);
                    f.text(&span(left), 12.5, 400, c.dim);
                }
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..if wide { 21 } else { 7 }).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
            if wide {
                let week: u32 = st.github.iter().filter(|d| d.0 > day.add(-7) && d.0 <= day).map(|d| d.2).sum();
                f.gap(10.0);
                f.text(&week.to_string(), 13.0, 600, c.text);
                f.gap(5.0);
                f.text(tr("in 7 days"), 12.5, 400, c.dim);
            }
        }
        Island::ScreenTime => {
            for (id, secs) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                if wide {
                    f.gap(5.0);
                    f.text(&span(secs), 12.5, 400, c.dim);
                    f.gap(7.0);
                }
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            wallpaper(f, st, 64.0);
        }
        _ => {}
    }
    f.gap(AIR);
}
/// A small picture of it, with the corners of the tile around it.
fn wallpaper(f: &mut Flow, st: &State, w: f32) {
    const GAP: f32 = 4.0;
    f.add(w, |ui, r| {
        let (r, round) = (r.center(w, LIT - 2.0 * GAP), inner(lit_round(st), GAP));
        match &st.wallpaper {
            Some(b) => ui.p.image(b, r, round, 1.0),
            None => ui.p.fill(r, round, ui.c.track),
        }
    });
}
/// Are the limits only rings, without a number?
fn ringed(st: &State, ctx: Ctx) -> bool {
    let w = ctx.width(Island::Ai);
    (w == Width::Compact || w != Width::Wide && st.cfg.ai.detail == Detail::Rings) && on_bar(st).next().is_some()
}

/// The mark of a service in the ring of its limit.
fn marked(f: &mut Flow, st: &State, p: &Plan, w: &Window) {
    let (c, now) = (f.c, utc(st));
    f.add(24.0, |ui, r| {
        ring(ui, st, r, 10.8, w, tone(&c, p, w, now));
        crate::marks::draw(ui, &p.maker, r.center(12.0, 12.0), if w.empty() { 0.5 } else { 1.0 });
    });
}
fn ring(ui: &Ui, st: &State, r: Rect, radius: f32, w: &Window, tone: Option<Color>) {
    let c = ui.c;
    // With nothing left the empty part is all there is to see of it, so that has to say so.
    let track = tone.map_or(c.track, |t| t.alpha(0.3));
    ui.p.ring(r.cx(), r.cy(), radius, 2.3, st.cfg.ai.shown(w.used / 100.0), tone.unwrap_or(c.dim), track);
}
/// Up to three limits, each around the mark of its service. Quiet until one needs attention. The rest is a click away.
fn rings(f: &mut Flow, st: &State) {
    let side = ring_air(st);
    f.gap(side);
    for (i, (p, w)) in on_bar(st).take(3).enumerate() {
        f.gap(if i > 0 { 7.0 } else { 0.0 });
        marked(f, st, p, &w);
    }
    f.gap(side);
}
/// The same as one small thing, one inside the other. There is room for a mark only if it is one alone.
fn nested(f: &mut Flow, st: &State) {
    let (c, side, now) = (f.c, ring_air(st), utc(st));
    let all: Vec<_> = on_bar(st).take(3).collect();
    f.gap(side);
    if let [(p, w)] = &all[..] {
        marked(f, st, p, w);
    } else {
        f.add(24.0, |ui, r| {
            for (i, (p, w)) in all.iter().enumerate() {
                ring(ui, st, r, 10.6 - 3.7 * i as f32, w, tone(&c, p, w, now));
            }
        });
    }
    f.gap(side);
}

/// The smallest a widget gets: a ring or an icon with at most one number. The rest is said when it is pointed at.
fn compact(f: &mut Flow, st: &State, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    let s = &st.stats;
    if i == Island::Ai && on_bar(st).next().is_some() {
        return nested(f, st);
    }
    let side = if matches!(i, Island::Memory | Island::Cpu | Island::Disk) { ring_air(st) } else { AIR };
    f.gap(side);
    match i {
        Island::Memory => gauge(f, if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 }, g::MEMORY),
        Island::Cpu => gauge(f, s.cpu, g::CPU),
        Island::Disk => {
            let d = s.disks.first().cloned().unwrap_or_default();
            let v = match st.cfg.bar.disk {
                DiskShows::Free if d.total > 0 => 1.0 - d.free as f32 / d.total as f32,
                DiskShows::Free => 0.0,
                DiskShows::Activity => d.busy,
            };
            gauge(f, v, g::DISK)
        }
        // Each arrow lights up while something goes that way.
        Island::Network => {
            for (glyph, v) in [("↓", s.down), ("↑", s.up)] {
                f.add(12.0, |ui, r| ui.center(glyph, r, 15.0, 600, if v > 20_000.0 { c.accent } else { c.faint }));
            }
        }
        Island::Github => {
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(6.0);
            f.text(&st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2).to_string(), 13.0, 600, c.text);
        }
        Island::ScreenTime => {
            f.icon(g::SCREEN, 14.0, c.dim);
            f.gap(6.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => wallpaper(f, st, 26.0),
        _ => f.icon(g::BOLT, 14.0, c.dim),
    }
    f.gap(side);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn start_button(win_key: bool) -> Act {
    if win_key {
        Act::Toggle(What::Start)
    } else {
        Act::WindowsStart
    }
}

/// The mark, first among the apps, or in a widget that it is joined with.
fn start(f: &mut Flow, st: &State, ctx: Ctx) {
    let (icon, slot) = (st.cfg.bar.icon_size, slot(st));
    f.add(slot, |ui, r| {
        let a = r.center(slot - 4.0, LIT);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon).offset(0.0, -1.0), draw: Drawn::Mark, badge: None, magnify: true });
        let (lit, round) = icon_tile(st, r);
        let s = ui.spot(a, tr("Start"), round, start_button(st.cfg.general.win_key));
        (s.ground, s.bare) = (Some(lit), true);
        s.alt = Act::Open(What::Menu(Menu::Tools));
        s.pic = Some(START.into());
        // On its own it stands next to something else that can be opened.
        s.tip = st.start_apart(ctx.monitor).then(|| tr("Start").into());
    });
}
fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let (icon, slot) = (st.cfg.bar.icon_size, slot(st));
    let tasks = st.tasks_on(ctx.monitor);
    let apart = st.start_apart(ctx.monitor);
    if apart && tasks.is_empty() {
        return;
    }
    f.gap(ends(st));
    if !apart {
        start(f, st, ctx);
    }
    let n = tasks.len().min(ctx.apps);
    let own = st.tasks_on(st.main);
    for t in &tasks[..n] {
        f.add(slot, |ui, r| {
            let name = st.app_name(&t.id);
            let (lit, round) = icon_tile(st, r);
            let s = ui.spot(r.center(slot - 4.0, LIT), &app_said(st, t), round, Act::App(t.id.clone()));
            (s.ground, s.bare) = (Some(lit), true);
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            // The key of the first ten, as Win+V stands with the clipboard. They are counted along the main screen.
            let key = own.iter().position(|o| o.id == t.id).filter(|n| *n < 10 && st.cfg.general.win_key).map(|n| format!("  Win+{}", (n + 1) % 10));
            s.tip = st.cfg.bar.labels.then(|| name.clone() + &key.unwrap_or_default());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match ui.st.icon(key) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name),
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, badge: st.badge(t), magnify: true });
            if !t.windows.is_empty() {
                ui.out.sprites.push(dot(st, &c, t, r.cx(), r.bottom() - 6.0));
            }
        });
    }
    if n < tasks.len() {
        f.add(slot, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            let (lit, round) = icon_tile(st, r);
            ui.spot(r.center(slot - 4.0, LIT), tr("More apps"), round, Act::Toggle(What::Widget(Island::Apps))).ground = Some(lit);
        });
    }
    f.gap(ends(st));
}

/// What an app is called, how many windows it has and how far it is, for those who cannot see it.
pub fn app_said(st: &State, t: &Task) -> String {
    let mut all = vec![st.app_name(&t.id)];
    if !t.windows.is_empty() {
        all.push(plural(t.windows.len() as u64, "window", "windows"));
    }
    all.extend(st.load(t).map(crate::progress::said));
    all.join(", ")
}
/// What lies under the icon of an app that is open. `x`: its middle; `y`: where it begins.
pub fn dot(st: &State, c: &Palette, t: &Task, x: f32, y: f32) -> Sprite {
    let (on, load) = (t.windows.contains(&st.active), st.load(t));
    let w = match load {
        Some(_) => crate::progress::width(st),
        None if on => 16.0,
        None if t.windows.len() > 1 => 9.0,
        None => 4.0,
    };
    let col = if st.alert(t) {
        c.warn
    } else if on {
        c.accent
    } else {
        c.faint
    };
    Sprite { key: format!("dot:{}", t.id), r: rect(x - w / 2.0, y, w, 3.4), draw: Drawn::Dot(col, load), badge: None, magnify: false }
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover: `None` without a cover, and nothing in it if the cover is grey.
pub(super) fn cover_color(st: &State) -> Option<Option<Color>> {
    st.cover.as_ref().map(|c| c.2).or(st.song_cover.as_ref().map(|c| c.1)).filter(|_| st.cfg.look.album_colour)
}
/// The same, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    cover_color(st).flatten().unwrap_or(st.pal.accent)
}
/// That colour for a thin line, which has to stand out on dark and on light ground. A black, white or grey cover has a
/// line without any colour.
pub fn line_color(st: &State) -> Color {
    let c = match cover_color(st) {
        Some(None) => return st.pal.text.alpha(st.pal.text.a * 0.72),
        Some(Some(c)) => c,
        None => st.pal.accent,
    };
    smooth_core::color::against(c, st.pal.solid.alpha(1.0), 3.0)
}

/// Around the title of a song: the cover before it, the wave after it.
const MEDIA: f32 = 104.0;

/// The cover and the wave, and nothing else.
const MEDIA_SMALL: f32 = 88.0;
/// The room for a line of the song. Most of them fit into it; longer ones are shown in two pieces, one after the other.
const VERSE: f32 = 236.0;
/// What was measured lately, the newest on the right. `v` from 0 to 1.
fn history(f: &mut Flow, v: &std::collections::VecDeque<f32>, n: usize, w: f32, col: Color) {
    f.add(w, |ui, r| {
        let mut h = vec![0.0; n.saturating_sub(v.len())];
        h.extend(v.iter().skip(v.len().saturating_sub(n)));
        ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h, 1.6, col, true);
    });
}

/// Does this screen show the music with its two zones?
pub fn is_wide(st: &State, ctx: Ctx) -> bool {
    st.track.is_some() && ctx.width(Island::Music) == Width::Wide
}
pub fn tray_of(st: &State) -> Tray {
    match st.up_next.len() {
        0 => Tray::Shut,
        1 if st.lists => Tray::One,
        n => Tray::Slots(n),
    }
}
/// What the player lets others do.
fn can(st: &State) -> Can {
    let film = st.film();
    st.track.as_ref().map_or(Can { film, ..Can::default() }, |t| Can { previous: t.can_prev, next: t.can_next, seek: t.can_seek && t.duration > 0.0, repeat: t.repeat.is_some(), film })
}
/// Where everything is in the wide music, `h` high, as it is now.
pub fn wide_now(st: &State, h: f32) -> Wide {
    wide(h, tray_of(st), can(st), st.track.as_ref().is_some_and(|t| !t.others.is_empty()))
}
/// Another player that is there too. A click shows it here; both go on as they are.
fn other(ui: &mut Ui, st: &State, t: &smooth_platform::media::Track, p: &Wide) {
    let (Some(r), Some(o)) = (p.other, t.others.first()) else { return };
    let app = st.player_icon(&o.app, &o.title);
    let name = st.player_name(&o.app, &o.title);
    let draw = Drawn::Other(st.icon(&app), name.clone());
    ui.out.sprites.push(Sprite { key: format!("other:{}", o.app), r: r.center(16.0, 16.0), draw, badge: None, magnify: false });
    let s = ui.spot(r, &format!("{name} · {}", o.title), 14.0, Act::Media(smooth_platform::media::Cmd::Choose(o.key)));
    (s.tip, s.detail, s.zone) = (Some(s.label.clone()), tr("Show this player").into(), Zone::Other);
    s.alt = Act::Open(What::Menu(Menu::Bar(Some(Island::Music))));
}
/// Who it is by, and that it is a stream if it is one.
fn sub(t: &smooth_platform::media::Track) -> String {
    match (t.live, t.artist.is_empty()) {
        (false, _) => t.artist.clone(),
        (true, true) => tr("Live").into(),
        (true, false) => format!("{} · {}", tr("Live"), t.artist),
    }
}
/// The line under it. Without a length it is whole and quiet.
fn line_of(t: &smooth_platform::media::Track, r: Rect, y: f32, fill: Color, track: Color, still: bool) -> Line {
    if t.duration > 0.0 {
        Line { r, y, value: progress(t), fill, track, still }
    } else {
        Line { r, y, value: 1.0, fill: fill.alpha(fill.a * 0.3), track, still: true }
    }
}
fn song_key(st: &State) -> String {
    format!("song:{}", st.train.now())
}
/// The cover of the song. It keeps its name from when it still was one of the next ones. Without a cover it is the app.
fn song_cover(ui: &mut Ui, st: &State, t: &smooth_platform::media::Track, r: Rect) {
    let own = st.cover.as_ref().map(|c| c.1.clone()).or(st.song_cover.as_ref().map(|c| c.0.clone()));
    let app = st.player_icon(&t.app, &t.title);
    let (pic, round) = match own {
        Some(b) => (Some(b), super::home::cover_round(&t.app, 8.0)),
        None => (st.icon(&app), 0.0),
    };
    if pic.is_none() {
        return ui.picture(&IconRef::App(app), r);
    }
    let draw = Drawn::Cover(Cover { pic, letter: String::new(), round, place: 0, ring: false, mark: None });
    ui.out.sprites.push(Sprite { key: song_key(st), r: r.inset(-RING, -RING), draw, badge: None, magnify: false });
}
/// What could be played, on the right.
fn offers(ui: &mut Ui, st: &State, p: &Wide) {
    let (Some(first), Some(last)) = (p.slots.first(), p.slots.last()) else { return };
    let c = ui.c;
    // Whatever is not on a cover does nothing at all.
    let s = ui.spot(p.right, "", 0.0, Act::None);
    (s.glow, s.zone, s.alt) = (None, Zone::Offers, Act::Open(What::Menu(Menu::Bar(Some(Island::Music)))));
    ui.out.sprites.push(Sprite { key: "places".into(), r: rect(first.x, first.y, last.right() - first.x, first.h).inset(-1.0, -1.0), draw: Drawn::Places(p.slots.len()), badge: None, magnify: false });
    let (going, monitor) = (st.bar_songs().on_its_way().is_some(), ui.ctx.monitor);
    for (i, (n, r)) in st.up_next.iter().zip(&p.slots).enumerate() {
        let Some(n) = n else { continue };
        let letter = if n.gone { g::HIDE } else { n.title.chars().next().unwrap_or(' ') }.to_uppercase().collect();
        let pic = n.cover.clone().filter(|_| !n.gone);
        let draw = Drawn::Cover(Cover { pic, letter, round: ART, place: i + 1, ring: n.going, mark: n.plays.then(|| line_color(st)) });
        ui.out.sprites.push(Sprite { key: n.key.clone(), r: r.inset(-RING, -RING), draw, badge: None, magnify: false });
        let mut place = *r;
        if let Some(q) = p.name {
            place.w = q.right() - r.x;
            let col = if n.gone { c.faint } else { c.text };
            ui.out.sprites.push(Sprite { key: format!("name:{}:{}", n.key, n.title), r: q, draw: Drawn::Name(n.title.clone(), col), badge: None, magnify: false });
        }
        let name = if n.artist.is_empty() { n.title.clone() } else { format!("{} – {}", n.title, n.artist) };
        let ask = if st.lists { Ask::Play { context: n.uri.clone(), from: None } } else { Ask::Jump(n.uri.clone(), i) };
        let s = ui.spot(place, &name, 4.0, Act::Song(ask));
        (s.glow, s.off, s.zone, s.over, s.pic) = (None, going || st.stale, Zone::Offers, Some(Over::Offer(monitor, i)), Some(n.key.clone()));
        s.detail = match n {
            Next { going: true, .. } => tr("On its way"),
            Next { gone: true, .. } => tr("Not there any more"),
            Next { plays: true, .. } => tr("Now playing"),
            _ if st.lists => tr("Pinned playlist"),
            _ => tr("Up next"),
        }
        .into();
        s.alt = Act::Open(What::Menu(Menu::Offer(n.uri.clone(), n.title.clone())));
        if st.stale {
            s.act = Act::None;
        }
    }
}
/// The one of them that is pointed at.
fn pointed(st: &State, monitor: isize) -> Option<(usize, &Next)> {
    match st.over {
        Some(Over::Offer(m, i)) if m == monitor && !st.stale && !st.arranges(monitor) => st.up_next.get(i)?.as_ref().map(|n| (i, n)),
        _ => None,
    }
}
/// What the music in the bar says.
#[derive(Default)]
struct Words {
    all: Vec<Word>,
    /// The title, if it is too long for its place.
    marquee: Option<(Rect, String, TextStyle)>,
    /// When there is something else to say, as the song goes.
    until: Option<f64>,
}
fn broad(sh: &Shared, s: &str, k: &TextStyle) -> f32 {
    sh.measure(s, k.size, k.weight, None).0.ceil() + 2.0
}
/// The words of the song that are sung right now, for a widget so large, with whatever stands beside them. Not if they are
/// somewhere else or there are none.
#[allow(clippy::type_complexity)]
pub fn sung(st: &State, sh: &Shared, ctx: Ctx, w: f32, h: f32) -> Option<(Vec<Word>, Option<f64>)> {
    let t = st.track.as_ref().filter(|_| st.sings(ctx) && !st.arranges(ctx.monitor))?;
    let said = match ctx.width(Island::Music) {
        Width::Wide => wide_words(st, sh, ctx.monitor, t, &wide_now(st, h), true),
        _ => normal_words(st, sh, t, rect(0.0, 0.0, w, h), true),
    };
    Some((said.all, said.until))
}
/// Whether a title so wide goes by in so much room. One without an end does not: all of it would have to be painted beforehand, on
/// a picture larger than there can be, and it would take minutes to go by.
fn passes(st: &State, title: f32, room: f32) -> bool {
    const MOST: f32 = 1500.0;
    title > room && title < MOST && st.cfg.look.marquee && st.look.animations
}
/// The title above who it is by, or above what is sung.
fn normal_words(st: &State, sh: &Shared, t: &smooth_platform::media::Track, r: Rect, sings: bool) -> Words {
    let c = &st.pal;
    let up = (PILL_H - r.h) / 2.0;
    let further = shift(st.film());
    let text = rect(48.0 + further, 0.0, r.w - MEDIA - further, r.h);
    let (big, small) = (Ui::style(13.0, 600, c.text, Align::Left), Ui::style(11.5, 400, c.dim, Align::Left));
    let line = Ui::style(12.0, 500, c.text.alpha(c.text.a * 0.88), Align::Left);
    // No longer than they are: what stays the same is not touched because the widget gets wider.
    let word = |text: &str, q: Rect, style: TextStyle, verse| {
        let q = rect(q.x, q.y, q.w.min(broad(sh, text, &style)), q.h);
        Word { text: text.into(), r: q, style, clear: r.w - 42.0 - q.right(), verse }
    };
    let said = st.lyrics.said(text.w, &|s| broad(sh, s, &line)).filter(|_| sings);
    let by = sub(t);
    let below = rect(text.x, 23.0 - up, text.w, 16.0);
    let title = if by.is_empty() && said.is_none() { text } else { rect(text.x, 6.0 - up, text.w, 18.0) };
    let mut v = Words::default();
    if passes(st, sh.measure(&t.title, big.size, big.weight, None).0, text.w) {
        v.marquee = Some((title, t.title.clone(), big));
    } else {
        v.all.push(word(&t.title, title, big, None));
    }
    match said {
        Some(s) => {
            v.all.push(word(&s.text, below, line, Some(s.id)));
            v.until = s.until;
        }
        None if !by.is_empty() => v.all.push(word(&by, below, small, None)),
        None => {}
    }
    v
}
/// The words of the wide widget on their one line: the song, or what a click would play, next to where it lies.
fn wide_words(st: &State, sh: &Shared, monitor: isize, t: &smooth_platform::media::Track, p: &Wide, sings: bool) -> Words {
    let c = &st.pal;
    let (big, small) = (Ui::style(13.0, 600, c.text, Align::Left), Ui::style(12.0, 400, c.dim, Align::Left));
    let wide = |s: &str, k: &TextStyle| if s.is_empty() { 0.0 } else { broad(sh, s, k) };
    const GAP: f32 = 7.0;
    let row = p.words;
    if let Some((_, n)) = pointed(st, monitor) {
        // The wave gives way, so there is room up to the end of the timeline. The sign and the title begin where the title of
        // the song does, and the artist ends where the timeline ends: from one cover to the next only what is different changes.
        let row = rect(row.x, row.y, p.wave.right() - row.x, row.h);
        let (glyph, title, sub) = if p.name.is_some() {
            // Its name stands beside it already, so this says what a click does.
            match n {
                Next { going: true, .. } => (false, tr("On its way"), ""),
                Next { gone: true, .. } => (false, tr("Not there any more"), ""),
                Next { plays: true, .. } if t.playing => (false, tr("Now playing"), ""),
                _ => (true, tr("Play the playlist"), ""),
            }
        } else {
            (!n.gone, n.title.as_str(), if n.gone { tr("not there any more") } else { &n.artist })
        };
        let before = if glyph || p.name.is_none() { 18.0 } else { 0.0 };
        let sub_w = wide(sub, &small).min(row.w * 0.4);
        let room = row.w - before - if sub_w > 0.0 { sub_w + GAP } else { 0.0 };
        let word = |text: &str, r: Rect, style| Word { text: text.into(), r, style, clear: p.wave.x - r.right(), verse: None };
        let mut v = vec![word(title, rect(row.x + before, row.y, wide(title, &big).min(room), row.h), big)];
        if glyph {
            v.push(word(g::PLAY.encode_utf8(&mut [0; 4]), rect(row.x, row.y + 1.0, 12.0, row.h), TextStyle { size: 9.5, color: c.dim, ..small }));
        }
        if sub_w > 0.0 {
            v.push(word(sub, rect(row.right() - sub_w, row.y + 0.5, sub_w, row.h), small));
        }
        return Words { all: v, ..Default::default() };
    }
    let after = |r: Rect| p.wave.x - r.right();
    if sings {
        // Two rows would be too close to the timeline, so a long line comes in pieces, where the title is.
        if let Some(s) = st.lyrics.said(row.w, &|s| broad(sh, s, &big)) {
            let r = rect(row.x, row.y, broad(sh, &s.text, &big).min(row.w), row.h);
            return Words { all: vec![Word { text: s.text, r, style: big, clear: after(r), verse: Some(s.id) }], until: s.until, marquee: None };
        }
    }
    let by = sub(t);
    let (title, artist) = (wide(&t.title, &big), wide(&by, &small));
    let gap = if artist > 0.0 { GAP } else { 0.0 };
    let (room, sub) = controls::share(title, artist, row.w - gap);
    let r = rect(row.x, row.y, room, row.h);
    let (mut v, mut marquee) = (vec![], None);
    if passes(st, title, room) {
        marquee = Some((r, t.title.clone(), big));
    } else {
        v.push(Word { text: t.title.clone(), r, style: big, clear: after(r), verse: None });
    }
    if sub > 0.0 {
        let q = rect(r.right() + GAP, row.y + 0.5, sub, row.h);
        v.push(Word { text: by, r: q, style: small, clear: after(q), verse: None });
    }
    Words { all: v, marquee, until: None }
}
/// The music in two zones: on the left what plays, on the right what could be played. See `core/controls.rs`.
fn media_wide(ui: &mut Ui, st: &State, t: &smooth_platform::media::Track, h: f32) {
    let c = ui.c;
    let p = wide_now(st, h);
    let on = st.controls_on(ui.ctx.monitor).is_some();
    let arranging = st.arranges(ui.ctx.monitor);
    song_cover(ui, st, t, p.cover);
    offers(ui, st, &p);
    other(ui, st, t, &p);
    let said = wide_words(st, ui.p.shared(), ui.ctx.monitor, t, &p, st.sings(ui.ctx) && !arranging);
    ui.out.marquee = said.marquee;
    let words = said.all;
    let about = pointed(st, ui.ctx.monitor);
    let aside = about.is_some();
    ui.out.lift = about.filter(|_| st.bar_songs().on_its_way().is_none()).map(|(_, n)| n.key.clone());
    let about = about.map(|(i, _)| i);
    let tint = line_color(st);
    ui.out.wave = Some((p.wave, if aside { tint.alpha(0.0) } else { tint }));
    // It steps back while the words are about something else, and while nothing plays.
    let k = if aside {
        0.35
    } else if t.playing {
        1.0
    } else {
        0.6
    };
    ui.out.timeline = Some(line_of(t, p.line, p.line.cy(), tint.alpha(tint.a * k), c.track, aside || !t.playing));
    if arranging {
        words.iter().for_each(|w| ui.p.words(&w.text, w.r, w.style));
        return;
    }
    let looks: Vec<_> = p.keys.iter().map(|(r, role)| (*r, press_of(st, t, tint, *role))).collect();
    let keys = looks.iter().map(|(r, k)| k.key(*r)).collect();
    if on {
        for r in p.guard {
            let s = ui.spot(r, "", 0.0, Act::None);
            (s.glow, s.zone) = (None, Zone::Playing);
        }
        press_keys(ui, &p.keys, &looks);
        ui.out.spots.iter_mut().filter(|s| matches!(s.act, Act::Media(_)) && s.zone == Zone::Whole).for_each(|s| s.glow = None);
        if t.can_seek && t.duration > 0.0 {
            seek(ui, p.grip, progress(t));
        }
        ui.out.spots.iter_mut().filter(|s| s.zone == Zone::Whole && matches!(s.act, Act::Media(_) | Act::Slide(_))).for_each(|s| s.zone = Zone::Playing);
    }
    ui.out.morph = Some(Morph { on, words, about, keys, line: None, aside: Some(p.aside) });
}

/// A button of the player.
struct Press {
    name: &'static str,
    glyph: char,
    size: f32,
    color: Color,
    label: &'static str,
    cmd: smooth_platform::media::Cmd,
}
impl Press {
    fn key(&self, r: Rect) -> Key {
        Key { name: self.name, r, glyph: self.glyph, size: self.size, color: self.color }
    }
}
/// How songs repeat, as a sign and in words.
pub fn repeat(how: Option<smooth_platform::media::Repeat>) -> (char, &'static str) {
    use smooth_platform::media::Repeat;
    match how {
        None => (g::REPEAT, tr("Repeat")),
        Some(Repeat::Off) => (g::REPEAT, tr("Repeat: off")),
        Some(Repeat::All) => (g::REPEAT, tr("Repeat: all")),
        Some(Repeat::One) => (g::REPEAT_ONE, tr("Repeat: this one")),
    }
}
fn press_of(st: &State, t: &smooth_platform::media::Track, tint: Color, role: controls::Role) -> Press {
    use controls::Role;
    use smooth_platform::media::{Cmd, Repeat};
    let c = &st.pal;
    let (glyph, how) = repeat(t.repeat);
    let looping = matches!(t.repeat, Some(Repeat::All | Repeat::One));
    let key = |name, glyph, size, color, label, cmd| Press { name, glyph, size, color, label, cmd };
    let (play, says) = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
    match role {
        Role::Previous => key("prev", g::PREV, 14.0, c.text, tr("Previous"), Cmd::Prev),
        Role::Back => key("back", g::BACK10, 12.5, c.text, tr("10 seconds back"), Cmd::Skip(-10.0)),
        Role::Play => key("play", play, 17.0, c.text, says, Cmd::Toggle),
        Role::Ahead => key("ahead", g::AHEAD10, 12.5, c.text, tr("10 seconds on"), Cmd::Skip(10.0)),
        Role::Next => key("next", g::NEXT, 14.0, c.text, tr("Next"), Cmd::Next),
        Role::Repeat => key("repeat", glyph, 14.0, if looping { tint } else { c.dim }, how, Cmd::Repeat),
    }
}
/// They answer a little around themselves too; what lights up and has the keyboard is as large as ever.
fn press_keys(ui: &mut Ui, at: &[(Rect, controls::Role)], keys: &[(Rect, Press)]) {
    for (reach, (r, k)) in controls::reach(at).into_iter().zip(keys) {
        let s = ui.spot(reach, k.label, soft(r.h), Act::Media(k.cmd.clone()));
        (s.ground, s.pic) = (Some(*r), Some(k.name.into()));
    }
}
fn seek(ui: &mut Ui, r: Rect, value: f32) {
    let s = ui.spot(r, tr("Position"), 0.0, Act::Slide(Slide::Seek));
    (s.role, s.glow, s.value) = (Role::Slider, None, value);
}

/// The music, or its controls while the pointer rests on it.
fn media(ui: &mut Ui, st: &State, t: &smooth_platform::media::Track, r: Rect) {
    let c = ui.c;
    let on = st.controls_on(ui.ctx.monitor).is_some();
    let width = ui.ctx.width(Island::Music);
    if width == Width::Wide {
        return media_wide(ui, st, t, r.h);
    }
    song_cover(ui, st, t, controls::cover(r.h, st.film()));
    // In the smallest size the cover says it.
    let said = if width == Width::Compact { Words::default() } else { normal_words(st, ui.p.shared(), t, r, st.sings(ui.ctx) && !st.arranges(ui.ctx.monitor)) };
    ui.out.marquee = said.marquee;
    let words = said.all;
    let tint = music_color(st);
    ui.out.wave = Some((rect(r.w - 42.0, 0.0, 26.0, r.h).center(26.0, 20.0), tint));

    if st.arranges(ui.ctx.monitor) {
        // Nothing turns into anything now.
        words.iter().for_each(|w| ui.p.text(&w.text, w.r, w.style));
        return;
    }
    let at = controls::places(r.w, r.h, can(st));
    let looks: Vec<_> = at.keys.iter().map(|(r, role)| (*r, press_of(st, t, tint, *role))).collect();
    let line = line_of(t, at.line, at.mid, tint, c.track, false);
    if on {
        // Under the buttons: whoever just misses one does not want a panel.
        ui.spot(at.area, "", 0.0, Act::None).glow = None;
        press_keys(ui, &at.keys, &looks);
        if t.can_seek && t.duration > 0.0 {
            seek(ui, at.line, line.value);
        }
    }
    ui.out.morph = Some(Morph { on, words, about: None, keys: looks.iter().map(|(r, k)| k.key(*r)).collect(), line: Some(line), aside: None });
}
/// How far the song is, from 0 to 1.
pub fn progress(t: &smooth_platform::media::Track) -> f32 {
    if t.duration > 0.0 {
        (t.now() / t.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// What plays. Without a player the playlists that are pinned here, and without those nothing at all.
fn music(f: &mut Flow, st: &State, ctx: Ctx) {
    if let Some(g) = st.guest_on(ctx.monitor) {
        return super::resume::guest(f, st, ctx, g);
    }
    let Some(t) = &st.track else {
        if st.only_pins() {
            let p = controls::pins(f.h, st.up_next.len());
            f.add(p.w, |ui, _| offers(ui, st, &p));
        } else if st.arranges(ctx.monitor) {
            // Somewhere to take hold of it.
            f.gap(18.0);
            f.icon(g::MUSIC, 15.0, f.c.dim);
            f.gap(8.0);
            f.text(tr("Music"), 13.0, 600, f.c.dim);
            f.gap(18.0);
        } else if st.puts_on() {
            f.gap(AIR);
            match st.source() {
                // Nobody knows yet who it will be.
                None if st.cfg.music.source.is_empty() => f.icon(g::MUSIC, 15.0, f.c.dim),
                from => {
                    let icon = IconRef::App(from.unwrap_or_else(|| crate::icons::TUBE.into()));
                    f.add(18.0, |ui, r| ui.picture(&icon, r.center(18.0, 18.0)));
                }
            }
            if ctx.width(Island::Music) != Width::Compact {
                f.gap(9.0);
                f.text(tr("Put on some music"), 13.0, 400, f.c.dim);
            }
            f.gap(AIR);
        }
        return;
    };
    // Wide enough for the controls from the start, so nothing has to make room for them.
    let (least, further) = (controls::LEAST - MEDIA, shift(st.film()));
    let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(f.sh.measure(&sub(t), 11.5, 400, None).0).ceil() + 2.0;
    let w = match (st.controls_on(ctx.monitor), ctx.width(Island::Music)) {
        (_, Width::Wide) => wide_now(st, f.h).w,
        (Some(k), _) => k.w.max(controls::LEAST + further),
        (_, Width::Compact) => MEDIA_SMALL + further,
        // With the words of the songs in it, it is always as wide, or it would move its neighbours with every song.
        (_, Width::Normal) if st.sings_in_bar() => MEDIA + further + VERSE,
        (_, Width::Normal) => MEDIA + further + w.clamp(least, 210.0),
    };
    f.add(w, |ui, r| media(ui, st, t, r));
}

/// A part of a widget with a click of its own.
struct Chunk {
    of: Island,
    key: &'static str,
    label: String,
    detail: String,
    act: Act,
}
fn chunk(f: &mut Flow, k: Chunk, draw: &dyn Fn(&mut Flow)) {
    let r = f.part(k.key, true, &|f| {
        f.gap(PAD);
        draw(f);
        f.gap(PAD);
    });
    if let Some(ui) = &mut f.ui {
        let s = ui.spot(tile(r.x, r.w, f.h), &k.label, lit_round(ui.st), k.act);
        s.alt = Act::Open(What::Menu(Menu::Bar(Some(k.of))));
        s.detail = k.detail;
    }
}
/// How loud it is, beside its icon for a moment, on every key and turn of the wheel.
fn loud(f: &mut Flow) {
    f.gap(SIGNS);
    // It is no part of the picture: what fills it moves on its own (`level.rs`).
    f.add(super::level::BESIDE, super::level::beside);
}
/// The weather, and the network, the sound and the battery, which open the quick settings.
fn system(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let (small, wide) = (ctx.width(Island::System) == Width::Compact, ctx.width(Island::System) == Width::Wide);
    f.gap(EDGE);
    if let Some(w) = st.weather.as_ref().filter(|_| !small) {
        let k = Chunk { of: Island::System, key: "weather", label: tr("Weather").into(), detail: degrees(st, w.temp), act: Act::Toggle(What::Weather) };
        chunk(f, k, &|f| {
            f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
            f.gap(5.0);
            f.text(&degrees(st, w.temp), 13.0, 600, c.text);
            if let Some(d) = w.days.first().filter(|_| wide) {
                f.gap(6.0);
                f.text(&format!("{} / {}", degrees(st, d.1), degrees(st, d.2)), 12.5, 400, c.dim);
            }
        });
        f.gap(NEXT);
    }
    let now = detail(st, Island::System);
    let shown = st.volume_shown();
    let k = Chunk { of: Island::System, key: "quick", label: tr("Control centre").into(), detail: now, act: Act::Toggle(What::Quick(Quick::Main)) };
    chunk(f, k, &|f| {
        if !st.in_use.microphone.is_empty() {
            f.sign(g::MIC, c.warn);
            f.gap(SIGNS);
        }
        if !st.in_use.camera.is_empty() {
            f.sign(g::CAMERA, c.good);
            f.gap(SIGNS);
        }
        if st.awake.is_some() {
            f.part("awake", true, &|f| f.sign(g::CUP, c.dim));
            f.gap(SIGNS);
        }
        f.part("net", true, &|f| f.net(st));
        if small && !shown {
            return;
        }
        f.gap(SIGNS);
        f.volume();
        if shown {
            loud(f);
        } else if wide {
            f.gap(5.0);
            f.loud(st, 12.5, 400, c.dim);
        }
        if let Some(b) = st.battery.as_ref().filter(|_| !small) {
            f.gap(SIGNS);
            f.part("battery", true, &|f| {
                f.sign(battery_glyph(b), if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                f.gap(5.0);
                f.sized(&smooth_core::i18n::percent(b.percent), &percent(0.88), 12.5, 400, c.dim);
            });
        }
    });
    f.gap(EDGE);
}

/// What goes on, and the clock, which opens the centre. Beside Start what is waiting stands next to the mark, and the time
/// after it, so that the mark and the time are the two ends of one thing.
fn status(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let (before, after) = st.beside_clock(ctx.monitor);
    f.gap(EDGE);
    let first = f.x;
    // From one tile to the next.
    let next = |f: &mut Flow| f.gap(if f.x > first { NEXT } else { 0.0 });
    // The time and the mark of Start are the two ends of one thing, and the bell is always beside the time.
    let early = after == Some(Island::Start) && before != Some(Island::Start);
    if early {
        time(f, st, ctx);
        if st.bell() {
            next(f);
            bell(f, st);
        }
    }
    if st.volume_shown() && !st.row_on(ctx.monitor).has(Island::System) {
        // Nobody else would say it.
        next(f);
        let k = Chunk { of: Island::Status, key: "quick", label: tr("Control centre").into(), detail: percent(st.sound.volume), act: Act::Toggle(What::Quick(Quick::Main)) };
        chunk(f, k, &|f| {
            f.volume();
            loud(f);
        });
    }
    if let Some(a) = st.awake.filter(|_| !st.row_on(ctx.monitor).has(Island::System)) {
        next(f);
        let k = Chunk { of: Island::Status, key: "awake", label: tr("Screen kept on").into(), detail: super::quick::awake_for(&a), act: Act::Toggle(What::Quick(Quick::Main)) };
        chunk(f, k, &|f| f.sign(g::CUP, c.dim));
    }
    let chips = shown(st, ctx);
    if let Some((at, title)) = st.coming().filter(|_| ctx.width(Island::Status) == Width::Wide && !chips.contains(&Thing::Event)) {
        let at = st.clock(minutes(at));
        next(f);
        let k = Chunk { of: Island::Status, key: "coming", label: title.clone(), detail: at.clone(), act: Act::Toggle(What::Home) };
        chunk(f, k, &|f| {
            f.icon(g::CALENDAR, 13.0, c.accent);
            f.gap(7.0);
            f.text(&at, 13.0, 600, c.text);
            f.gap(6.0);
            f.short(&title, 130.0, 12.5, 400, c.dim);
        });
    }
    let beside = !chips.is_empty();
    for t in chips {
        // In an island the first of them follows its round end.
        f.gap(if f.x > first {
            BESIDE
        } else if st.cfg.bar.dock() {
            BESIDE - EDGE
        } else {
            0.0
        });
        chip(f, st, ctx, t);
    }
    if !early {
        if beside {
            f.gap(BESIDE);
        } else {
            next(f);
        }
        if st.bell() {
            bell(f, st);
            next(f);
        }
        time(f, st, ctx);
    }
    if let Some(sign) = st.sign_on(ctx.monitor) {
        next(f);
        packet(f, st, sign);
    }
    f.gap(EDGE);
}
/// What the clock says to those who do not see it.
fn centre_spot(s: &mut Spot, st: &State) {
    let day = smooth_core::i18n::whole_date(Date::of(st.now));
    s.detail = format!("{day}, {}", st.clock(minutes(st.now)));
    s.alt = Act::Open(What::Menu(Menu::Bar(Some(Island::Status))));
    // The bar has room for the day, and at most the month.
    s.tip = Some(day);
}
/// The bell, which leads to the notifications. It says how many of them nobody has seen yet.
fn bell(f: &mut Flow, st: &State) {
    let (c, waiting, quiet) = (f.c, st.waiting(), st.quiet());
    let detail = if waiting > 0 { plural(waiting as u64, "new notification", "new notifications") } else { plural(st.notes.len() as u64, "notification", "notifications") };
    let k = Chunk { of: Island::Status, key: "bell", label: tr("Notifications").into(), detail, act: Act::Toggle(What::Notes) };
    chunk(f, k, &|f| {
        // Who does not want to be disturbed sees that something is there, and no more.
        f.icon(g::BELL, 14.0, if waiting > 0 && !quiet { c.text } else { c.dim });
        if waiting > 0 {
            f.gap(4.0);
            f.text(&centre::count(waiting), 12.5, 600, if quiet { c.dim } else { c.accent });
        }
    });
}
/// What there is about a new version, at the very end: a packet, or the block that was in it.
fn packet(f: &mut Flow, st: &State, sign: Sign) {
    let r = rect(f.x, 0.0, LIT, f.h);
    f.gap(LIT);
    let Some(ui) = &mut f.ui else { return };
    ui.out.sprites.push(Sprite { key: PACKET.into(), r: r.center(PACKED, PACKED), draw: Drawn::Packet(sign), badge: None, magnify: false });
    let (label, detail) = st.update.tells().unwrap_or_default();
    // What a click does has to stay the same words from the press to the release, whatever has arrived meanwhile.
    let name = if matches!(sign, Sign::Loading(_)) { tr("Cancel the update") } else { &label };
    let s = ui.spot(tile(r.x, r.w, f.h), name, lit_round(st), Act::Packet);
    (s.detail, s.alt, s.pic) = (if name == label { detail.clone() } else { label.clone() }, Act::Open(What::Menu(Menu::Packet)), Some(PACKET.into()));
    s.tip = Some(format!("{label}\n{detail}"));
}
/// The clock as a button.
fn time(f: &mut Flow, st: &State, ctx: Ctx) {
    let from = f.x;
    clock(f, st, ctx);
    let to = f.x;
    if let Some(ui) = &mut f.ui {
        centre_spot(ui.spot(tile(from, to - from, f.h), tr("Clock panel"), lit_round(st), Act::Toggle(What::Home)), st);
    }
}
fn clock(f: &mut Flow, st: &State, ctx: Ctx) {
    let (c, day, size) = (f.c, Date::of(st.now), ctx.width(Island::Status));
    let small = size == Width::Compact;
    let date = if size == Width::Wide { smooth_core::i18n::long_date(day) } else { format!("{} {}", weekday_short(day.weekday()), day.d) };
    let (now, longest) = (st.clock(minutes(st.now)), st.clock(20 * 60));
    // The round end of an island would come too close to two lines.
    let pad = PAD + if st.cfg.bar.dock() { 0.0 } else { 2.0 };
    f.gap(pad);
    let wide = |s: &str, size: f32, weight: u16| f.sh.measure(s, size, weight, None).0.ceil() + 1.0;
    let (from, mid) = (f.x, f.h / 2.0);
    // The time is the same in both forms and finds its place in the other. The date would have to pass it on the way.
    let stacked = st.stacked(ctx.monitor) && !small;
    let (at, on) = if stacked {
        // On the lines on which a song has its title and its artist.
        let w = wide(&now, 13.0, 600).max(wide(&longest, 13.0, 600)).max(wide(&date, 11.5, 400));
        f.gap(w);
        ((rect(from, mid - 17.0, w, 18.0), 13.0), Some((rect(from, mid, w, 16.0), 11.5)))
    } else {
        let before = if small { 0.0 } else { wide(&date, 13.0, 400) };
        let (x, w) = (from + if small { 0.0 } else { before + 7.0 }, wide(&now, CLOCK, 600).max(wide(&longest, CLOCK, 600)));
        f.gap(x + w - from);
        ((rect(x, mid - 9.0, w, 18.0), CLOCK), (!small).then(|| (rect(from, mid - 9.0, before, 18.0), 13.0)))
    };
    if let Some(ui) = &mut f.ui {
        for (key, s, (r, size), weight, col) in [on.map(|on| (if stacked { "below" } else { "date" }, &date, on, 400, c.dim)), Some(("now", &now, at, 600, c.text))].into_iter().flatten() {
            ui.part(key, r, |ui| {
                ui.live();
                ui.text(s, r, size, weight, col);
            });
        }
    }
    f.gap(pad);
}
/// What would stand beside the clock with all the room in the world. A code that the widget of the mail shows does not.
pub fn beside(st: &State, ctx: Ctx) -> Vec<Thing> {
    shown(st, Ctx { room: Room::Full, ..ctx })
}
/// What stands beside the clock here: on a full bar less than there is.
pub fn shown(st: &State, ctx: Ctx) -> Vec<Thing> {
    // What pops up would be in the way of whoever is arranging.
    if st.arranges(ctx.monitor) {
        return vec![];
    }
    let all: Vec<_> = st.things().into_iter().filter(|t| *t != Thing::Code || !ctx.code_by_mail(st)).collect();
    centre::chips(&all, st.on_chip, ctx.room)
}
/// What a chip is about, so that the bar knows another one when it sees it.
pub fn about(st: &State, t: Thing) -> String {
    let id = match t {
        Thing::Message => st.toast.as_ref().map_or(String::new(), |t| format!("{}{}", t.note.id, t.note.title)),
        Thing::Code => st.offer().map_or(String::new(), |c| c.way.as_ref().map_or(c.digits.clone(), |w| format!("{}{}", w.user, w.uid))),
        Thing::Event => st.near_event().map_or(String::new(), |e| e.1),
        _ => String::new(),
    };
    format!("{t:?}{id}")
}
/// What it says to somebody who does not see it, and what a click does.
pub fn says(st: &State, t: Thing) -> Option<(String, String, Act)> {
    Some(match t {
        Thing::Code if st.offer().is_some_and(|k| k.way.is_some()) => {
            let k = st.offer()?;
            let p = &k.way.as_ref()?.pass;
            (tr(p.deed.word()).into(), format!("{}, {} {}", k.from, tr("Leads to"), p.house()), Act::Follow)
        }
        Thing::Code if st.watched() => (tr("Copy").into(), tr("Login code").into(), Act::CopyCode),
        Thing::Code => {
            let k = st.code.as_ref()?;
            (format!("{}: {}", tr("Copy"), k.digits), tr("Code from {}").replace("{}", &k.from), Act::CopyCode)
        }
        Thing::Message => {
            let t = st.toast.as_ref()?;
            let act = match &t.to {
                To::Sender => Act::NoteOpen(t.note.id),
                To::Thread(id) => Act::Agent(id.clone()),
                To::Update => Act::Open(What::Update),
                To::Unmute => Act::Noting(crate::notes::Noting::Undo),
                To::List => Act::Open(What::Notes),
            };
            // A number says nothing that whoever looks on may not read.
            if t.to == To::List {
                (t.note.title.clone(), String::new(), act)
            } else if st.watched() {
                (tr("New message").into(), t.note.app.clone(), act)
            } else {
                (format!("{}: {}. {}", t.note.app, t.note.title, t.note.body), String::new(), act)
            }
        }
        Thing::Timer => {
            let t = st.timer.as_ref()?;
            let name = if t.focus { tr("Focus") } else { tr("Timer") };
            let left = countdown(t.left().as_secs_f32().ceil() as i64);
            (name.into(), if t.paused.is_some() { format!("{}, {left}", tr("Paused")) } else { left }, Act::Toggle(What::Timer))
        }
        Thing::Event => {
            let (at, title, link) = st.near_event()?;
            match link {
                Some(to) => (format!("{}: {title}", tr("Join")), until(st, at), Act::Url(to)),
                None => (title, until(st, at), Act::Toggle(What::Home)),
            }
        }
        Thing::Agents => match st.busy_agents()[..] {
            [a] => (a.title.clone(), doing(a.phase).into(), Act::Agent(a.id.clone())),
            ref all => ("T3 Code".into(), agents_say(all.len(), all.first()?.phase.waits()), st.t3().map_or(Act::Agent(all.first()?.id.clone()), |a| Act::App(a.id.clone()))),
        },
    })
}
fn agents_say(n: usize, waits: bool) -> String {
    let n = n as u64;
    if waits {
        plural(n, "agent waits for you", "agents wait for you")
    } else {
        plural(n, "agent at work", "agents at work")
    }
}
/// How long until something begins.
fn until(st: &State, at: i64) -> String {
    match centre::soon(at, st.now) {
        Some(min) if min > 0 => tr("in {}").replace("{}", &format!("{min} {}", tr("min"))),
        _ => tr("now").into(),
    }
}
/// One thing that goes on. It means something, so it has its ground at rest, too: the same tile as everything else.
fn chip(f: &mut Flow, st: &State, ctx: Ctx, t: Thing) {
    let Some((label, detail, act)) = says(st, t) else { return };
    let c = f.c;
    // First the shape under it, which is as wide as what is in it.
    let mut dry = Flow { ui: None, sh: f.sh, c, x: f.x, h: f.h };
    inside(&mut dry, st, ctx, t);
    let r = tile(f.x, dry.x - f.x, f.h);
    if let Some(ui) = &mut f.ui {
        ui.plate(("chip", t), r, lit_round(st), c.well);
        // Its place first: a button in it would lie on top.
        let s = ui.spot(r, &label, lit_round(st), act);
        s.detail = detail;
        let told = st.toast.as_ref().filter(|n| t == Thing::Message && n.to == To::Sender && !n.note.aumid.is_empty());
        s.alt = Act::Open(What::Menu(told.map_or(Menu::Bar(Some(Island::Status)), |t| Menu::Note(t.note.id))));
        s.tip = (t == Thing::Event).then(|| label.clone());
        s.chip = Some(t);
    }
    f.part(("in", t), false, &|f| inside(f, st, ctx, t));
}
/// The timer: how much is left, and what it is for. Under the pointer the words give way to the buttons, in the room they
/// leave: nothing gets wider. With little room it is the time that gives way, and the ring still says how far it is.
fn timer(f: &mut Flow, st: &State, ctx: Ctx) {
    let Some(t) = &st.timer else { return };
    let (c, still) = (f.c, t.paused.is_some());
    let on = st.on_timer == Some(ctx.monitor);
    let size = if ctx.room < Room::Full { Width::Compact } else { ctx.width(Island::Status) };
    let small = size == Width::Compact;
    const RING: f32 = 24.0;
    let from = f.x;
    f.gap(PAD);
    let ring = (f.x + RING / 2.0, f.h / 2.0, 11.0, 2.4);
    f.gap(RING + 9.0);
    // As wide at the end as at the beginning.
    let digits = f.sh.measure(&countdown(t.total), CLOCK, 600, None).0.ceil() + 1.0;
    let time = rect(f.x, 0.0, digits, f.h);
    // Beside each other, as far from the end of the tile as from above and below.
    let key = LIT - 2.0 * EDGE;
    let keys = 2.0 * key + EDGE;
    let name = if t.focus { tr("Focus") } else { tr("Timer") };
    let till = tr("until {}").replace("{}", &st.clock(minutes(t.till)));
    let mut words = vec![(if still { tr("Paused") } else { name }).to_string()];
    let wide = |s: &str| f.sh.measure(s, 12.5, 400, None).0.ceil() + 1.0;
    // It has the room of whatever may stand there.
    let mut room = wide(name).max(wide(tr("Paused")));
    if size == Width::Wide {
        room += 8.0 + wide(&tr("until {}").replace("{}", &st.clock(20 * 60))).max(wide(&till));
        words.extend((!still).then_some(till));
    }
    if small {
        f.x = from + (PAD + RING + 9.0 + digits + 10.0).max(PAD + RING + EDGE + keys + EDGE);
    } else {
        f.gap(digits + 10.0);
        let at = f.x;
        if !on {
            f.part(("words", still), false, &|f| {
                for (i, w) in words.iter().enumerate() {
                    f.gap(if i > 0 { 8.0 } else { 0.0 });
                    f.text(w, 12.5, 400, if i > 0 { c.faint } else { c.dim });
                }
            });
        }
        f.x = at + (room + 10.0).max(keys + EDGE);
    }
    let (to, h) = (f.x, f.h);
    let Some(ui) = &mut f.ui else { return };
    let top = (h - LIT) / 2.0;
    let of = ui.out.spots.len() - 1;
    Hand { ring, sign: 11.0, time: (!(small && on)).then_some((time, CLOCK)) }.show(ui);
    let pause = if still { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
    for (x, (glyph, label), act) in [(to - EDGE - keys, pause, Act::TimerPause), (to - EDGE - key, (g::STOP, tr("Stop")), Act::TimerStop)] {
        let at = ui.out.spots.len();
        let s = ui.spot(rect(x, top + EDGE, key, key), label, soft(key), act);
        (s.chip, s.tip) = (Some(Thing::Timer), Some(label.into()));
        s.alt = Act::Open(What::Menu(Menu::Bar(Some(Island::Status))));
        ui.out.reveals.push(Reveal { of, at, glyph, look: Look::Plain });
    }
}
fn inside(f: &mut Flow, st: &State, ctx: Ctx, t: Thing) {
    let (c, brief) = (f.c, ctx.room < Room::Full);
    // On both sides of words; a picture is as far from the end as from above and below.
    const SIDE: f32 = 10.0;
    match t {
        Thing::Code => {
            let Some(k) = st.offer() else { return };
            if let Some(w) = &k.way {
                return way(f, st, ctx, k, &w.pass);
            }
            f.gap(SIDE);
            f.icon(g::KEY, 12.0, c.dim);
            f.gap(7.0);
            f.text(&if st.watched() { "••• •••".into() } else { spaced(&k.digits) }, 13.5, 600, c.text);
            f.gap(8.0);
            f.part("copy", false, &|f| f.icon(if k.copied { g::CHECK } else { g::COPY }, 12.0, if k.copied { c.good } else { c.dim }));
            if k.by_itself {
                // Nobody has clicked, so a sign alone would leave them guessing.
                f.gap(5.0);
                f.part("copied", false, &|f| f.text(tr("Copied"), 12.5, 400, c.dim));
            }
            f.gap(SIDE);
        }
        Thing::Message => {
            let Some(Toast { note: n, to, .. }) = &st.toast else { return };
            let shy = st.watched() && *to != To::List;
            f.gap(PAD);
            f.add(20.0, |ui, r| {
                let r = r.center(20.0, 20.0);
                match smooth_core::color::Color::parse(&n.body) {
                    _ if shy && !n.aumid.is_empty() => ui.picture(&IconRef::App(st.sender(n)), r),
                    _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r),
                    Some(picked) => ui.p.fill(r, 7.0, picked),
                    None if n.app == smooth_core::NAME => crate::logo::icon(ui.p, r.center(16.0, 16.0)),
                    None => ui.p.icon(g::BELL, r, 13.0, c.dim),
                }
            });
            f.gap(8.0);
            let (name, body) = if shy { (tr("New message"), String::new()) } else { (if n.title.is_empty() { n.app.as_str() } else { &n.title }, n.body.replace('\n', " · ")) };
            // Without a text there is more room for the title.
            f.short(
                name,
                if body.is_empty() {
                    260.0
                } else if brief {
                    110.0
                } else {
                    150.0
                },
                12.5,
                600,
                c.text,
            );
            if !body.is_empty() && !brief {
                f.gap(6.0);
                let undo = st.toast.as_ref().is_some_and(|t| t.to == To::Unmute);
                f.short(&body, 200.0, 12.5, if undo { 600 } else { 400 }, if undo { c.accent } else { c.dim });
            }
            f.gap(SIDE);
        }
        Thing::Timer => timer(f, st, ctx),
        Thing::Event => {
            let Some((at, _, link)) = st.near_event() else { return };
            f.gap(SIDE);
            f.icon(if link.is_some() { g::VIDEO } else { g::CALENDAR }, 12.0, c.accent);
            f.gap(7.0);
            if link.is_some() {
                f.part("join", false, &|f| f.text(tr("Join"), 12.5, 600, c.text));
                f.gap(6.0);
            }
            if link.is_none() || !brief {
                f.text(&until(st, at), 12.5, if link.is_some() { 400 } else { 600 }, if link.is_some() { c.dim } else { c.text });
            }
            f.gap(SIDE);
        }
        Thing::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(PAD);
            f.add(18.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(18.0, 18.0)),
                None => ui.p.icon(g::CODE, r, 12.0, c.dim),
            });
            f.gap(7.0);
            let col = if waits { c.warn } else { c.text };
            match (brief, list.len()) {
                (true, n) => f.text(&n.to_string(), 12.5, 600, col),
                (_, 1) => f.short(&a.title, 160.0, 12.5, 600, col),
                (_, n) => f.text(&agents_say(n, waits), 12.5, 600, col),
            }
            f.gap(SIDE);
        }
    }
}

/// The one link a mail was sent for: who wrote, unless that stands beside it, what it does, and the house it leads to. That is said
/// by us and not by the mail, and never left out.
fn way(f: &mut Flow, st: &State, ctx: Ctx, k: &Code, p: &Pass) {
    let (c, apart) = (f.c, ctx.code_by_mail(st));
    let small = ctx.width(Island::Mail) == Width::Compact;
    // The widget of the mail is measured before it is known how much room there is beside the clock, so only its own width counts.
    let brief = if apart { small } else { ctx.room < Room::Full };
    f.gap(10.0);
    f.icon(g::LINK, 12.0, c.dim);
    f.gap(7.0);
    if small || !apart {
        f.short(&k.from, if brief { 80.0 } else { 120.0 }, 12.5, 400, c.text);
        f.gap(8.0);
    }
    f.text(tr(p.deed.word()), 13.0, 600, c.text);
    f.gap(7.0);
    f.text(&p.short(if brief { 18 } else { 26 }), 12.5, 400, c.dim);
    f.gap(8.0);
    f.part("copy", false, &|f| f.icon(if k.copied { g::CHECK } else { g::WINDOW }, 12.0, if k.copied { c.good } else { c.dim }));
    f.gap(10.0);
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = ui.st.code.as_ref().filter(|k| k.way.is_none()) else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&tr("Code from {}").replace("{}", &k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn start_button_follows_the_windows_key() {
        use super::{start_button, Act, What};
        assert!(matches!(start_button(true), Act::Toggle(What::Start)));
        assert!(matches!(start_button(false), Act::WindowsStart));
    }
    #[test]
    fn show_desktop_is_a_button_without_a_panel() {
        use super::*;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let st = State::new(Default::default(), look);
        assert!(matches!(whole(&st, Island::ShowDesktop), Some((_, Act::ShowDesktop))));
    }

    /// What can be clicked in the widget of Discord, and how wide it is.
    fn of_discord(st: &crate::state::State, width: super::Width) -> (Vec<super::Spot>, f32) {
        use super::*;
        let gfx = smooth_compose::Gfx::new().unwrap();
        let mut ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Room::Full, lines: 0, runs: 0, mail: true, night: false };
        ctx.widths[Island::Discord as usize] = width;
        let (w, h) = size(st, &gfx.shared, ctx, Island::Discord);
        let mut out = Out::default();
        if w > 0.0 {
            gfx.rehearse(w, h, 1.0, rect(0.0, 0.0, w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                draw(&mut ui, Island::Discord);
                out = ui.done();
            })
            .unwrap();
        }
        (out.spots, w)
    }
    #[test]
    fn a_call_has_its_switches_and_no_call_has_no_room() {
        use super::*;
        crate::reel::on_stage();
        let mut st = crate::render::demo(true, None, None);
        for dock in [true, false] {
            st.cfg.bar.style = if dock { smooth_core::config::BarStyle::Dock } else { smooth_core::config::BarStyle::Islands };
            (st.call, st.cfg.bar.discord_stays) = (None, false);
            assert_eq!(of_discord(&st, Width::Wide).1, 0.0);
            // While the bar is arranged there is something to take hold of.
            st.arranging = Some(1);
            assert!(of_discord(&st, Width::Wide).1 > 150.0);
            st.arranging = None;
            st.cfg.bar.discord_stays = true;
            let (spots, mark) = of_discord(&st, Width::Wide);
            assert!(spots.len() == 1 && mark < 44.0, "only the mark: {mark}");

            let acts = |st: &State, w| -> Vec<Act> { of_discord(st, w).0.into_iter().map(|s| s.act).collect() };
            crate::render::call(&mut st, "muted", 5);
            assert!(matches!(acts(&st, Width::Wide)[1..], [Act::Discord(501, Switch::Mute, false), Act::Discord(501, Switch::Deafen, true), Act::HangUp(501)]));
            assert!(matches!(acts(&st, Width::Normal)[1..], [Act::Discord(501, Switch::Mute, false), Act::Discord(501, Switch::Deafen, true)]));
            assert!(matches!(acts(&st, Width::Compact)[1..], [Act::Discord(501, Switch::Mute, false)]));
            let wide = [Width::Compact, Width::Normal, Width::Wide].map(|w| of_discord(&st, w).1);
            assert!(mark < wide[0] && wide[0] < wide[1] && wide[1] < wide[2], "{wide:?}");
            // Turned off or on, or not known: nothing moves.
            for kind in ["on", "deafened", "old", "waiting"] {
                crate::render::call(&mut st, kind, 5);
                assert_eq!([Width::Compact, Width::Normal, Width::Wide].map(|w| of_discord(&st, w).1), wide, "{kind}");
            }
            // What may be old cannot be pressed, and every point of it opens the panel.
            for kind in ["old", "waiting"] {
                crate::render::call(&mut st, kind, 5);
                let (spots, w) = of_discord(&st, Width::Wide);
                assert!(spots.len() == 1 && spots[0].r.w == w && matches!(spots[0].act, Act::Toggle(What::Widget(Island::Discord))), "{kind}");
            }
            crate::render::call(&mut st, "deafened", 5);
            assert!(matches!(acts(&st, Width::Compact)[1..], [Act::Discord(501, Switch::Deafen, false)]));
            // Every place has a menu, and none of them covers another.
            let (spots, w) = of_discord(&st, Width::Wide);
            assert!(spots.iter().all(|s| matches!(s.alt, Act::Open(What::Menu(Menu::Bar(Some(Island::Discord)))))));
            assert!(spots.windows(2).all(|s| s[0].r.right() <= s[1].r.x + 0.01) && spots.last().unwrap().r.right() <= w);
        }
    }
    #[test]
    fn how_long_a_call_lasts() {
        use super::*;
        let of = |secs| lasts(&Talk { since: Instant::now().checked_sub(Duration::from_secs(secs)), ..sample_call() }).unwrap();
        // Never more than has passed, and never nothing.
        assert_eq!([0, 59, 119, 3599, 3840].map(of), [span(60), span(60), span(60), span(59 * 60), span(64 * 60)]);
        assert_eq!(lasts(&Talk { since: None, ..sample_call() }), None);
    }

    /// Whatever happens to it, the timer is as wide as before, and its buttons lie in it.
    #[test]
    fn the_timer_keeps_its_width() {
        use super::*;
        use std::time::Duration;
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, "dock-rest-timer").unwrap();
        let mut last = 0.0;
        for (size, room) in [(Width::Compact, Room::Full), (Width::Normal, Room::Full), (Width::Wide, Room::Full), (Width::Normal, Room::One), (Width::Wide, Room::Short)] {
            let mut ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 2560.0, h: 1440.0, widths: Default::default(), room, lines: 0, runs: 0, mail: true, night: false };
            ctx.widths[Island::Status as usize] = size;
            let wide = |st: &State| {
                let mut f = Flow { ui: None, sh: &sh, c: st.pal, x: 0.0, h: island_h(st) };
                timer(&mut f, st, ctx);
                f.x
            };
            for (focus, total) in [(true, 1500), (false, 300), (false, 7200)] {
                st.timer = Some(Timer::new(total, Duration::from_secs(total as u64), focus, st.now));
                let w = wide(&st);
                assert!(w >= 2.0 * (LIT - 2.0 * EDGE) + 24.0, "no room for the buttons: {w}");
                for left in [1, 59, 600] {
                    st.timer = Some(Timer::new(total, Duration::from_secs(left), focus, st.now));
                    assert_eq!(wide(&st), w, "{size:?} {room:?} {left}");
                    st.on_timer = Some(1);
                    assert_eq!(wide(&st), w, "{size:?} {room:?} pointed at");
                    st.timer.as_mut().unwrap().pause(st.now);
                    assert_eq!(wide(&st), w, "{size:?} {room:?} paused");
                    st.on_timer = None;
                }
                if (focus, room) == (true, Room::Full) {
                    assert!(w > last + 30.0, "{size:?} is hardly wider: {w} after {last}");
                    last = w;
                } else if focus {
                    assert!(w < 110.0, "with little room it is short: {w}");
                }
            }
        }
    }
    /// A code that came with a mail stands in the widget of the mail or beside the clock, and never in both.
    #[test]
    fn a_code_stands_in_one_place() {
        use super::*;
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = smooth_compose::Gfx::new().unwrap();
        let look = |st: &State, w: f32, alone: bool| {
            let mut ctx = Ctx { docked: false, apps: 0, monitor: 1, w, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: !alone, night: false };
            let all = crate::layout::islands(st, &gfx.shared, &mut ctx, None);
            let mut copies = vec![];
            for (i, r) in &all {
                let mut out = Out::default();
                gfx.offscreen(r.w.ceil().max(1.0) as u32, r.h.ceil() as u32, 1.0, |p| out = crate::render::view(p, st, ctx, &What::Island(*i), rect(0.0, 0.0, r.w, r.h))).unwrap();
                copies.extend(out.spots.iter().filter(|s| matches!(s.act, Act::CopyCode)).map(|_| *i));
            }
            copies
        };
        for size in ["compact", "wide", "islands"] {
            let mut st = crate::render::demo(true, None, None);
            crate::render::pick(&mut st, &format!("mailbar-{size}-code")).unwrap();
            assert_eq!(look(&st, 1920.0, false), [Island::Mail], "{size}");
            // On a bar that has only the clock, and one without the widget, it is the clock's.
            assert_eq!(look(&st, 1920.0, true), [Island::Status], "{size} alone");
            let mut other = crate::render::demo(true, None, None);
            crate::render::pick(&mut other, &format!("mailbar-{size}-code")).unwrap();
            other.cfg.bar.remove(Island::Mail);
            assert_eq!(look(&other, 1920.0, false), [Island::Status], "{size} without the widget");
            // One that a program told about has nothing to do with the mail.
            st.code.as_mut().unwrap().mail = false;
            assert_eq!(look(&st, 1920.0, false), [Island::Status], "{size} from a program");
            // However little room there is, there is one, or none if nothing fits.
            st.code.as_mut().unwrap().mail = true;
            for w in [300.0, 400.0, 500.0, 700.0, 1000.0] {
                assert!(look(&st, w, false).len() <= 1, "{size} on {w}");
            }
        }
    }
    /// Whoever clicks a link knows who wrote and where it leads, however little room there is, and a recorded screen shows none.
    #[test]
    fn a_link_says_where_it_leads() {
        use super::*;
        smooth_core::i18n::set_language("en");
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, "mailbar-carried").unwrap();
        let (label, detail, act) = says(&st, Thing::Code).unwrap();
        assert_eq!((label.as_str(), detail.as_str()), ("Sign in", "Acme, Leads to u48213377.ct.sendgrid.net"));
        assert!(matches!(act, Act::Follow) && st.things().contains(&Thing::Code) && st.code_by_mail(1));
        // It is measured before the room beside the clock is known, and has to fit whatever that turns out to be.
        let sh = smooth_compose::Gfx::fonts().unwrap();
        st.code.as_mut().unwrap().from = "Atelier Nord, l’équipe des comptes".into();
        for width in [Width::Compact, Width::Normal, Width::Wide] {
            let wide = |room: Room| {
                let mut ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 2560.0, h: 1440.0, widths: Default::default(), room, lines: 0, runs: 0, mail: true, night: false };
                ctx.widths[Island::Mail as usize] = width;
                size(&st, &sh, ctx, Island::Mail).0
            };
            assert_eq!(wide(Room::Off), wide(Room::Full), "{width:?}");
        }
        // Nothing that could be written down has the link in it.
        assert!(!about(&st, Thing::Code).contains("token") && !format!("{:?}", st.code).contains("token"));
        st.in_use.screen.push(Default::default());
        assert!(says(&st, Thing::Code).is_none_or(|s| matches!(s.2, Act::CopyCode)) && !st.things().contains(&Thing::Code) && !st.code_by_mail(1));
    }
    #[test]
    fn what_the_widget_of_the_mail_says() {
        use super::*;
        let say = |name: &str| {
            let mut st = crate::render::demo(true, None, None);
            crate::render::pick(&mut st, name).unwrap();
            detail(&st, Island::Mail)
        };
        smooth_core::i18n::set_language("en");
        assert!(say("mailbar").contains("Léa Fontaine"));
        // With several mailboxes it is said how many are where, and to which one the last came. With one, nothing of that.
        let several = say("mailbar-boxes");
        assert!(several.contains("Perso 1, Travail 1, Orange 2") && several.contains("Perso · Léa Fontaine"), "{several}");
        assert!(!say("mailbar-one").contains('·') && !say("mailbar-boxes-watched").contains("Léa"));
        assert!(say("mailbar-boxes-offline").contains("Perso · No answer from the mail server"), "{}", say("mailbar-boxes-offline"));
        assert_eq!(say("mailbar-read"), "All read");
        assert_eq!(say("mailbar-none"), "Connect a mailbox");
        assert_eq!(say("mailbar-connecting"), "Connecting…");
        assert!(say("mailbar-refused").len() > say("mailbar").len(), "what is wrong is said, too");
        // Whoever watches the screen is not told who writes.
        assert!(!say("mailbar-watched").contains("Léa"));
    }
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
