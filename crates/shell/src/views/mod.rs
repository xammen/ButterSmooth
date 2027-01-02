//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod arrivals;
pub mod ask;
pub mod band;
pub mod bar;
pub mod begin;
pub mod calendar;
pub mod chat;
pub mod clips;
pub mod company;
pub mod connect;
pub mod controls;
pub mod crop;
pub mod desk;
pub mod dictation;
pub mod emoji;
pub mod guise;
pub mod home;
pub mod inbox;
pub mod layouts;
pub mod level;
pub mod limits;
pub mod links;
pub mod lyrics;
pub mod mail;
pub mod menu;
pub mod mixer;
pub mod notes;
pub mod overview;
pub mod pins;
pub mod player;
pub mod programs;
pub mod quick;
pub mod report;
pub mod resume;
pub mod settings;
pub mod shoot;
pub mod signs;
pub mod sleeve;
pub mod small;
pub mod spaces;
pub mod spotify;
pub mod start;
pub mod switcher;
pub mod themes;
pub mod tiles;
pub mod timer;
pub mod toolbox;
pub mod trumpet;
pub mod tube;
pub mod tune;
pub mod update;
pub mod welcome;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui, MENU, PANEL};
use smooth_compose::painter::Shared;
use smooth_core::color::Palette;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    /// The language of the keyboard. No bit is left for it, so the screen time is painted along with it.
    pub const KEYBOARD: u32 = SCREEN;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const PLAYERS: u32 = 1 << 24;
    pub const POSITION: u32 = 1 << 25;
    /// What Spotify said.
    pub const SONGS: u32 = 1 << 26;
    /// Only where the widgets are, how large they are and what is in a hand. None of them has to be painted for that: those
    /// that look different then have another key or another size.
    pub const PLACES: u32 = 1 << 27;
    /// The numbers in the bar, each on its own: most of the time only one of them says something else than two seconds ago.
    pub const MEMORY: u32 = 1 << 28;
    pub const CPU: u32 = 1 << 29;
    pub const DISK: u32 = 1 << 30;
    pub const TRAFFIC: u32 = 1 << 31;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home if st.cal.big => tr("Calendar").into(),
        What::Home => tr("Clock panel").into(),
        What::Notes => tr("Notifications").into(),
        What::Timer => tr("Timer").into(),
        What::Mail => tr("Mail").into(),
        What::Player => tr("Music").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Chat => tr("Assistants").into(),
        What::Update if st.update.newer().is_some() => tr("New version").into(),
        What::Update => tr("What is new").into(),
        What::Quick(_) => tr("Control centre").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Desk => tr("Screens").into(),
        What::Welcome(n) => welcome::title_of(st, smooth_core::tour::Moment::from(*n)).into(),
        What::Asked => ask::title(st).into(),
        What::Switch | What::Overview => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::Places(who)) => trumpet::list_name(st, who.as_deref()),
        What::Menu(Menu::Keyboard) => tr("Keyboard language").into(),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Guise(_) => settings::island_name(smooth_core::config::Island::Toolbox).into(),
        What::Packet => st.update.tells().map_or(String::new(), |(a, b)| format!("{a}\n{b}")),
        What::Level => st.level.as_ref().map_or(String::new(), |l| st.app_name(&l.app)),
        What::Arrival(id) => st.arrivals.shelf.get(*id).map_or(tr("Downloads").into(), |a| smooth_core::arrivals::plain(&a.name)),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Music) => PILL | MEDIA | ICONS | VIEW,
        What::Island(I::Status) => PILL | UPDATE | TIMER | NOTES | ICONS | VIEW | CLOCK | AGENDA | LISTS | PRIVACY,
        What::Island(I::System) => PILL | VIEW | NET | SOUND | POWER | WEATHER | PRIVACY,
        What::Island(I::Tray) => TRAY | ICONS,
        What::Island(I::Parcel) => PLACES | ICONS,
        What::Island(I::Tools | I::Start) => VIEW,
        What::Island(I::Discord) => PLAYERS | CLOCK | APPS | VIEW,
        What::Island(I::ShowDesktop | I::Clips) => 0,
        What::Island(I::Keyboard) => KEYBOARD,
        What::Island(I::Chat | I::Toolbox) => VIEW,
        What::Island(I::Spaces) => LISTS,
        What::Island(I::Mail) => PILL | VIEW | CLOCK | PRIVACY,
        What::Island(I::Trumpet) => VIEW | SOUND | TRAY,
        What::Widget(I::Trumpet) => VIEW | SOUND | ICONS | EDIT,
        What::Widget(I::Spaces) => VIEW | LISTS | ICONS | EDIT | APPS,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory) => MEMORY,
        What::Island(I::Cpu) => CPU,
        What::Island(I::Disk) => DISK,
        What::Island(I::Network) => TRAFFIC,
        What::Widget(I::Memory | I::Cpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) => LIMITS | CLOCK | ICONS,
        What::Widget(I::Ai) => LIMITS | CLOCK | ICONS | VIEW,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(I::Discord) => PLAYERS | CLOCK | VIEW,
        What::Widget(_) => VIEW,
        What::Home => AGENDA | CLOCK | LISTS | EDIT | VIEW,
        What::Notes => NOTES | ICONS | CLOCK | VIEW | UPDATE,
        What::Timer => PILL | TIMER | AGENDA | LISTS | CLOCK | VIEW,
        What::Mail => VIEW | EDIT | ICONS | CLOCK,
        What::Player => MEDIA | POSITION | ICONS | VIEW | SONGS | EDIT | SOUND,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW | CLOCK | WALL | AGENDA | LISTS,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Chat => VIEW | EDIT | CLOCK,
        What::Update => UPDATE | VIEW,
        What::Switch | What::Overview => VIEW | ICONS | APPS,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER | CLOCK,
        What::Weather => WEATHER,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA,
        What::Carried(_) => APPS | ICONS,
        What::Menu(Menu::Places(_)) => VIEW | SOUND,
        What::Menu(Menu::Keyboard) => VIEW | KEYBOARD,
        What::Menu(_) => VIEW | PLACES,
        What::Tip(_) => 0,
        What::Packet => UPDATE,
        What::Level => ICONS,
        What::Desk => VIEW | ICONS,
        What::Settings(_) => VIEW | PLACES | EDIT | ICONS | UPDATE | SONGS | WALL,
        What::Arrival(_) => PLACES | ICONS,
        What::Guise(_) => VIEW,
        What::Welcome(_) => VIEW | PLACES | APPS | ICONS | WALL | CLOCK,
        What::Asked => VIEW | WALL,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The day that is chosen in the small
