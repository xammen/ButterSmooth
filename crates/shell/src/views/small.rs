// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar in small, for its page in the settings: the real one, in the order and the sizes that are set, painted by the
//! very same code. Only what it shows is made up, so nothing private stands there and nothing twitches.
use crate::state::*;
use crate::ui::*;
use crate::{layout, render};
use smooth_compose::painter::{mix, Marks};
use smooth_compose::{Bitmap, Painter};
use smooth_core::color::rgb;
use smooth_core::config::{AppsOn, Edge, Glass, Island};
use smooth_core::date::Date;
use smooth_core::feeds::{Sky, Weather};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform as os;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// As large as it gets. A bar with few widgets would look like a poster otherwise.
const LARGEST: f32 = 0.74;

/// A cover of no album in particular. It is made once and kept for good, like the pictures in `logo`.
fn cover() -> Rc<Bitmap> {
    thread_local!(static COVER: ManuallyDrop<Rc<Bitmap>> = {
        const N: u32 = 64;
        let px = (0..N * N).flat_map(|i| {
            let (x, y) = ((i % N) as f32 / N as f32, (i / N) as f32 / N as f32);
            // typed: a cover has the colours it has.
            let (a, b) = if (x - 0.5).hypot(y - 0.5) < 0.27 { (rgb(0xfff0b0), rgb(0xf2bf52)) } else { (rgb(0x3b8cf5), rgb(0x14309a)) }; // typed
            let c = a.mix(b, y);
            [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0).round() as u8)
        });
        ManuallyDrop::new(Bitmap::new(N, N, px.collect()))
    });
    COVER.with(|c| Rc::clone(c))
}
/// The control centre with a piece of bar below it, as it looks in the gallery of the themes.
pub const SLIDE: (f32, f32) = (196.0, 282.0);
/// How high the piece of bar is there, and the gap above it.
const STRIP: f32 = 27.0;
const GAP: f32 = 9.0;

/// The day of the gallery. Everything that belongs to somebody stays out of it.
pub fn centre(st: &State, ctx: Ctx) -> State {
    let mut s = sample(st, ctx.monitor);
    s.tray.clear();
    s.call = None;
    s.tasks.truncate(4);
    s.cfg.bar.order = vec![Island::Apps, Island::Status];
    s.cfg.bar.zones.clear();
    s.plugs.clear();
    s.screens = vec![os::power::Screen { monitor: ctx.monitor, level: 0.72 }];
    s.sound.devices = vec![os::audio::Device { id: "a".into(), name: tr("Headphones").into(), headphones: true }];
    s.sound.device = "a".into();
    (s.net.wifi, s.net.bluetooth) = (Some(true), Some(true));
    s.net.name = tr("At home").into();
    s.mode = Some(os::power::Mode::Balanced);
    s
}
/// What everything in the slide lies on.
fn ground(p: &Painter, s: &State, r: Rect, radius: f32) {
    let c = &s.pal;
    if s.cfg.look.glass == Glass::Solid {
        p.fill(r, radius, c.solid);
    } else {
        if let Some(b) = &s.wallpaper {
            p.image(b, r, radius, 1.0);
        }
        p.fill_gradient(r, radius, &[(0.0, c.tint.0), (1.0, c.tint.1)], false);
    }
    p.stroke(r, radius, 1.0, c.rim);
}
/// One slide of the gallery. `s`: that day in the colours of the theme.
pub fn theme(p: &mut Painter, s: &State, ctx: Ctx) {
    let sh = p.shared();
    let mut all = p.area();
    let strip = all.cut_bottom(STRIP);
    all.cut_bottom(GAP);
    let what = What::Quick(Quick::Main);
    let mut ctx = Ctx { docked: false, w: 1920.0, h: 1080.0, ..ctx };
    let size = super::size(s, sh, ctx, &what);
    let k = (all.w / size.0).min(all.h / size.1);
    let q = rect(all.cx() - size.0 * k / 2.0, all.bottom() - size.1 * k, size.0 * k, size.1 * k);
    ground(p, s, q, super::radius(&s.pal, &what, size.1) * k);
    p.small(q, k, |p| {
        p.bend = super::bend(&s.pal, &what);
        render::view(p, s, ctx, &what, rect(0.0, 0.0, size.0, size.1));
    });
    let all = layout::islands(s, sh, &mut ctx, None);
    let dock = layout::dock(s, ctx, &all);
    let Some(ends) = all.first().zip(all.last()).map(|(a, b)| rect(a.1.x, a.1.y, b.1.right() - a.1.x, a.1.h)) else { return };
    let whole = dock.map_or(ends, |d| d.0);
    let k = (strip.w / whole.w).min(strip.h / whole.h);
    let to = |a: Rect| rect(strip.cx() + (a.x - whole.cx()) * k, strip.cy() + (a.y - whole.cy()) * k, a.w * k, a.h * k);
    if let Some((d, round)) = dock {
        ground(p, s, to(d), round * k);
    }
    for (i, a) in all {
        let (q, what) = (to(a), What::Island(i));
        if ctx.line(i) {
            let l = super::bar::line(a.h).offset(a.x, a.y);
            p.fill(Rect { w: 1.0, ..to(l) }, 0.0, s.pal.line);
        }
        if dock.is_none() {
            ground(p, s, q, super::radius(&s.pal, &what, a.h) * k);
        }
        p.small(q, k, |p| {
            render::view(p, s, ctx, &what, rect(0.0, 0.0, a.w, a.h));
        });
    }
}

