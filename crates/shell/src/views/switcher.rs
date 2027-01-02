//! Alt+Tab, in the bar: while Alt is held, the windows stand where the apps are, in the order of the pictures in the middle of the screen
//! (`overview.rs`). The title of the chosen one is over there, and once is enough.
use super::bar;
use crate::layout::{self, DOCK_ROUND, MARGIN};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::switch;
use smooth_core::{rect, Rect};
use smooth_platform::wins::Win;

/// How wide a window is at least when there are very many of them.
const LEAST: f32 = 30.0;
/// Around the name in the mark.
const NAME: f32 = 11.0;
const NAMES: f32 = 12.5;
/// What is not chosen and cannot be seen on the screen either, or goes on where the row ends.
const PALE: f32 = 0.42;
/// How much is left of the rest of the bar meanwhile.
pub const DIM: f32 = 0.34;

pub(super) fn window(st: &State, h: isize) -> Option<(&Win, u32)> {
    let near = || st.wins.iter().find(|w| w.hwnd == h).map(|w| (w, 0));
    near().or_else(|| st.far.iter().find(|f| f.0.hwnd == h).map(|f| (&f.0, f.1)))
}
/// Whose it is, by its name.
fn app(st: &State, h: isize) -> String {
    st.owner.get(&h).map(|o| st.app_name(o)).unwrap_or_default()
}
/// Its title, or at least its program.
pub(super) fn title(st: &State, h: isize) -> String {
    let app = app(st, h);
    let t = window(st, h).map_or(String::new(), |w| switch::title(&w.0.title, &app));
    if t.is_empty() {
        app
    } else {
        t
    }
}
/// What else there is to know about it: it is minimised, on another desktop or on another screen than this one.
pub(super) fn state(st: &State, monitor: isize, h: isize) -> Option<String> {
    if let Some(why) = st.closing.why(h) {
        return Some(why.says().into());
    }
    let (w, desktop) = window(st, h)?;
    if desktop > 0 {
        return Some(tr("Desktop {}").replace("{}", &desktop.to_string()));
    }
    if w.minimized {
        return Some(tr("Minimized").into());
    }
    let n = st.plugs.iter().position(|p| p.monitor == w.monitor).filter(|_| w.monitor != monitor)?;
    Some(tr("Screen {}").replace("{}", &(n + 1).to_string()))
}
/// What a screen reader says when it is chosen.
pub fn spoken(st: &State, monitor: isize, h: isize) -> String {
    let (t, app) = (title(st, h), app(st, h));
    let mut all = vec![t];
    all.extend(Some(app).filter(|a| !a.is_empty() && *a != all[0]));
    all.extend(state(st, monitor, h));
    all.join(", ")
}

/// The name beside each, if it needs one, and how wide it is with that.
fn named(st: &State, sh: &Shared) -> Vec<(String, f32)> {
    let titles: Vec<(&str, String)> = st.switch.iter().map(|h| (st.owner.get(h).map_or("", |o| o), title(st, *h))).collect();
    let list: Vec<(&str, &str)> = titles.iter().map(|t| (t.0, &*t.1)).collect();
    let slot = bar::slot(st);
    let wide = |n: &str| if n.is_empty() { slot } else { slot + sh.measure(n, NAMES, 600, None).0.ceil() + NAME };
    switch::names(&list).into_iter().map(|n| (wide(&n), n)).map(|(w, n)| (n, w)).collect()
}
/// How wide the row wants to be where there is `room`. More than that only if it does not fit however close the windows stand.
pub fn need(st: &State, sh: &Shared, room: f32) -> f32 {
    let rest = 2.0 * bar::ends(st);
    let (n, slot) = (st.switch.len().max(1) as f32, bar::slot(st));
    let all = named(st, sh).iter().map(|n| n.1).sum::<f32>() + rest;
    match (all, n * slot + rest, n * LEAST + rest) {
        (all, _, _) if all <= room => all,
        (_, icons, _) if icons <= room => icons,
        (_, _, least) if least <= room => room,
        (_, icons, _) => icons,
    }
    .ceil()
}

