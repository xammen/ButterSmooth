//! Right-click menus.
use crate::jumps::Jump;
use crate::notes::Noting;
use crate::pins::Pin;
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Face, Island, Offers, Width};
use smooth_core::i18n::tr;
use smooth_core::jump::shorten;
use smooth_core::keyboard::Layout;
use smooth_core::music::Link;
use smooth_core::removal::{self, Remove};
use smooth_core::screens::Reach;
use smooth_core::spotify::{Ask, Playlist};
use smooth_core::stash::StashKind;
use smooth_core::trumpet::Wish;
use smooth_core::{inner, rect, Rect};
use smooth_platform::jumps::Go;
use smooth_platform::media::Cmd;
use std::rc::Rc;

/// The longest a note may get.
const NOTE: f32 = 150.0;
fn note(m: &Menu) -> f32 {
    // Two keyboards of one language may only differ at the end of their names.
    if *m == Menu::Keyboard {
        230.0
    } else {
        NOTE
    }
}

struct Item {
    glyph: char,
    label: String,
    /// What it shows now, on the right.
    note: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
const EDGE: f32 = 7.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// One of several to choose from, but not the chosen one.
const OTHER: char = '\u{a0}';

/// A mistake with the pins of Start can be taken back.
fn back(st: &State) -> Vec<Option<Item>> {
    let item = Item { glyph: g::REFRESH, label: tr("Undo").into(), note: keys("Ctrl + Z"), act: Act::Pins(Pin::Undo), bad: false };
    if st.pins.can_undo() {
        vec![None, Some(item)]
    } else {
        vec![]
    }
}
/// A file or a folder of the disk has its place among the apps as well.
fn pin(st: &State, path: &str) -> Option<Item> {
    let there = super::start::pinned(st).iter().any(|p| p == path);
    let (glyph, label) = if there { (g::UNPIN, tr("Unpin from Start")) } else { (g::PIN, tr("Pin to Start")) };
    Some(Item { glyph, label: label.into(), note: String::new(), act: Act::StartPin(path.into(), !there), bad: false })
}
pub(super) fn island_glyph(i: Island) -> char {
    match i {
        Island::Status => g::CLOCK,
        Island::System => g::WIFI[4],
        Island::Start => g::APPS,
        Island::Music => g::MUSIC,
        Island::Apps => g::APPS,
        Island::Memory => g::MEMORY,
        Island::Cpu => g::CPU,
        Island::Disk => g::DISK,
        Island::Network => g::NETWORK,
        Island::Ai => g::BOLT,
        Island::Github => g::CODE,
        Island::ScreenTime => g::SCREEN,
        Island::ShowDesktop => g::DESKTOP,
        Island::Chat => g::CHAT,
        Island::Clips => g::STASH,
        Island::Wallpaper => g::PICTURE,
        Island::Tray => g::MORE,
        Island::Discord => g::HEADPHONES,
        Island::Spaces => g::SPACES,
        Island::Mail => g::MAIL,
        Island::Trumpet => g::SPEAKER,
        Island::Keyboard => g::KEYBOARD,
        Island::Toolbox => g::TOOLBOX,
        Island::Tools => g::EDIT,
        Island::Parcel => g::FILE,
    }
}

/// What a widget can be joined with from its menu, and on which side: its neighbours, and for the clock what it goes well
/// with, wherever that is.
fn partners(st: &State, monitor: isize, w: Island) -> Vec<(Island, bool)> {
    let bar = st.row_on(monitor);
    let mut v: Vec<_> = [false, true].into_iter().filter_map(|right| Some((bar.neighbour(w, right)?, !right))).collect();
    if w == Island::Status {
        let near: Vec<_> = v.iter().map(|x| x.0).collect();
        v.extend([Island::Music, Island::Start].into_iter().filter(|i| !near.contains(i) && !bar.together(w, *i)).map(|i| (i, true)));
    }
    v
}

/// The ways to take a widget off: with more than one screen it is said from which.
fn hides(st: &State, monitor: isize, w: Island) -> Vec<(char, &'static str, Act)> {
    let bar = &st.cfg.bar;
    // Whoever shows it, apart from this screen.
    if !st.plugs.iter().any(|p| p.monitor != monitor && bar.on(&st.plugs, p.monitor) && st.row_on(p.monitor).has(w)) {
        return vec![(g::HIDE, tr("Remove from the bar"), Act::Row(Rc::new(move |r| r.take_off(w))))];
    }
    let (a, b) = (st.plugs.clone(), st.plugs.clone());
    let everywhere = Act::Set(Rc::new(move |c| c.bar.arrange(&a, monitor, Reach::Everywhere, |r| r.take_off(w))));
    if st.other_screen(monitor) {
        let here = Act::Set(Rc::new(move |c| c.bar.arrange(&b, monitor, Reach::Here, |r| r.take_off(w))));
        let mut v = vec![(g::HIDE, tr("Hide on this screen"), here)];
        // The main one keeps its music.
        v.extend((!w.fixed()).then(|| (g::SCREEN, tr("Hide everywhere"), everywhere)));
        v
    } else {
        vec![(g::HIDE, tr("Hide everywhere"), everywhere), (g::SCREEN, tr("Keep only on this screen"), Act::Set(Rc::new(move |c| c.bar.only_on(&b, monitor, w))))]
    }
}

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
/// What the wide music widget has on its right: a line that says so, and the two to choose from.
fn right_side(st: &State) -> Vec<Option<Item>> {
    let now = if st.cfg.music.pins.is_empty() { Offers::Songs } else { st.cfg.music.offers };
    let songs: Act = Act::Set(Rc::new(|c| c.music.offers = Offers::Songs));
    let title = Item { glyph: QUESTION, label: tr("Show on the right").into(), note: String::new(), act: Act::None, bad: false };
    let row = |is, label: &str, act| Some(Item { glyph: if now == is { g::CHECK } else { OTHER }, label: label.into(), note: String::new(), act, bad: false });
    vec![Some(title), row(Offers::Songs, tr("Next songs"), songs), row(Offers::Playlists, tr("Pinned playlists"), Act::ShowLists)]
}
/// The players that are there, if there is more than one: which of them the widget shows.
fn players(st: &State) -> Vec<Option<Item>> {
    use smooth_platform::media::Button;
    let Some(t) = st.track.as_ref().filter(|t| !t.others.is_empty()) else { return vec![] };
    let mark = |is| if is { g::CHECK } else { OTHER };
    let row = |glyph, label: String, note: &str, act| Some(Item { glyph, label, note: note.into(), act, bad: false });
    let mut v = vec![row(QUESTION, tr("Player to show").into(), "", Act::None), row(mark(!t.chosen), tr("Always the one that plays").into(), "", Act::Media(Cmd::Free))];
    v.push(row(mark(t.chosen), st.player_name(&t.app, &t.title), &t.title, Act::Media(Cmd::Choose(t.key))));
    v.extend(t.others.iter().map(|o| row(OTHER, st.player_name(&o.app, &o.title), &o.title, Act::Media(Cmd::Choose(o.key)))));
    if let Some(o) = t.others.iter().find(|o| o.playing && t.playing) {
        v.push(row(g::PAUSE, tr("Pause {}").replace("{}", &st.player_name(&o.app, &o.title)), "", Act::Media(Cmd::Preview(o.key, Button::Pause))));
    }
    v.push(None);
    v
}
/// The pages of Windows about what a widget shows. They come first in its menu, as they do in the taskbar.
fn at_windows(w: Island) -> Vec<(char, &'static str, &'static str)> {
    let network = (g::NETWORK, tr("Network settings"), "ms-settings:network");
    let sound = (g::SPEAKER, tr("Sound settings"), "ms-settings:sound");
    match w {
        Island::Status => vec![(g::CLOCK, tr("Date and time settings"), "ms-settings:dateandtime"), (g::BELL, tr("Notification settings"), "ms-settings:notifications")],
        Island::System => vec![network, sound],
        Island::Network => vec![network],
        Island::Trumpet => vec![sound],
        _ => vec![],
    }
}
/// What can be chosen for a widget of that screen.
#[cfg(test)]
pub fn says(st: &State, monitor: isize, i: Island) -> Vec<String> {
    items(st, monitor, &Menu::Bar(Some(i))).into_iter().flatten().map(|i| i.label).collect()
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), note: String::new(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), note: String::new(), act, bad: true });
    match m {
        // It opens from everywhere, and ending its program would end all of ButterSmooth.
        Menu::Window(h) => {
            let mut v: Vec<_> = vec![];
            for group in crate::frames::of_window(st, *h).into_iter().filter(|g| !g.is_empty()) {
                if !v.is_empty() {
                    v.push(None);
                }
                v.extend(group.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            }
            v
        }
        Menu::Wifi(ssid) => {
            use smooth_platform::net::Cmd;
            let Some(auto) = st.net.networks.iter().find(|w| w.ssid == *ssid).and_then(|w| w.auto) else { return vec![] };
            vec![
                i(if auto { g::CHECK } else { OTHER }, tr("Connect automatically"), Act::Network(Cmd::Auto(ssid.clone(), !auto))),
                bad(g::DELETE, tr("Forget this network"), Act::Network(Cmd::Forget(ssid.clone()))),
            ]
        }
        Menu::App(id) if id == SETTINGS => vec![i(g::CLOSE, tr("Close"), Act::CloseApp(id.clone()))],
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            if open && st.trumpet.running {
                v.push(i(g::HEADPHONES, tr("Play through"), Act::Open(What::Menu(Menu::Output(id.clone())))));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.extend(crate::frames::of_app(st, id, monitor).map(|(glyph, label, act)| i(glyph, label, act)));
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("Force quit"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        // Where an app is to be heard. Windows has no way to ask for that, so it is there with BetterTrumpet only.
        Menu::Output(id) => {
            let mut v = vec![i(QUESTION, tr("Play through"), Act::None)];
            let on = crate::trumpet::programs(st, id).and_then(|p| crate::trumpet::output(st, &p));
            let to = |d: &str| if on.is_some() { Act::Route(id.clone(), d.into()) } else { Act::None };
            v.extend(st.sound.devices.iter().map(|d| i(if on == Some(&d.id) { g::CHECK } else { OTHER }, &super::trumpet::said(st, d), to(&d.id))));
            let back = |k: &smooth_core::trumpet::Known| crate::trumpet::programs(st, id).is_some_and(|p| p.iter().any(|e| !k.moves(e, smooth_core::trumpet::DEFAULT).is_empty()));
            if st.trumpet.known().is_some_and(back) {
                v.push(i(g::RESTART, tr("The same as in Windows"), to(smooth_core::trumpet::DEFAULT)));
            }
            if on.is_none() {
                v.truncate(1);
                v.push(i(OTHER, tr("No sound right now"), Act::None));
            }
            v
        }
        // It has a look of its own, see `trumpet::list`.
        Menu::Places(_) => vec![],
        Menu::Preset(name) => vec![i(QUESTION, name, Act::None), bad(g::DELETE, tr("Remove"), Act::Trumpet(Wish::Delete(name.clone())))],
        Menu::Presets => {
            let all = st.trumpet.known().into_iter().flat_map(|k| &k.presets);
            all.map(|p| i(if p.last { g::CHECK } else { OTHER }, &p.name, Act::Trumpet(Wish::Apply(p.name.clone())))).collect()
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            if st.board().home(id).is_some() {
                v.push(i(g::FOLDER, tr("Take out of the folder"), Act::Pins(Pin::Out(id.clone()))));
            }
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.extend(back(st));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Folder(id) => {
            let mut v = vec![i(g::FOLDER, if st.pins.open == Some(*id) { tr("Close") } else { tr("Open") }, Act::Pins(Pin::Open(*id)))];
            v.extend([i(g::EDIT, tr("Rename"), Act::Pins(Pin::Rename(*id))), i(g::CLOSE, tr("Dissolve"), Act::Pins(Pin::Dissolve(*id)))]);
            v.extend(back(st));
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), note: String::new(), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![
                i(g::WINDOW, tr("Open"), Act::Url(path.clone())),
                i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())),
                i(g::COPY, tr("Copy the path"), Act::Copy(path.clone())),
                None,
                pin(st, path),
            ]
        }
        Menu::Back(id) => vec![i(g::EDIT, tr("Crop again"), Act::Back(crate::backs::Back::Recut(id.clone()))), None, bad(g::DELETE, tr("Remove"), Act::Back(crate::backs::Back::Remove(id.clone())))],
        Menu::Bar(who) => {
            let mut v: Vec<_> = who.map(at_windows).unwrap_or_default().into_iter().map(|(glyph, label, page)| i(glyph, label, Act::Url(page.into()))).collect();
            if !v.is_empty() {
                v.push(None);
            }
            v.extend([if st.arranges(monitor) { i(g::CHECK, tr("Done"), Act::Arrange(false)) } else { i(g::EDIT, tr("Arrange widgets"), Act::Arrange(true)) }, None]);
            if let Some(w) = who.filter(|w| *w != Island::Tools) {
                let sizes = st.cfg.widths(w);
                let size = |w| match w {
                    Width::Compact => tr("Compact size"),
                    Width::Normal => tr("Normal size"),
                    Width::Wide => tr("Wide size"),
                };
                for s in sizes.iter().copied().filter(|_| sizes.len() > 1) {
                    v.push(i(if st.width_on(monitor, w) == s { g::CHECK } else { OTHER }, size(s), Act::Row(Rc::new(move |r| r.size(w, s)))));
                }
                if !st.keeps(monitor, w) {
                    v.extend(hides(st, monitor, w).into_iter().map(|(glyph, says, act)| i(glyph, says, act)));
                }
                if v.last().is_some_and(|l| l.is_some()) {
                    v.push(None);
                }
                for (to, right) in partners(st, monitor, w) {
                    let name = tr("Join with {}").replace("{}", super::settings::island_name(to));
                    v.push(i(g::LINK, &name, Act::Row(Rc::new(move |r| r.join(w, to, right)))));
                }
                if st.row_on(monitor).is_joined(w) {
                    v.push(i(g::CLOSE, tr("Separate"), Act::Row(Rc::new(move |r| r.separate(w)))));
                }
                if v.last().is_some_and(|l| l.is_some()) {
                    v.push(None);
                }
                if w == Island::Mail && !st.cfg.mail.accounts.is_empty() {
                    v.extend([i(g::REFRESH, tr("Refresh"), Act::Post(crate::post::Post::Refresh)), None]);
                }
                if w == Island::Trumpet {
                    let at = v.len();
                    if crate::trumpet::settings(st) {
                        v.push(i(g::SETTINGS, tr("Settings of BetterTrumpet"), Act::TrumpetSettings));
                    }
                    if crate::trumpet::mixer(st) {
                        v.push(i(g::QUEUE, tr("Open the mixer of BetterTrumpet"), Act::TrumpetMixer));
                    }
                    if !crate::trumpet::awake(st) && crate::trumpet::installed(st).is_some() {
                        v.push(i(g::WINDOW, tr("Start BetterTrumpet"), Act::StartTrumpet));
                    }
                    if v.len() > at {
                        v.push(None);
                    }
                }
                if w == Island::Music {
                    v.extend(players(st));
                    if st.track.is_some() {
                        if st.tube() {
                            v.push(i(g::LINK, &super::player::open(st), Act::ShowPlayer));
                        }
                        v.push(i(g::MUSIC, tr("Show the lyrics"), Act::Lyrics(Lyric::Open(true))));
                        if st.cfg.music.lyrics {
                            v.push(i(if st.cfg.music.lyrics_bar { g::CHECK } else { OTHER }, tr("Lyrics on the bar"), Act::Set(Rc::new(|c| c.music.lyrics_bar ^= true))));
                        }
                        v.push(None);
                    }
                }
                if let (Island::Music, Width::Wide, Some(how)) = (w, st.width_on(monitor, w), st.track.as_ref().and_then(|t| t.repeat)) {
                    // It has no button there, or the title would have less room.
                    let (glyph, says) = super::bar::repeat(Some(how));
                    v.extend([i(glyph, says, Act::Media(Cmd::Repeat)), None]);
                }
                if w == Island::Music && st.width_on(monitor, w) == Width::Wide && st.music.link == Link::On {
                    v.extend(right_side(st));
                    v.push(None);
                }
            }
            if st.other_screen(monitor) && !st.cfg.bar.follows(&st.plugs, monitor) {
                let plugs = st.plugs.clone();
                v.extend([i(g::RESTART, tr("Like the main screen"), Act::Set(Rc::new(move |c| c.bar.follow(&plugs, monitor)))), None]);
            }
            if st.update.newer().is_some() {
                v.extend([i(g::DOWNLOAD, tr("Update ButterSmooth"), Act::Open(What::Update)), None]);
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("Choose what is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
            ]);
            // Who points at a widget wants something of that widget. The end of the program is behind the empty part of the bar.
            // Islands have nothing between them to point at.
            if who.is_none() || !st.cfg.bar.dock() {
                v.extend([i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer), None, i(g::CLOSE, tr("Quit"), Act::Quit)]);
            }
            v
        }
        Menu::Offer(uri, title) => {
            let title = Item { glyph: QUESTION, label: title.clone(), note: String::new(), act: Act::None, bad: false };
            let mut v = vec![Some(title), None];
            let place = st.up_next.iter().position(|n| n.as_ref().is_some_and(|n| n.uri == *uri));
            let pin = st.cfg.music.pins.iter().find(|p| p.uri == *uri);
            if let Some(ask) = pin.map(|_| Ask::Play { context: uri.clone(), from: None }).or(place.map(|n| Ask::Jump(uri.clone(), n))) {
                v.push(i(g::PLAY, tr("Play"), Act::Song(ask)));
            }
            if !smooth_core::tube::ours(uri) {
                v.push(i(g::LINK, tr("Open in Spotify"), Act::SongShow(uri.clone())));
            }
            if let Some(p) = pin {
                let list = Playlist { uri: p.uri.clone(), name: p.name.clone(), cover: None };
                v.push(i(g::UNPIN, tr("Unpin from the bar"), Act::PinList(list)));
            }
            v.push(None);
            v.extend(right_side(st));
            v
        }
        Menu::Add => {
            let title = |t: &str| Some(Item { glyph: QUESTION, label: t.into(), note: String::new(), act: Act::None, bad: false });
            let mut missing = st.row_on(monitor).missing();
            missing.retain(|w| *w != Island::Keyboard || crate::keyboard::several(st));
            let mut v = vec![title(if missing.is_empty() { tr("Everything is on the bar") } else { tr("Add to the bar") })];
            v.extend(missing.into_iter().map(|w| {
                let act = match w {
                    // Without a chosen icon there would be nothing to see.
                    Island::Tray if st.cfg.bar.tray_pins.is_empty() => Act::Open(What::Quick(Quick::Tray)),
                    _ => Act::Row(Rc::new(move |r| r.add(w))),
                };
                let note = match w {
                    // Nobody measures while nobody shows it.
                    Island::Memory | Island::Cpu | Island::Disk | Island::Network if st.stats.mem_total == 0 => String::new(),
                    Island::Memory => super::bar::percent(st.stats.mem_used as f32 / st.stats.mem_total as f32),
                    Island::Network | Island::Ai => String::new(),
                    w => super::bar::detail(st, w),
                };
                Some(Item { glyph: island_glyph(w), label: super::settings::island_name(w).into(), note, act, bad: false })
            }));
            v
        }
        Menu::Keyboard => {
            let now = &st.keyboard;
            let row = |l: &Layout| Some(Item { glyph: if l.id == now.id { g::CHECK } else { OTHER }, label: l.name.clone(), note: l.keyboard().into(), act: Act::Keyboard(l.id), bad: false });
            let mut v: Vec<_> = now.layouts.iter().map(row).collect();
            v.extend([None, i(g::SETTINGS, tr("Language settings"), Act::Url("ms-settings:regionlanguage".into()))]);
            v
        }
        Menu::Note(id) => {
            let Some(n) = st.note(*id) else { return vec![] };
            let mut v = vec![i(QUESTION, &shorten(&st.note_app(n), LETTERS), Act::None)];
            if st.muted(n) {
                let all = &st.cfg.alerts.muted;
                let who = if all.contains(&n.aumid) { n.aumid.clone() } else { st.sender(n) };
                v.push(i(g::BELL, tr("Show its notifications again"), Act::Noting(Noting::Unmute(who))));
            } else {
                v.push(i(g::MUTE, tr("Mute this app"), Act::Noting(Noting::Mute(*id))));
            }
            v.push(i(g::CLOSE, tr("Dismiss"), Act::NoteDismiss(*id)));
            if super::notes::alike(st, *id).len() > 1 {
                v.push(i(g::DELETE, tr("Clear all its notifications"), Act::Noting(Noting::Clear(*id))));
            }
            v.extend([None, i(g::SETTINGS, tr("Notification settings"), Act::Open(What::Settings(Page::Alerts)))]);
            v
        }
        Menu::More => {
            let mut v = vec![
                i(g::SPACES, tr("Workspaces"), Act::Open(crate::spaces::PANEL)),
                i(g::REFRESH, tr("Pick up where I left off"), crate::resume::again()),
                i(g::SCREEN, tr("Screen time"), Act::Open(What::Widget(Island::ScreenTime))),
                i(g::BELL, tr("Notifications"), Act::Open(What::Notes)),
                None,
                i(g::PICTURE, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
                i(g::DOWNLOAD, tr("Downloads"), Act::Url("shell:Downloads".into())),
            ];
            if !st.arrivals.shelf.items.is_empty() {
                v.push(i(g::FILE, tr("Finished downloads"), Act::Open(What::Menu(Menu::Arrivals))));
            }
            v
        }
        Menu::Arrival(id) => {
            use crate::arrivals::Arriving;
            let Some(a) = st.arrivals.shelf.get(*id) else { return vec![] };
            vec![
                i(g::WINDOW, tr("Open"), Act::Arrival(Arriving::Open(*id))),
                i(g::FOLDER, tr("Show in folder"), Act::Reveal(a.path.clone())),
                i(g::COPY, tr("Copy"), Act::Arrival(Arriving::Copy(*id))),
                None,
                i(g::HIDE, tr("Remove from here"), Act::Arrival(Arriving::Hide(*id))),
                bad(g::DELETE, tr("Move to the Recycle Bin"), Act::Arrival(Arriving::Bin(*id))),
            ]
        }
        // All of them, and the way to each without a pointer.
        Menu::Arrivals => {
            use crate::arrivals::Arriving;
            let one = |a: &smooth_core::arrivals::Arrival| i(g::FILE, &smooth_core::arrivals::plain(&a.name), Act::Open(What::Menu(Menu::Arrival(a.id))));
            let mut v: Vec<_> = st.arrivals.shelf.items.iter().take(8).map(one).collect();
            let any = !v.is_empty();
            v.extend(any.then_some(None));
            v.push(i(g::FOLDER, tr("Open folder"), Act::Arrival(Arriving::Folder)));
            v.extend(any.then(|| i(g::HIDE, tr("Remove all"), Act::Arrival(Arriving::Clear))));
            v
        }
        Menu::Tools => {
            let mut v = vec![];
            for group in crate::tools::at_hand(st) {
                v.extend(group.into_iter().map(|(glyph, label, act)| i(glyph, &label, act)));
                v.push(None);
            }
            // Locking has a key everybody knows, and a button in Start. The rest is one group here.
            v.extend(items(st, monitor, &Menu::Power).into_iter().filter(|i| i.as_ref().is_some_and(|i| !matches!(i.act, Act::Session(Session::Lock)))));
            v
        }
        Menu::Power => {
            let row = |can: bool, glyph, label, s| can.then(|| i(glyph, label, Act::Session(s)));
            let can = st.can;
            let rows = [
                // From another computer this is how one leaves, and nobody over there could wake this one up again.
                row(can.remote, g::SCREEN, tr("Close the remote connection"), Session::Disconnect),
                row(true, g::LOCK, tr("Lock"), Session::Lock),
                row(can.sleep && !can.remote, g::MOON, tr("Sleep"), Session::Sleep),
                row(can.hibernate && !can.remote, g::HIBERNATE, tr("Hibernate"), Session::Hibernate),
                row(can.switch, g::PERSON, tr("Switch user"), Session::SwitchUser),
                row(true, g::SIGN_OUT, tr("Sign out"), Session::SignOut),
                Some(None),
                row(can.update, g::RESTART, tr("Update and restart"), Session::UpdateRestart),
                row(true, g::RESTART, tr("Restart"), Session::Restart),
                row(can.update, g::POWER, tr("Update and shut down"), Session::UpdateShutDown),
                row(true, g::POWER, tr("Shut down"), Session::ShutDown),
            ];
            rows.into_iter().flatten().collect()
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("Force quit"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Packet => {
            let sign = st.update.sign();
            let first = match sign {
                Some(Sign::News) => i(g::DOWNLOAD, tr("See what is new"), Act::Open(What::Update)),
                Some(Sign::Loading(_)) => i(g::CLOSE, tr("Cancel the update"), Act::Packet),
                Some(Sign::Held) => i(g::RESTART, tr("Restart the bar"), Act::Packet),
                _ => i(g::DOWNLOAD, tr("Update now"), Act::Packet),
            };
            let mut v = vec![first];
            if sign == Some(Sign::Offer) {
                v.push(i(g::SEARCH, tr("See what is new"), Act::Open(What::Update)));
            }
            v.extend([None, i(g::CLOSE, tr("Hide until the next version"), Act::HushPacket)]);
            v
        }
        Menu::Face => {
            let face = |f: Face| (f, super::layouts::face_name(f));
            let mut v: Vec<_> =
                crate::clock::offered().into_iter().map(face).map(|(f, name)| i(if st.cfg.home.face == f { g::CHECK } else { OTHER }, name, Act::Set(Rc::new(move |c| c.home.face = f)))).collect();
            v.extend([None, i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Home)))]);
            v
        }
        Menu::Music(t) => super::spotify::choices(st, t).into_iter().map(|c| c.and_then(|(glyph, label, act)| i(if matches!(act, Act::None) { OTHER } else { glyph }, &label, act))).collect(),
        // On one of several selected ones it is about all of them.
        Menu::Stash(id) if st.picked.len() > 1 && st.picked.contains(id) => {
            let all = st.picked.iter().all(|id| st.stash.get(*id).is_some_and(|i| i.pinned));
            let mut v = vec![];
            if st.stash.joined(&st.picked).is_some() {
                v.extend([i(g::PASTE, tr("Paste"), Act::PickPaste), i(g::COPY, tr("Copy"), Act::PickCopy)]);
            }
            v.extend([
                i(if all { g::UNPIN } else { g::PIN }, if all { tr("Unpin") } else { tr("Keep") }, Act::PickPin),
                i(g::CLOSE, tr("Deselect"), Act::PickNone),
                None,
                bad(g::DELETE, tr("Delete"), Act::PickDelete),
            ]);
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) => {
                    v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into()))));
                    v.extend(x.veil.as_ref().map(|w| if w.lifted { i(g::HIDE, tr("Hide"), Act::StashSee(x.id)) } else { i(g::EYE, tr("Show"), Act::StashSee(x.id)) }));
                    if x.veil.is_some() {
                        v.push(i(g::TEXT, tr("This is not a password"), Act::StashSecret(x.id, false)));
                    } else if st.cfg.feeds.mask {
                        v.push(i(g::HIDE, tr("Hide it like a password"), Act::StashSecret(x.id, true)));
                    }
                }
                StashKind::Image(p) => {
                    if let Some((_, id)) = st.shoot.drafts.iter().find(|d| d.0 == *p) {
                        v.push(i(g::EDIT, tr("Go on drawing"), Act::Shoot(crate::shoot::Shooting::Resume(*id))));
                    }
                    v.extend([
                        i(g::WINDOW, tr("Open"), Act::Url(p.clone())),
                        i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())),
                        i(g::TEXT, tr("Copy the text"), Act::StashRead(x.id)),
                        i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone())),
                    ])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

