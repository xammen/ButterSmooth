//! The panels that open above the smaller islands.
use super::bar::*;
use super::programs;
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::config::Island;
use smooth_core::date::{Date, DAY};
use smooth_core::i18n::{capital, span, tr, weekday, weekday_short};
use smooth_core::previews::{self, Card};
use smooth_core::tips::Tip;
use smooth_core::usage::Window;
use smooth_core::voice::{Says, Silent, Switch};
use smooth_core::{inner, outer, rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const TRANSPORT: f32 = 44.0;
/// What the panel with the windows of an app leaves free of the width of the screen.
const SIDES: f32 = 24.0;
/// The tip under them.
const SAYS: f32 = 26.0;

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Windows(id) => {
            let rows = preview_player(st, id).is_some() as u8 + !st.discord_on(id, ctx.monitor).is_empty() as u8;
            let keys = rows as f32 * TRANSPORT;
            let foot = keys + if st.tip == Some(Tip::Across) { SAYS } else { 0.0 };
            let (w, h) = plan_of(&st.windows_on(id, ctx.monitor), (ctx.w - SIDES, max - foot)).size;
            (w, h + foot)
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (400.0, PAD * 2.0 + 30.0 + 92.0 + programs::HEIGHT),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => super::limits::size(st, max),
            Island::Github => (400.0, 260.0),
            Island::Discord => super::company::size(st, max),
            Island::Spaces => super::spaces::size(st, max),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

pub(super) fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.title(s, h);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some((w, card)) = carried(ui.st, *h) {
                preview(ui, w, &card, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            programs::draw(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            programs::draw(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(180.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, CARD, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => super::limits::draw(ui, a),
        Island::Github => github(ui, a),
        Island::Discord => super::company::draw(ui, a),
        Island::Spaces => super::spaces::draw(ui, a),
        Island::Trumpet => super::trumpet::draw(ui, ui.p.area()),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
                let name = st.app_name(&t.id);
                let s = ui.spot(r, &super::bar::app_said(st, t), inner(PANEL, 14.0), Act::App(t.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0));
                ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
                if !t.windows.is_empty() {
                    let col = if st.alert(t) { c.warn } else { c.accent };
                    match st.load(t) {
                        Some(l) => crate::progress::paint(ui.p, &c, l, rect(r.cx() - 18.0, r.y + 51.0, 36.0, 3.0)),
                        None => ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col),
                    }
                }
            }
        }
        _ => {}
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in
        row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))), (tr("Humidity"), smooth_core::i18n::percent(w.humidity.round()))])
    {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { smooth_core::i18n::percent(rain.round()) } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Which GitHub profile?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Days in a row"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.title(tr("Screen time"), h);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// Where the windows of an app are shown on this screen.
fn plan_of(list: &[&Win], room: (f32, f32)) -> previews::Plan {
    previews::plan(&list.iter().map(|w| w.size).collect::<Vec<_>>(), room)
}
/// One window on its own, carried by the pointer: the same card it was among the others.
pub fn carried(st: &State, win: isize) -> Option<(&Win, Card)> {
    let w = st.wins.iter().find(|w| w.hwnd == win)?;
    let c = plan_of(&[w], (f32::MAX, f32::MAX)).cards[0];
    let to = |r: Rect| r.offset(-c.all.x, -c.all.y);
    Some((w, Card { all: to(c.all), name: to(c.name), close: to(c.close), picture: to(c.picture) }))
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area();
    if st.tip == Some(Tip::Across) {
        let r = area.cut_bottom(SAYS).offset(0.0, -previews::EDGE);
        crate::tips::line(ui, Tip::Across, r.inset(previews::EDGE * 2.0, 0.0), Align::Center);
    }
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -previews::EDGE);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    if !st.discord_on(id, ui.ctx.monitor).is_empty() {
        call_keys(ui, area.cut_bottom(TRANSPORT).offset(0.0, -previews::EDGE));
    }
    let plan = plan_of(&list, (ui.ctx.w - SIDES, area.h));
    for (w, card) in list.iter().zip(&plan.cards) {
        let on = w.hwnd == st.active;
        // Among several it says which one is in front. Around a single one it would only be a frame in a frame.
        if on && list.len() > 1 {
            ui.p.fill(card.all, previews::CARD, c.accent.alpha(0.13));
        }
        let of = ui.out.spots.len();
        let s = ui.spot(card.all, &w.title, previews::CARD, Act::Window(w.hwnd));
        (s.role, s.alt) = (Role::Radio(on), Act::Open(What::Menu(Menu::Window(w.hwnd))));
        ui.spot(card.close, &format!("{} {}", tr("Close"), w.title), soft(card.close.h), Act::CloseWindow(w.hwnd));
        ui.out.reveals.push(Reveal { of, at: of + 1, glyph: g::CLOSE, look: Look::Plain });
        preview(ui, w, card, player);
    }
}
/// Why its switches cannot be used.
pub fn silent(why: Silent) -> &'static str {
    match why {
        Silent::NoAnswer => tr("Discord does not answer"),
        Silent::Minimised => tr("Open Discord to reach its microphone"),
    }
}
/// The sign of a switch of Discord, and what a click does while it is off and on.
pub fn call_key(s: Switch) -> (char, [&'static str; 2]) {
    match s {
        Switch::Mute => (g::MIC, [tr("Mute the microphone"), tr("Unmute the microphone")]),
        Switch::Deafen => (g::HEADPHONES, [tr("Turn off the sound of Discord"), tr("Turn the sound of Discord back on")]),
    }
}
/// Mute and deafen in Discord. Their place is there from the start. As long as it does not say how they are, there is nothing
/// to press.
fn call_keys(ui: &mut Ui, keys: Rect) {
    let c = ui.c;
    let (window, voice) = match ui.st.discord {
        Some(Says::Voice(w, v)) => (w, Some(v)),
        Some(Says::Nothing(why)) => {
            let s = silent(why);
            let r = keys.inset(previews::EDGE, 0.0);
            return ui.part("silent", r, |ui| {
                let h = ui.p.height(s, 11.5, 400, r.w).min(r.h);
                ui.p.text(s, rect(r.x, r.cy() - h / 2.0, r.w, h + 1.0), smooth_compose::TextStyle { wrap: true, ..Ui::style(11.5, 400, c.dim, Align::Center) });
            });
        }
        None => (0, None),
    };
    let m = keys.center(80.0, 32.0);
    for (x, switch) in [(0.0, Switch::Mute), (48.0, Switch::Deafen)] {
        let (glyph, names) = call_key(switch);
        let r = rect(m.x + x, m.y, 32.0, 32.0);
        let on = voice.is_some_and(|v| v.on(switch));
        let ink = match voice {
            None => c.faint,
            Some(_) if on => c.bad,
            Some(_) => c.text,
        };
        // Always there, so that it only changes its colour.
        ui.plate(("off", switch), r, soft(r.h), c.bad.alpha(if on { 0.16 } else { 0.0 }));
        ui.part(("call", switch), r, |ui| {
            ui.p.icon(glyph, r, 16.0, ink);
            if on {
                ui.p.line((r.cx() - 7.5, r.cy() - 7.5), (r.cx() + 7.5, r.cy() + 7.5), 1.6, ink);
            }
        });
        if voice.is_some() {
            ui.spot(r, names[on as usize], soft(r.h), Act::Discord(window, switch, !on)).role = Role::Toggle(on);
        }
    }
}
/// The name of a window and what it looks like now.
fn preview(ui: &mut Ui, w: &Win, card: &Card, player: Option<&Player>) {
    let (c, app) = (ui.c, ui.st.owner.get(&w.hwnd).cloned());
    let mut h = card.name;
    if let Some(id) = &app {
        ui.picture(&IconRef::App(id.clone()), h.cut_left(16.0).center(16.0, 16.0));
        h.cut_left(7.0);
    }
    ui.p.text_fading(&w.title, h, Ui::style(12.5, 400, if w.minimized { c.dim } else { c.text }, Align::Left), 22.0);
    let (r, round) = (card.picture, inner(previews::CARD, previews::EDGE));
    ui.p.fill(r, round, c.card);
    // Around the picture and not on it: a live one lies on top of all this.
    ui.p.stroke(r.inset(-1.0, -1.0), outer(round, 1.0), 1.0, c.line);
    if !w.minimized {
        ui.out.thumbs.push((w.hwnd, r, round));
        return;
    }
    if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
        if r.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
            let side = (r.h - 24.0).min(104.0);
            let tint = music_color(ui.st);
            ui.p.fill_gradient(r, round, &[(0.0, tint.alpha(0.26)), (1.0, tint.alpha(0.08))], true);
            let wide = if ui.st.film() { (side * 16.0 / 9.0).min(r.w - 24.0) } else { side };
            ui.p.image(&cover.1, r.center(wide, if ui.st.film() { wide * 9.0 / 16.0 } else { side }), super::home::cover_round(&t.app, previews::PICTURE), 1.0);
            return;
        }
    }
    let Some(id) = app else { return };
    let side = 40.0f32.min(r.h - 8.0);
    if r.h >= 88.0 && r.w >= 90.0 {
        let a = r.center(r.w - 12.0, side + 24.0);
        ui.picture(&IconRef::App(id), rect(a.cx() - side / 2.0, a.y, side, side));
        ui.center(tr("Minimized"), rect(a.x, a.y + side + 7.0, a.w, 17.0), 11.5, 400, c.faint);
    } else {
        ui.picture(&IconRef::App(id), r.center(side, side));
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    if let What::Widget(i @ (Island::Memory | Island::Cpu)) = w {
        return programs::rows(ui, *i == Island::Memory);
    }
    if *w == What::Widget(Island::Ai) {
        return super::limits::body(ui);
    }
    if *w == What::Widget(Island::Discord) {
        return super::company::body(ui);
    }
    if *w == What::Widget(Island::Trumpet) {
        return super::trumpet::body(ui);
    }
    if *w == What::Widget(Island::Spaces) {
        return super::spaces::body(ui);
    }
    let st = ui.st;
    let mut a = ui.p.area();
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, CARD, 1.0),
                None => ui.p.fill(r, CARD, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, CARD, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1, size: (1280.0, 800.0) });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), title: String::new(), artist: String::new(), album: false, playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { docked: false, w: 1366.0, h: 768.0, monitor: 1, apps: 1, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        let players = std::mem::take(&mut st.players);
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.players = players;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }

    /// What can be pressed for a call in the preview of an app: name, window, on or off, and whether it is on now.
    fn pressed(st: &State, id: &str) -> Vec<(String, isize, Switch, bool, Role)> {
        let gfx = smooth_compose::Gfx::new().unwrap();
        let ctx = Ctx { docked: false, w: 1366.0, h: 768.0, monitor: 1, apps: 1, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let what = What::Windows(id.into());
        let (w, h) = size(st, ctx, &what);
        let mut spots = vec![];
        gfx.offscreen(w as u32, h as u32, 1.0, |p| {
            let mut ui = Ui::new(p, st, ctx);
            draw(&mut ui, &what);
            spots = ui.done().spots;
        })
        .unwrap();
        let below = spots.iter().find(|s| matches!(s.act, Act::Window(_))).unwrap().r.bottom();
        let calls = spots.into_iter().filter_map(|s| {
            let Act::Discord(window, switch, on) = s.act else { return None };
            assert!(s.r.y >= below && s.r.bottom() <= h && s.r.x >= 0.0 && s.r.right() <= w, "{:?} is not below the window", s.r);
            Some((s.label, window, switch, on, s.role))
        });
        calls.collect()
    }

    #[test]
    fn discord_can_be_muted_below_its_window_and_nothing_else_can() {
        crate::reel::on_stage();
        use smooth_core::voice::Voice;
        let mut st = example();
        let ctx = Ctx { docked: false, w: 1366.0, h: 768.0, monitor: 1, apps: 1, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        st.owner.insert(3, "Discord".into());
        st.wins.push(Win { hwnd: 3, exe: r"C:\L\DiscordPhoenix\app\Discord.exe".into(), aumid: "Discord".into(), ..st.wins[0].clone() });
        let tall = |st: &State| size(st, ctx, &What::Windows("Discord".into())).1;
        // Nothing is known yet: the place is kept, but there is nothing to press.
        assert_eq!(pressed(&st, "Discord"), []);
        let before = tall(&st);
        st.discord = Some(Says::Voice(3, Voice { muted: false, deafened: true }));
        let both = [("Mute the microphone".into(), 3, Switch::Mute, true, Role::Toggle(false)), ("Turn the sound of Discord back on".into(), 3, Switch::Deafen, false, Role::Toggle(true))];
        assert_eq!(pressed(&st, "Discord"), both);
        assert_eq!(tall(&st), before, "nothing grows when the answer comes");
        assert_eq!(pressed(&st, "Player"), [], "another app");
        for why in [Silent::NoAnswer, Silent::Minimised] {
            st.discord = Some(Says::Nothing(why));
            assert_eq!(pressed(&st, "Discord"), []);
            assert_eq!(tall(&st), before);
        }
        // What it plays keeps its own buttons, in a row of their own.
        st.players[1].app = "Discord".into();
        assert_eq!(tall(&st), before + TRANSPORT);
        st.wins[1].exe = "msedge.exe".into();
        assert_eq!(tall(&st), before, "another program keeps only those");
    }
}