/// A day like any other, with the settings, the apps and the colours of `st`.
fn sample(st: &State, monitor: isize) -> State {
    let mut s = State::new(st.cfg.clone(), st.look);
    let day = Date::of(st.now);
    (s.pal, s.accent, s.now, s.day) = (st.pal, st.accent, st.now, day);
    (s.main, s.plugs) = (st.main, st.plugs.clone());
    s.wallpaper.clone_from(&st.wallpaper);
    s.tasks = st.tasks_on(monitor);
    // Which of them belong to this screen is settled already.
    s.cfg.bar.apps_on = AppsOn::Everywhere;
    for t in &s.tasks {
        s.apps.extend(st.app(&t.id).cloned());
        let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
        s.icons.borrow_mut().insert(key.clone(), st.icon(key));
    }
    s.tray.clone_from(&st.tray);
    for (i, t) in s.tasks.iter().take(3).enumerate() {
        s.screen.add(day, &t.id, 4800 - 1500 * i as i64);
    }
    s.track = Some(os::media::Track {
        key: 0,
        app: String::new(),
        title: "Paper Boats".into(),
        artist: "The Quiet Hours".into(),
        album: String::new(),
        cover: None,
        square: None,
        playing: true,
        position: 80.0,
        duration: 200.0,
        // It stands still, however long the page is open.
        at: Instant::now() + Duration::from_secs(1 << 20),
        rate: 1.0,
        can_next: true,
        can_prev: true,
        can_seek: true,
        repeat: None,
        shuffle: None,
        live: false,
        chosen: false,
        others: vec![],
    });
    s.song_cover = Some((cover(), Some(st.pal.accent)));
    s.call = Some(super::bar::sample_call());
    const GB: u64 = 1 << 30;
    s.stats = os::stats::Stats {
        cpu: 0.24,
        mem_used: 14 * GB,
        mem_total: 32 * GB,
        disks: vec![os::stats::Disk { letter: 'C', label: String::new(), free: 420 * GB, total: 953 * GB, busy: 0.12 }],
        down: 1.4e6,
        up: 9.2e4,
    };
    let wave = |i: i32, k: f32| (i as f32 * k).sin().abs();
    s.cpu = (0..60).map(|i| 0.15 + 0.3 * wave(i, 0.35)).collect();
    s.memory = (0..60).map(|i| 0.4 + 0.08 * wave(i, 0.12)).collect();
    s.disk = (0..60).map(|i| 0.06 + 0.3 * wave(i, 0.2)).collect();
    s.traffic = (0..60).map(|i| (1e6 * wave(i, 0.3), 2e5 * wave(i, 0.5))).collect();
    s.net = os::net::Net { online: true, name: "Wi-Fi".into(), wireless: true, bars: 4, ..Default::default() };
    s.sound.volume = 0.6;
    // Without one there is none on the real bar either.
    s.battery = st.battery.as_ref().map(|_| os::power::Battery { percent: 80, charging: false, plugged: false, saver: false, minutes: None });
    s.weather = st.weather.as_ref().map(|_| Weather { temp: 18.0, feels: 18.0, wind: 8.0, humidity: 50.0, sky: Sky::Partly, day: true, hours: vec![], days: vec![(day, 11.0, 21.0, Sky::Partly)] });
    s.accounts.clone_from(&st.accounts);
    for (i, w) in s.accounts.iter_mut().flat_map(|a| &mut a.windows).enumerate() {
        w.used = [35.0, 60.0, 20.0][i % 3];
    }
    s.github = (0..21).map(|i| (day.add(-i), [3, 1, 0, 2, 4, 1, 2][i as usize % 7], [6, 2, 0, 4, 9, 1, 3][i as usize % 7])).collect();
    s
}