enum Row {
    Line,
    /// What the ones below it are, said quietly.
    Head(String),
    /// Something the app itself has to offer.
    Jump(Rc<Jump>),
    Item(Box<Item>),
}
impl Row {
    fn high(&self) -> f32 {
        match self {
            Row::Line => GAP,
            Row::Head(_) => HEAD,
            Row::Jump(_) => JUMP,
            Row::Item(_) => ROW,
        }
    }
}
const HEAD: f32 = 25.0;
const JUMP: f32 = 31.0;
/// So many letters of a name are shown, and the middle is left out where it has more.
const LETTERS: usize = 40;

/// What the menu of an app consists of, with its shortcuts on the side that is away from the bar: they come a moment later, and nothing
/// that was there before moves.
fn rows(st: &State, ctx: Ctx, m: &Menu) -> Vec<Row> {
    let mut ours = items(st, ctx.monitor, m);
    let mut jumps = match m {
        Menu::App(id) => st.jumps.as_ref().filter(|j| j.app == *id).map(|j| j.sections.clone()).unwrap_or_default(),
        _ => vec![],
    };
    // An app that has a task for it knows better what a new window is.
    let twice = |i: &Option<Item>| i.as_ref().is_some_and(|i| matches!(i.act, Act::NewWindow(_)) && jumps.iter().flat_map(|s| &s.1).any(|j| j.title.to_lowercase() == i.label.to_lowercase()));
    ours.retain(|i| !twice(i));
    if *m == Menu::Tools {
        // On a small screen the first ones give way from the end: the search finds them too.
        let high = |v: &[Option<Item>]| v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>();
        while ours.first().is_some_and(|i| i.is_some()) && high(&ours) > ctx.h - 2.0 * EDGE - 84.0 {
            let n = ours.iter().position(|i| i.is_none()).unwrap_or(1);
            ours.remove(n - 1);
        }
        if ours.first().is_some_and(|i| i.is_none()) {
            ours.remove(0);
        }
    }
    let ours: Vec<Row> = ours.into_iter().map(|i| i.map_or(Row::Line, |i| Row::Item(i.into()))).collect();
    // On a small screen the files give way first, those at the end before the others.
    let tall = |s: &Vec<(String, Vec<Rc<Jump>>)>| s.iter().map(|s| HEAD + s.1.len() as f32 * JUMP).sum::<f32>();
    let room = ctx.h - 2.0 * EDGE - GAP - 84.0 - ours.iter().map(Row::high).sum::<f32>();
    while !jumps.is_empty() && tall(&jumps) > room {
        let n = jumps.iter().rposition(|s| s.1.iter().any(|j| matches!(j.go, Go::File(_)))).unwrap_or(jumps.len() - 1);
        jumps[n].1.pop();
        jumps.retain(|s| !s.1.is_empty());
    }
    if jumps.is_empty() {
        return ours;
    }
    let more = jumps.into_iter().flat_map(|(head, all)| std::iter::once(Row::Head(head)).chain(all.into_iter().map(Row::Jump)));
    if st.cfg.bar.edge == Edge::Bottom {
        more.chain([Row::Line]).chain(ours).collect()
    } else {
        ours.into_iter().chain([Row::Line]).chain(more).collect()
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if let Menu::Places(who) = m {
        return super::trumpet::list_size(st, sh, who.as_deref());
    }
    let rows = rows(st, ctx, m);
    let v: Vec<&Item> = rows.iter().filter_map(|r| if let Row::Item(i) = r { Some(&**i) } else { None }).collect();
    let w = v.iter().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let jumps = rows.iter().filter_map(|r| if let Row::Jump(j) = r { Some(sh.measure(&shorten(&j.title, LETTERS), 13.0, 400, None).0) } else { None });
    let w = w.chain(jumps).fold(120.0, f32::max).min(320.0);
    // All notes in one column, clear of the longest name.
    let notes = v.iter().map(|i| sh.measure(&i.note, 12.5, 400, None).0).fold(0.0, f32::max).min(note(m));
    let w = w + if notes > 0.0 { notes + 22.0 } else { 0.0 };
    (w.ceil() + 68.0, rows.iter().map(Row::high).sum::<f32>() + 2.0 * EDGE)
}

fn jump(ui: &mut Ui, m: &Menu, j: &Rc<Jump>, r: Rect) {
    let Menu::App(app) = m else { return };
    let c = ui.c;
    // Two files may have the same name.
    let whole = if let Go::File(path) = &j.go { path.clone() } else { String::new() };
    ui.begin(("jump", &j.title, &whole), r);
    let s = ui.spot(r, &j.title, inner(MENU, EDGE), Act::Jump(app.clone(), j.clone()));
    s.help = whole;
    let mut q = r.inset(11.0, 0.0);
    let at = q.cut_left(16.0);
    match &j.icon {
        Some(b) => ui.p.image_fit(b, at.center(16.0, 16.0), 1.0),
        None => ui.p.icon(if matches!(j.go, Go::File(_)) { g::FILE } else { g::WINDOW }, at, 14.0, c.dim),
    }
    q.cut_left(12.0);
    ui.text(&shorten(&j.title, LETTERS), q, 13.0, 400, c.text);
    ui.end();
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    if let Menu::Places(who) = m {
        return super::trumpet::list(ui, who.as_deref());
    }
    let c = ui.c;
    ui.out.place.0 = matches!(m, Menu::Uninstall(_)).into();
    let mut a = ui.p.area().inset(EDGE, EDGE);
    for row in rows(ui.st, ui.ctx, m) {
        let r = a.cut_top(row.high());
        let i = match row {
            Row::Item(i) => *i,
            Row::Line => {
                ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
                continue;
            }
            Row::Head(name) => {
                ui.part(("head", &name), r, |ui| ui.text(&name, rect(r.x + 11.0, r.y + 4.0, r.w - 22.0, 18.0), 11.5, 600, c.faint));
                continue;
            }
            Row::Jump(j) => {
                jump(ui, m, &j, r);
                continue;
            }
        };
        ui.begin(&i.label, r);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            ui.end();
            continue;
        }
        ui.spot(r, &i.label, inner(MENU, EDGE), i.act).detail = i.note.clone();
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let at = q.cut_left(16.0);
        if i.glyph != OTHER {
            ui.p.icon(i.glyph, at, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
        if !i.note.is_empty() {
            let w = (ui.p.measure(&i.note, 12.5, 400).ceil() + 1.0).min(note(m));
            ui.right(&i.note, rect(q.right() - w, q.y, w, q.h), 12.5, 400, c.faint);
        }
        ui.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(edge: Edge, h: f32, task: &str) -> Vec<String> {
        let mut st = crate::render::demo(true, None, None);
        st.cfg.bar.edge = edge;
        let mut made = crate::render::made_jumps();
        let tasks = made.sections.last_mut().unwrap();
        tasks.1[0] = Rc::new(Jump { title: task.into(), icon: None, go: Go::Link(Default::default()) });
        st.jumps = Some(made);
        let ctx = Ctx { docked: false, apps: 9, monitor: 1, w: 1400.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let rows = rows(&st, ctx, &Menu::App("Notes".into()));
        assert!(rows.iter().map(Row::high).sum::<f32>() < h, "it does not fit");
        // Another app has nothing of this.
        assert!(!super::rows(&st, ctx, &Menu::App("Other".into())).iter().any(|r| matches!(r, Row::Jump(_) | Row::Head(_))));
        let name = |r: &Row| match r {
            Row::Line => "-".into(),
            Row::Head(h) => format!("# {h}"),
            Row::Jump(j) => format!("> {}", j.title),
            Row::Item(i) => i.label.clone(),
        };
        rows.iter().map(name).collect()
    }
    #[test]
    fn what_an_app_offers_is_on_the_far_side_of_the_menu() {
        smooth_core::i18n::set_language("en");
        let low = all(Edge::Bottom, 900.0, "Something");
        assert_eq!(low[..3], ["# Recently opened", "> Shopping list.txt", "> Budget for the trip to Iceland, final version.xlsx"]);
        assert!(low[5..9] == ["# Tasks", "> Something", "> New list", "-"] && low[9] == "New window", "{low:?}");
        let high = all(Edge::Top, 900.0, "Something");
        assert_eq!((&high[0], &high[high.len() - 1]), (&low[9], &low[7]));
        // It is not there twice, however it is written.
        let once = all(Edge::Bottom, 900.0, "New Window");
        assert!(once.contains(&"> New Window".into()) && !once.contains(&"New window".into()));
    }
    #[test]
    fn a_widget_leads_to_its_page_in_windows_first() {
        let mut st = crate::render::demo(true, None, None);
        st.cfg.bar.style = smooth_core::config::BarStyle::Dock;
        let all = |w| items(&st, 1, &Menu::Bar(w)).into_iter().map(|i| i.map(|i| i.act)).collect::<Vec<_>>();
        for (w, pages) in [(Island::Status, ["dateandtime", "notifications"]), (Island::System, ["network", "sound"])] {
            let v = all(Some(w));
            assert!(pages.iter().zip(&v).all(|(p, a)| matches!(a, Some(Act::Url(u)) if u.strip_prefix("ms-settings:") == Some(p))) && v[2].is_none());
            assert!(!v.iter().any(|a| matches!(a, Some(Act::Quit | Act::RestartExplorer))));
        }
        let v = all(None);
        assert!(matches!(v[0], Some(Act::Arrange(_))));
        assert!(matches!(v.last(), Some(Some(Act::Quit))) && v.iter().any(|a| matches!(a, Some(Act::RestartExplorer))));
    }
    #[test]
    fn who_sits_far_away_disconnects_and_does_not_send_it_to_sleep() {
        smooth_core::i18n::set_language("en");
        let mut st = crate::render::demo(true, None, None);
        let mut of = |can| {
            st.can = can;
            items(&st, 1, &Menu::Power).into_iter().flatten().map(|i| i.label).collect::<Vec<_>>()
        };
        use smooth_platform::util::session::Can;
        let all = Can { sleep: true, hibernate: true, ..Default::default() };
        assert_eq!(of(all), ["Lock", "Sleep", "Hibernate", "Sign out", "Restart", "Shut down"]);
        assert_eq!(of(Can { switch: true, ..all })[3..5], ["Switch user", "Sign out"]);
        assert_eq!(of(Can { remote: true, ..all }), ["Close the remote connection", "Lock", "Sign out", "Restart", "Shut down"]);
    }
    #[test]
    fn the_tools_on_the_start_button_are_few_and_fit() {
        smooth_core::i18n::set_language("en");
        let mut st = crate::render::demo(true, None, None);
        st.can = smooth_platform::util::session::Can { sleep: true, hibernate: true, update: true, ..Default::default() };
        let of = |st: &State, h: f32| {
            let ctx = Ctx { docked: false, apps: 9, monitor: 1, w: 1400.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
            let v = rows(st, ctx, &Menu::Tools);
            assert!(v.iter().map(Row::high).sum::<f32>() + 2.0 * EDGE + 84.0 <= h, "it does not fit into {h}");
            assert!(matches!((v.first(), v.last()), (Some(Row::Item(_)), Some(Row::Item(_)))));
            v.into_iter().filter_map(|r| if let Row::Item(i) = r { Some(i) } else { None }).collect::<Vec<_>>()
        };
        let all = of(&st, 900.0);
        assert!(all.iter().all(|i| !matches!(i.act, Act::Tool(usize::MAX, _))), "a tool with another name");
        assert_eq!(all[0].label, "Installed apps");
        assert_eq!(all.last().unwrap().label, "Shut down");
        assert!(all.len() <= 16 && all.iter().all(|i| i.label != "Lock"));
        // What ends the day stays, however small the screen is.
        let few = of(&st, 560.0);
        assert!(few.len() < all.len() && few.iter().any(|i| i.label == "Update and shut down"));
        // Without the terminal there is the console every Windows has.
        st.apps.clear();
        assert!(of(&st, 900.0).iter().any(|i| i.label == "PowerShell (administrator)"));
        st.apps = vec![smooth_platform::apps::App { id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(), ..Default::default() }];
        assert!(of(&st, 900.0).iter().any(|i| matches!(&i.act, Act::Admin(id) if id.starts_with("Microsoft.WindowsTerminal_"))));
    }
    #[test]
    fn files_make_way_before_tasks_on_a_small_screen() {
        smooth_core::i18n::set_language("en");
        let small = all(Edge::Bottom, 560.0, "Something");
        let n = |v: &[String], what: &str| v.iter().filter(|r| r.starts_with(what)).count();
        assert!(small.contains(&"> New list".into()) && n(&small, ">") < 6, "{small:?}");
        let none = all(Edge::Bottom, 440.0, "Something");
        assert_eq!((n(&none, ">"), n(&none, "#"), n(&none, "New window")), (0, 0, 1), "{none:?}");
    }
}