/// Where each of the windows that can be seen stands in a row of this size.
struct Row {
    lay: switch::Lay,
    from: usize,
    names: Vec<String>,
    slots: Vec<Rect>,
}
fn row(st: &State, sh: &Shared, a: Rect) -> Row {
    let all = named(st, sh);
    let wide: Vec<f32> = all.iter().map(|n| n.1).collect();
    let end = bar::ends(st);
    let lay = switch::lay(&wide, bar::slot(st), LEAST, (a.w - 2.0 * end).max(LEAST));
    let from = switch::page(wide.len(), st.selected, lay.seen);
    // In a place that has more room than they need they stand in the middle.
    let mut x = a.x + ((a.w - lay.w) / 2.0).max(end);
    let slots = (from..from + lay.seen)
        .map(|i| {
            let w = if lay.named { wide[i] } else { lay.slot };
            x += w;
            rect(x - w, a.y, w, a.h)
        })
        .collect();
    Row { lay, from, names: all.into_iter().map(|n| n.0).collect(), slots }
}
/// The tile of one: as high as all that is lit in the bar.
fn tile(r: Rect) -> Rect {
    bar::tile(r.x + 2.0, r.w - 4.0, r.h).offset(0.0, r.y)
}
/// Where the mark under the chosen one is.
pub fn mark(st: &State, sh: &Shared, a: Rect) -> Option<(Rect, f32)> {
    if st.switch.is_empty() {
        return None;
    }
    let row = row(st, sh, a);
    row.slots.get(st.selected.checked_sub(row.from)?).map(|r| (tile(*r), bar::lit_round(st)))
}

pub fn draw(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    if st.switch.is_empty() {
        return ui.center(tr("No windows"), a, 13.5, 400, c.dim);
    }
    let row = row(st, ui.p.shared(), a);
    let last = row.from + row.lay.seen;
    let size = st.cfg.bar.icon_size.min(row.lay.slot - 6.0);
    for (r, i) in row.slots.iter().zip(row.from..) {
        let h = st.switch[i];
        let on = i == st.selected;
        let t = tile(*r);
        if on {
            ui.out.mark = Some((t, bar::lit_round(st)));
        }
        let state = state(st, ui.ctx.monitor, h);
        let away = window(st, h).is_some_and(|w| w.0.minimized || w.1 > 0);
        let cut = i > 0 && i == row.from || i + 1 < st.switch.len() && i + 1 == last;
        let name = if row.lay.named { row.names[i].as_str() } else { "" };
        let place = if name.is_empty() { *r } else { rect(r.x, r.y, row.lay.slot, r.h) }.center(size, size);
        let id = st.owner.get(&h).cloned().unwrap_or_default();
        ui.faint(&IconRef::App(id), place, if !on && (away || cut) { PALE } else { 1.0 });
        let words = rect(place.right() + 7.0, r.y, t.right() - place.right() - 7.0, r.h);
        ui.text(name, words, NAMES, if on { 600 } else { 400 }, if on { c.on_chosen } else { c.dim });
        let label = spoken(st, ui.ctx.monitor, h);
        let s = ui.spot(*r, &label, bar::lit_round(st), Act::Window(h));
        (s.role, s.glow) = (Role::Radio(on), None);
        s.detail = state.unwrap_or_default();
    }
}