/// month is in neither: opening it only makes the panel taller.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces. Where a page moves part by part (`stages`), anything but `InPlace` only says
/// that this is another page, on which what belongs to no part is new as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list, with news on it.
    InPlace,
    /// The same panel, another list in it: the chrome stays.
    Content,
    /// Another panel. Unless its parts are known, the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        // The same page whatever the song: what is different on it turns into the next by itself (`fold.rs`).
        What::Island(I::Music) => (if st.plays() { "music" } else { "pins" }.into(), String::new()),
        What::Island(i) => (format!("{i:?}"), String::new()),
        // With a window less one row turns into the next.
        What::Switch if st.closing.lifted => (format!("switch{}", st.switch.len()), String::new()),
        // One sheet: another day has another plan on it, and the rest stays where it is.
        What::Home if st.cal.big => ("calendar".into(), calendar::key(st)),
        What::Home => ("home".into(), String::new()),
        What::Timer => (format!("timer{}", st.timer.is_some()), String::new()),
        What::Chat => chat::key(st),
        What::Mail => ("mail".into(), inbox::key(st)),
        What::Clips if st.emoji.on => ("clips".into(), "emojis".into()),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).is_empty()), String::new()),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), format!("{}", st.update.page)),
        What::Settings(Page::Music) => ("settings".into(), connect::key(st)),
        What::Settings(Page::Bar) if st.company.guide.is_some() => ("settings".into(), company::key(st)),
        What::Settings(Page::Crop) => ("settings".into(), crop::key(st)),
        What::Settings(Page::About) if st.report.is_some() => ("settings".into(), "Report".into()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        What::Player if st.web_guide.is_some() => (tube::key(st), String::new()),
        What::Player if st.lyrics.open => lyrics::key(st),
        What::Player if sleeve::shown(st) => (sleeve::key(st), String::new()),
        What::Player => spotify::key(st),
        What::Widget(I::Spaces) => (format!("{w:?}"), spaces::key(st).into()),
        // When a row leaves, the list closes up in one gentle change.
        // In another layout the same things have other places.
        What::Quick(_) => (format!("{w:?}"), format!("{:?}", st.cfg.look.controls)),
        What::Widget(I::Memory | I::Cpu) => (format!("{w:?}"), st.top.turn.to_string()),
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// The same for one screen: on each a widget can have another size, and can be there to be arranged.
pub fn key_on(st: &State, ctx: &Ctx, w: &What) -> Key {
    let mut k = key(st, w);
    if let What::Island(i) = w {
        let here = st.arranges(ctx.monitor);
        if let Some(g) = st.guest_on(ctx.monitor).filter(|_| *i == smooth_core::config::Island::Music) {
            return Key { shell: "guest".into(), content: resume::key(st, g) };
        }
        // The music has the same parts in every size: some come, some go, and the cover stays where it is.
        let parts = !here && *i == smooth_core::config::Island::Music && st.plays();
        k.shell += &format!("/{:?}{here}{}{}", (!parts).then(|| ctx.width(*i)), here && st.held == Some(*i), here && ctx.in_run(*i));
        if *i == smooth_core::config::Island::Status {
            // What goes on beside the clock comes and goes, and with it every place there gets another number.
            let chips: Vec<_> = bar::shown(st, *ctx).into_iter().map(|t| bar::about(st, t)).collect();
            k.content = format!("{chips:?}{:?}{}{}{}{:?}{}", ctx.room, st.awake.is_some(), st.volume_shown(), st.bell(), st.beside_clock(ctx.monitor), st.sign_on(ctx.monitor).is_some());
        }
        if *i == smooth_core::config::Island::System {
            k.content = format!("{}{}", st.volume_shown(), st.weather.is_some());
        }
        if *i == smooth_core::config::Island::Discord {
            k.content = bar::call_key(st);
        }
        if *i == smooth_core::config::Island::Toolbox {
            k.content = st.unfolds(ctx.monitor).to_string();
        }
        if *i == smooth_core::config::Island::Mail {
            // With a code it has one more place.
            k.content = ctx.code_by_mail(st).to_string();
        }
    }
    k
}
/// The longest line in a bubble that has more than one.
pub const TIP: f32 = 250.0;
/// `8.4`, as it is written here.
pub fn megabytes(n: f64) -> String {
    let s = format!("{n:.1}");
    if smooth_core::i18n::decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}
/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Guise(g) => guise::size(st, sh, ctx, *g),
        What::Home if st.cal.big => calendar::size(st, ctx),
        What::Home => home::size(st, ctx),
        What::Notes => notes::size(st, sh, ctx),
        What::Timer => timer::size(st, ctx),
        What::Mail => inbox::size(st, sh, ctx),
        What::Player if st.web_guide.is_some() => tube::size(st, sh, ctx),
        What::Player if st.lyrics.open => lyrics::size(st, ctx),
        What::Player if sleeve::shown(st) => sleeve::size(st, sh, ctx),
        What::Player => spotify::size(st, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(st, ctx),
        What::Chat => chat::size(st, sh, ctx),
        What::Update => update::size(st, sh, ctx),
        What::Switch => switcher::size(st, sh, ctx),
        What::Overview => overview::plan(st, ctx).size,
        What::Quick(q) => quick::size(st, ctx, *q),
        w if *w == crate::trumpet::PANEL => trumpet::size(st, ctx.h - 90.0),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(w) => widgets::carried(st, *w).map_or((0.0, 0.0), |c| (c.1.all.w, c.1.all.h)),
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) if t.contains('\n') => {
            let (a, b) = t.split_once('\n').unwrap();
            let wide = sh.measure(a, 12.5, 600, None).0.max(sh.measure(b, 12.0, 400, Some(TIP)).0);
            (wide.ceil() + 24.0, 32.0 + sh.measure(b, 12.0, 400, Some(TIP)).1.ceil())
        }
        What::Packet => update::tip_size(st, sh),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Level => level::SIZE,
        // It fills its window. This is for pictures of it.
        What::Settings(_) => (settings::W.min(ctx.w), settings::H.min(ctx.h)),
        What::Desk => desk::SIZE,
        What::Welcome(n) => welcome::size(st, ctx, *n),
        What::Asked => ask::size(st, sh, ctx),
        What::Arrival(_) => arrivals::HELD,
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do, or a tip in which only the figures are
/// other ones: how long something takes, how loud it is, how much there is of it.
pub fn flows(a: &What, b: &What) -> bool {
    let (What::Tip(a), What::Tip(b)) = (a, b) else { return false };
    let words = |t: &str| t.split(|c: char| c.is_ascii_digit() || matches!(c, ',' | '.')).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    swatch(a).is_some() && swatch(b).is_some() || a.contains(|c: char| c.is_ascii_digit()) && words(a) == words(b)
}
/// Whether what changes in it moves part by part. The music and the apps have ways of their own (`surface.rs`, `fold.rs`),
/// and what is shown while keys are held must be there at once.
pub fn stages(w: &What) -> bool {
    use smooth_core::config::Island;
    matches!(w, What::Island(Island::Status | Island::System | Island::Discord | Island::Spaces | Island::Mail | Island::Trumpet | Island::Toolbox | Island::Keyboard | Island::Parcel))
        || !matches!(w, What::Island(_) | What::Tip(_) | What::Level | What::Switch | What::Overview | What::Carried(_))
}
/// The same as it is now on one screen: whoever stands in the place of the music moves part by part.
pub fn staged(st: &State, ctx: &Ctx, w: &What) -> bool {
    stages(w) || *w == What::Island(smooth_core::config::Island::Music) && st.guest_on(ctx.monitor).is_some()
}
/// How a change on it shows. The settings are a window to read and work in, the others are small and come and go.
pub fn manner(m: smooth_motion::Motion, w: &What) -> smooth_motion::Manner {
    use smooth_motion::Register;
    // Below a notification that unfolds the others make room first, as in the bar.
    if matches!(w, What::Island(_) | What::Guise(_) | What::Notes) {
        return m.row();
    }
    let own = m.manner(if matches!(w, What::Settings(_)) { Register::Quiet } else { Register::Lively });
    // It is one with the bar, and all of that goes with one spring.
    if matches!(w, What::Welcome(_)) {
        return smooth_motion::Manner { glide: m.body(false), ..own };
    }
    own
}
/// Whether one is another page of the other, and not another panel in its place.
pub fn related(a: &What, b: &What) -> bool {
    a == b
        || matches!(
            (a, b),
            (What::Quick(_), What::Quick(_))
                | (What::Home, What::Mail)
                | (What::Mail, What::Home)
                | (What::Home, What::Timer)
                | (What::Timer, What::Home)
                | (What::Settings(_), What::Settings(_))
                | (What::Welcome(_), What::Welcome(_))
                | (What::Menu(_), What::Menu(_))
        )
}
/// Two panels that are full to their edges, and one of them much wider. One comes as the other goes, and the glass goes that far
/// without swinging back.
pub fn full(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Home, What::Clips) | (What::Clips, What::Home))
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
pub fn radius(c: &Palette, w: &What, h: f32) -> f32 {
    let bend = bend(c, w);
    match w {
        What::Guise(g) if g.is_below() => guise::PLATE,
        What::Island(_) | What::Guise(_) => (h / 2.0).min(24.0),
        What::Menu(_) => MENU + bend,
        What::Switch => switcher::round(h),
        What::Overview => overview::PANEL,
        What::Windows(_) => smooth_core::previews::GROUP,
        What::Carried(_) => smooth_core::previews::CARD,
        What::Tip(_) | What::Packet => 11.0,
        What::Level => h / 2.0,
        What::Arrival(_) => arrivals::HELD_ROUND.min(h / 2.0) + bend,
        // Windows rounds the corners of its windows.
        What::Settings(_) => 1.0,
        What::Welcome(_) => welcome::ROUND,
        w if *w == crate::trumpet::PANEL => trumpet::ROUND + bend,
        _ => PANEL + bend,
    }
}
/// How much rounder it is than usual. The bar is as round as it is high, and the live pictures of windows know only corners of
/// their own.
fn bend(c: &Palette, w: &What) -> f32 {
    match w {
        What::Island(_) | What::Guise(_) | What::Windows(_) | What::Carried(_) | What::Tip(_) | What::Packet | What::Switch | What::Overview => 0.0,
        _ => c.bend,
    }
}