/// It lies in `r`, on a piece of the desk, at the edge where the real one is.
pub fn bar(ui: &mut Ui, r: Rect) {
    // The real one does not bend either.
    let bend = std::mem::take(&mut ui.p.bend);
    on_desk(ui, r);
    ui.p.bend = bend;
}
fn on_desk(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.part("desk", r, |ui| match &st.wallpaper {
        Some(b) => ui.p.image(b, r, CARD, 1.0),
        None => ui.p.fill_gradient(r, CARD, &[(0.0, c.track), (1.0, c.card)], false),
    });
    let mut ctx = Ctx { docked: false, ..ui.ctx };
    // The settings have a window of their own, but the bar is as wide as the screen has room for.
    let all = if st.displays.is_empty() { os::util::monitors() } else { st.displays.clone() };
    if let Some(m) = [ctx.monitor, st.main].iter().find_map(|id| all.iter().find(|m| m.id == *id)) {
        (ctx.monitor, ctx.w, ctx.h) = (m.id, m.w as f32 / m.scale, m.h as f32 / m.scale);
    }
    lie(ui, ctx, r, 12.0, |w| ((r.w - 28.0) / w).min(LARGEST));
}
/// The bar of a screen on a drawing of that screen, which is `r` there: larger than it really is, or it would be a line.
pub fn on_screen(ui: &mut Ui, m: &os::util::Monitor, r: Rect) {
    const LARGER: f32 = 2.2;
    let bend = std::mem::take(&mut ui.p.bend);
    let ctx = Ctx { docked: false, monitor: m.id, w: m.w as f32 / m.scale, h: m.h as f32 / m.scale, ..ui.ctx };
    lie(ui, ctx, r, 5.0, |w| ((r.w - 10.0) / w).min(LARGER * r.w / ctx.w));
    ui.p.bend = bend;
}
/// `large`: how large, by the width it has. `edge`: how far from the edge.
fn lie(ui: &mut Ui, mut ctx: Ctx, r: Rect, edge: f32, large: impl Fn(f32) -> f32) {
    let (st, c, sh) = (ui.st, ui.c, ui.p.shared());
    let s = sample(st, ctx.monitor);
    let all = layout::islands(&s, sh, &mut ctx, None);
    let dock = layout::dock(&s, ctx, &all);
    // Everything there is of it, in units of the real one.
    let Some(ends) = all.first().zip(all.last()).map(|(a, b)| (a.1.x, b.1.right())) else { return };
    let wings = layout::wings(&s, ctx, &all);
    let docks = dock.iter().map(|d| d.0).chain(wings.iter().map(|w| w.1));
    let whole = docks.reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h)).unwrap_or(rect(ends.0, 0.0, ends.1 - ends.0, 0.0));
    let (top, bottom) = all.iter().map(|i| i.1).chain(dock.map(|d| d.0)).fold((f32::MAX, 0f32), |(a, b), r| (a.min(r.y), b.max(r.bottom())));
    let k = large(whole.w);
    let y = if s.cfg.bar.edge == Edge::Bottom { r.bottom() - edge - (bottom - top) * k } else { r.y + edge };
    let to = |a: Rect| rect(r.cx() + (a.x - whole.cx()) * k, y + (a.y - top) * k, a.w * k, a.h * k);
    // As much of what is behind it shines through as really does.
    let ground = if s.bar_shines() { c.tint.0 } else { c.solid.alpha(1.0) };
    if let Some((d, round)) = dock {
        ui.plate("dock", to(d), round * k, ground);
        for (z, r) in &wings {
            ui.plate(("wing", *z as u8), to(*r), round * k, ground);
        }
    }
    for (n, (g, _)) in render::grounds(&s, ctx, &all, &all).into_iter().enumerate() {
        ui.plate(("ground", n), to(g), (g.h / 2.0).min(24.0) * k, c.solid.alpha(0.86));
    }
    for (i, a) in all {
        let (q, what) = (to(a), What::Island(i));
        if ctx.line(i) {
            let l = super::bar::line(a.h).offset(a.x, a.y);
            ui.plate(("line", i as u8), Rect { w: 1.0, ..to(l) }, 0.0, c.line);
        }
        if dock.is_none() && !ctx.in_run(i) {
            ui.plate(("island", i as u8), q, super::radius(&c, &what, a.h) * k, c.solid.alpha(0.86));
        }
        ui.part(("in", i as u8), q, |ui| {
            ui.p.small(q, k, |p| {
                // The views in there begin marks of their own; they belong to this part all the same.
                let was = p.swap_marks(Marks { from: p.origin(), ..Default::default() });
                render::view(p, &s, ctx, &what, rect(0.0, 0.0, a.w, a.h));
                if let Some((was, now)) = was.and_then(|w| Some((w, p.swap_marks(w)?))) {
                    p.swap_marks(Marks { words: mix(was.words, now.words), ink: mix(was.ink, now.ink), unsure: was.unsure || now.unsure, from: was.from });
                }
            });
        });
    }
}