/// Where the windows go, and what makes room for them.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub r: Rect,
    /// It lies on a ground of its own, because it is longer than the bar or there is no bar. Otherwise it lies on the dock.
    pub own: bool,
    /// These are not to be seen meanwhile. The others stay where they are, only paler.
    pub covers: Vec<Island>,
    /// All of the bar makes room, with what it lies on.
    pub whole: bool,
}
/// `row`: the widgets from left to right, and with each those it lies on one ground with. `here`: whether the bar can be seen.
/// `least`: how wide it is already; it does not get smaller while somebody looks at it.
pub fn place(st: &State, sh: &Shared, ctx: Ctx, row: &[(Vec<Island>, Rect)], here: bool, least: f32) -> Place {
    let dock = st.cfg.bar.dock();
    let (first, last) = (row.first().map_or(ctx.w / 2.0, |r| r.1.x), row.last().map_or(ctx.w / 2.0, |r| r.1.right()));
    // Where there is no bar, all of the screen could be used, but nobody wants to look from one end of it to the other.
    let need = need(st, sh, if here { last - first } else { ctx.w * 0.7 });
    let of = |i: Island| row.iter().position(|r| r.0.contains(&i));
    if here && !row.is_empty() && need <= last - first {
        let clock = of(Island::Status).filter(|_| row.len() > 1);
        let apps = of(Island::Apps).or(of(Island::Start)).or((0..row.len()).find(|i| Some(*i) != clock)).unwrap_or(0);
        let ends: Vec<(f32, f32)> = row.iter().map(|r| (r.1.x, r.1.right())).collect();
        let (a, b) = switch::cover(&ends, apps, clock, need.max(least.min(last - first)));
        let line = &row[a].1;
        let (y, h) = if dock { (line.cy() - bar::island_h(st) / 2.0, bar::island_h(st)) } else { (line.cy() - bar::H / 2.0, bar::H) };
        let covers = row[a..=b].iter().flat_map(|r| r.0.iter().copied()).collect();
        return Place { r: rect(ends[a].0, y, ends[b].1 - ends[a].0, h), own: !dock, covers, whole: false };
    }
    let w = need.max(least).min(ctx.w - 2.0 * MARGIN);
    let mid = if here { (first + last) / 2.0 } else { ctx.w / 2.0 };
    let x = (mid - w / 2.0).clamp(MARGIN, (ctx.w - MARGIN - w).max(MARGIN));
    let (h, off) = if dock { (layout::strip(st), MARGIN) } else { (bar::H, MARGIN + (bar::PILL_H - bar::H) / 2.0) };
    let y = if st.cfg.bar.edge == smooth_core::config::Edge::Bottom { ctx.h - off - h } else { off };
    Place { r: rect(x, y, w, h), own: true, covers: row.iter().flat_map(|r| r.0.iter().copied()).collect(), whole: true }
}
/// The corners of what it lies on: a ground of its own is as high as the dock, or as an island.
pub fn round(h: f32) -> f32 {
    if h > bar::H {
        DOCK_ROUND
    } else {
        h / 2.0
    }
}
/// On its own, for pictures of it.
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let r = place(st, sh, ctx, &[], false, 0.0).r;
    (r.w, r.h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    use smooth_core::config::{BarStyle, Edge};
    use windows::Win32::System::WinRT::*;

    fn ctx(w: f32) -> Ctx {
        Ctx { docked: false, apps: 0, monitor: 1, w, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false }
    }
    fn state_with(n: usize) -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        for i in 0..n as isize {
            let app = ["Edge", "Code", "Edge", "Files", "Music"][i as usize % 5];
            st.owner.insert(i + 1, app.into());
            st.wins.push(Win {
                hwnd: i + 1,
                title: format!("Chapter {i} of a long story - {app}"),
                aumid: String::new(),
                exe: String::new(),
                pid: 1,
                minimized: i == 3,
                monitor: 1,
                size: (1280.0, 800.0),
            });
            st.switch.push(i + 1);
        }
        st.selected = 1.min(n.saturating_sub(1));
        st
    }
    fn painted(st: &State, ctx: Ctx, r: Rect) -> Out {
        let mut out = Out::default();
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        gfx.offscreen(r.w.ceil() as u32, r.h.ceil() as u32, 1.0, |p| {
            p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                draw(&mut ui);
                out = ui.out;
            })
        })
        .unwrap();
        out
    }
    /// Apps, music, icons and clock, as on an ordinary bar.
    fn widgets() -> Vec<(Vec<Island>, Rect)> {
        let mut x = 400.0;
        [(Island::Apps, 380.0), (Island::Music, 220.0), (Island::System, 120.0), (Island::Status, 150.0)]
            .map(|(i, w)| {
                x += w;
                (vec![i], rect(x - w, 1030.0, w, 36.0))
            })
            .to_vec()
    }
    #[test]
    fn any_number_of_windows_fits_on_any_bar() {
        let sh = Gfx::fonts().unwrap();
        for (style, wide) in [(BarStyle::Dock, 1920.0), (BarStyle::Islands, 1920.0), (BarStyle::Dock, 1093.0), (BarStyle::Islands, 1080.0)] {
            for n in [1, 2, 8, 15, 30, 80] {
                let (mut st, ctx) = (state_with(n), ctx(wide));
                (st.cfg.bar.style, st.cfg.bar.edge) = (style, Edge::Bottom);
                let all: Vec<_> = widgets().into_iter().map(|(w, r)| (w, r.offset(if wide < 1500.0 { -300.0 } else { 0.0 }, 0.0))).collect();
                for (row, here) in [(&all[..], true), (&all[..1], true), (&all[3..], true), (&[][..], false)] {
                    let p = place(&st, &sh, ctx, row, here, 0.0);
                    assert!(p.r.x >= MARGIN && p.r.right() <= wide - MARGIN, "{n} on {wide}: {p:?}");
                    assert!(p.own || !p.whole);
                    for at in [0, 1.min(n - 1), n / 2, n - 1] {
                        st.selected = at;
                        let a = rect(0.0, 0.0, p.r.w, p.r.h);
                        let r = super::row(&st, &sh, a);
                        assert!(r.slots.iter().all(|s| s.x >= 0.0 && s.right() <= a.w + 0.1), "{n} on {wide}");
                        assert!(mark(&st, &sh, a).is_some(), "the chosen one can be seen");
                    }
                }
            }
        }
    }
    #[test]
    fn as_few_widgets_as_will_do_make_room() {
        let sh = Gfx::fonts().unwrap();
        let of = |n, least| place(&state_with(n), &sh, ctx(1920.0), &widgets(), true, least);
        let one = of(1, 0.0);
        assert_eq!((one.covers.clone(), one.own, one.whole), (vec![Island::Apps], false, false));
        assert_eq!((one.r.x, one.r.y), (400.0, 1030.0), "it begins where the apps do");
        // It does not get smaller again under somebody's eyes.
        assert_eq!(of(1, 600.0).covers, [Island::Apps, Island::Music]);
        let many = of(15, 0.0);
        assert!(!many.whole && many.covers.contains(&Island::Music), "{many:?}");
        assert!(of(40, 0.0).whole, "the bar is too short for that many");
    }
    #[test]
    fn what_is_chosen_is_said_with_all_there_is_to_know() {
        let mut st = state_with(8);
        let r = place(&st, &Gfx::fonts().unwrap(), ctx(1920.0), &widgets(), true, 0.0).r;
        let out = painted(&st, ctx(1920.0), r);
        assert_eq!(out.spots.len(), 8);
        assert!(out.spots.iter().enumerate().all(|(i, s)| s.role == Role::Radio(i == 1) && matches!(s.act, Act::Window(h) if h == i as isize + 1)));
        assert_eq!(out.spots[0].label, "Chapter 0 of a long story, Edge");
        assert_eq!(out.spots[3].label, "Chapter 3 of a long story, Files, Minimized");
        assert!(out.mark.is_some());
        let mut far = st.wins.remove(4);
        far.monitor = 2;
        st.far.push((far, 2));
        assert_eq!(spoken(&st, 1, 5), "Chapter 4 of a long story, Music, Desktop 2");
        st.wins[0].monitor = 2;
        st.plugs = [1, 2].map(|m| smooth_core::screens::Plug { monitor: m, id: m.to_string(), main: m == 1 }).to_vec();
        assert_eq!(spoken(&st, 1, 1), "Chapter 0 of a long story, Edge, Screen 2");
        assert_eq!(spoken(&st, 2, 1), "Chapter 0 of a long story, Edge");
        // Without a title there is still a name.
        st.wins[1].title = String::new();
        assert_eq!(spoken(&st, 1, 2), "Code");
    }
}