pub fn draw(ui: &mut Ui, w: &What) {
    ui.p.bend = bend(&ui.c, w);
    if *w == What::Player {
        ui.out.steady = quick::steady(ui.st, w);
    }
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Guise(g) => guise::draw(ui, *g),
        What::Home if ui.st.cal.big => calendar::draw(ui),
        What::Home => home::draw(ui),
        What::Notes => notes::draw(ui),
        What::Timer => timer::draw(ui),
        What::Mail => inbox::draw(ui),
        What::Player if ui.st.web_guide.is_some() => tube::draw(ui),
        What::Player if ui.st.lyrics.open => lyrics::draw(ui),
        What::Player if sleeve::shown(ui.st) => sleeve::draw(ui),
        What::Player if ui.st.mini => spotify::draw(ui),
        What::Player if ui.st.large => player::draw(ui),
        What::Player => home::player(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Chat => chat::draw(ui),
        What::Update => update::draw(ui),
        What::Switch => switcher::draw(ui),
        What::Overview => overview::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Packet => update::tip(ui),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), smooth_core::inner(11.0, 7.0), c);
            }
            // A line of its own for what else there is to say.
            if let Some((t, more)) = t.split_once('\n') {
                let (mut a, c) = (a.inset(12.0, 8.0), ui.c);
                ui.text(t, a.cut_top(16.0), 12.5, 600, c.text);
                ui.para(more, a, 12.0, c.dim);
                return;
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Level => {}
        What::Settings(p) => settings::draw(ui, *p),
        What::Desk => desk::alone(ui),
        What::Welcome(n) => welcome::draw(ui, *n),
        What::Asked => ask::draw(ui),
        What::Arrival(id) => arrivals::draw(ui, *id),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    ui.p.bend = bend(&ui.c, w);
    match w {
        What::Home if ui.st.cal.big => calendar::body(ui),
        What::Home => home::body(ui),
        What::Notes => notes::body(ui),
        What::Mail => inbox::body(ui),
        What::Start => start::body(ui),
        What::Chat => chat::body(ui),
        What::Clips if ui.st.emoji.on => emoji::body(ui),
        What::Player if ui.st.web_guide.is_some() => {}
        What::Player if ui.st.lyrics.open => lyrics::body(ui),
        What::Player => spotify::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        What::Menu(Menu::Places(who)) => trumpet::list_body(ui, who.as_deref()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A tip that is read while its figures change does not go and come again.
    #[test]
    fn figures_change_where_they_stand() {
        let tip = |t: &str| What::Tip(t.into());
        assert!(flows(&tip("4,1 Mo sur 25,3"), &tip("12,9 Mo sur 25,3")) && flows(&tip("dans 10 min"), &tip("dans 9 min")) && flows(&tip("#ff0000"), &tip("#00ff00")));
        assert!(!flows(&tip("Terminal"), &tip("Notes")) && !flows(&tip("Notes"), &tip("Notes 2 fois")) && !flows(&tip("Notes"), &What::Packet));
    }
    /// A colour that is written down in a view stays the same in every theme, and is wrong in some. What lies on a picture
    /// or belongs to one says so on its line: `typed`.
    #[test]
    fn colours_come_from_the_theme() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let all = |d: std::path::PathBuf| std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path());
        let mut files: Vec<_> = all(dir.join("views")).flat_map(|f| if f.is_dir() { all(f).collect() } else { vec![f] }).collect();
        files.push(dir.join("ui.rs"));
        let mut found = vec![];
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let code = text.split("#[cfg(test)]\nmod tests").next().unwrap().replace("\r", "");
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap().to_string();
            for (n, l) in code.lines().enumerate() {
                let typed = ["rgb(0x", "Color::WHITE", "Color::BLACK", "from_hsl("].iter().any(|t| l.contains(t));
                if typed && !l.contains("typed") {
                    found.push(format!("{}:{}: {}", f.file_name().unwrap().to_string_lossy(), n + 1, l.trim()));
                }
            }
        }
        assert!(found.is_empty(), "{found:#?}");
    }
    #[test]
    fn only_players_show_elapsed_playback_time() {
        assert_ne!(topics(&What::Player) & topic::POSITION, 0);
        for view in [What::Home, What::Island(smooth_core::config::Island::Music), What::Windows(String::new()), What::Quick(Quick::Main)] {
            assert_eq!(topics(&view) & topic::POSITION, 0);
        }
    }
    #[test]
    fn a_widget_turns_its_page_only_where_its_size_changes() {
        use smooth_core::config::{Island, Width};
        let mut st = crate::render::demo(true, None, None);
        let (w, ctx) = (
            What::Island(Island::Memory),
            Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false },
        );
        let mut wide = ctx;
        wide.widths[Island::Memory as usize] = Width::Wide;
        let was = key_on(&st, &ctx, &w);
        assert_eq!(change(&was, &key_on(&st, &wide, &w)), Change::Page);
        assert_eq!(change(&key_on(&st, &ctx, &What::Island(Island::Cpu)), &key_on(&st, &wide, &What::Island(Island::Cpu))), Change::InPlace);
        // Arranging concerns one screen.
        st.arranging = Some(2);
        assert_eq!(change(&was, &key_on(&st, &ctx, &w)), Change::InPlace);
        st.arranging = Some(1);
        assert_eq!(change(&was, &key_on(&st, &ctx, &w)), Change::Page);
    }
    #[test]
    fn nothing_in_the_bar_is_painted_every_second() {
        use smooth_core::config::Island;
        for i in Island::ALL {
            assert_eq!(topics(&What::Island(*i)) & topic::POSITION, 0, "{i:?}");
        }
    }
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home);
        (st.cal.chosen, st.day) = (true, st.day.add(3));
        assert_eq!(change(&home, &key(&st, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Settings(Page::General)), &key(&st, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main)), &key(&st, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0)), &key(&st, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, &What::Settings(Page::General))), Change::Page);
    }
    #[test]
    fn the_buttons_of_the_music_stay_where_they_are() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        let track = |title: &str, playing| smooth_platform::media::Track {
            key: 1,
            app: "a".into(),
            title: title.into(),
            artist: String::new(),
            album: String::new(),
            cover: None,
            square: None,
            playing,
            position: 0.0,
            duration: 10.0,
            at: std::time::Instant::now(),
            rate: 1.0,
            can_next: true,
            can_prev: true,
            can_seek: true,
            repeat: None,
            shuffle: None,
            live: false,
            chosen: false,
            others: vec![],
        };
        let music = What::Island(smooth_core::config::Island::Music);
        st.track = Some(track("one", true));
        let here = key(&st, &music);
        st.controls = Some(crate::state::Controls { monitor: 1, w: 200.0, at: 1.0 });
        assert_eq!(change(&here, &key(&st, &music)), Change::InPlace);
        // The next song does not turn the page, and a pause does not give the place to something else.
        st.track = Some(track("two", false));
        assert!(st.plays() && st.controls_on(1).is_some() && st.controls_on(2).is_none());
        assert_eq!(change(&here, &key(&st, &music)), Change::InPlace);
        // Without music there is nothing to control.
        st.track = None;
        assert!(!st.plays() && st.controls_on(1).is_none());
    }
    #[test]
    fn a_complaint_about_a_field_does_not_move_the_page() {
        use smooth_core::guide::{Guide, Provider, Step, Trouble};
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        let mut at = |step, trouble| {
            let mut g = Guide::new(Provider::Gmail);
            g.go(step);
            g.trouble = trouble;
            st.guide = Some(g);
            key(&st, &What::Mail)
        };
        let first = at(Step::Address, None);
        let last = at(Step::AppPassword, None);
        assert_eq!(change(&first, &last), Change::Content);
        assert_eq!(change(&last, &at(Step::AppPassword, Some(Trouble::NoPassword))), Change::InPlace);
    }
}