/// The widgets it shows, from left to right.
#[cfg(test)]
fn shown(st: &State, sh: &smooth_compose::painter::Shared, ctx: Ctx) -> Vec<(smooth_core::config::Island, smooth_core::config::Width)> {
    let mut ctx = ctx;
    let all = layout::islands(&sample(st, ctx.monitor), sh, &mut ctx, None);
    all.into_iter().map(|(i, _)| (i, ctx.width(i))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    use smooth_core::config::Width;
    #[test]
    fn it_has_the_order_and_the_sizes_that_are_set() {
        let mut st = render::demo(true, None, None);
        st.cfg.bar.order = vec![Island::Cpu, Island::Apps, Island::Status, Island::Music, Island::Memory];
        st.cfg.bar.resize(Island::Cpu, Width::Wide);
        st.cfg.bar.resize(Island::Memory, Width::Compact);
        let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let all = shown(&st, &Gfx::fonts().unwrap(), ctx);
        assert_eq!(all.iter().map(|i| i.0).collect::<Vec<_>>(), st.cfg.bar.order);
        assert_eq!((all[0].1, all[2].1, all[4].1), (Width::Wide, Width::Normal, Width::Compact));
    }
    #[test]
    fn nothing_of_the_real_day_is_in_it() {
        let st = render::demo(true, None, None);
        let s = sample(&st, 1);
        assert!(s.code.is_none() && s.notes.is_empty() && s.events.is_empty() && s.todos.is_empty() && s.cover.is_none() && s.toast.is_none());
        assert_ne!(s.track.as_ref().unwrap().title, st.track.as_ref().unwrap().title);
        assert_ne!(s.net.name, st.net.name);
        assert!(s.plays());
    }
}
