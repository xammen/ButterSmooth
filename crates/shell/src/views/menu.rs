//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Face, Island, Offers, Width};
use smooth_core::i18n::tr;
use smooth_core::music::Link;
use smooth_core::removal::{self, Remove};
use smooth_core::screens::Reach;
use smooth_core::spotify::{Ask, Playlist};
use smooth_core::stash::StashKind;
use smooth_core::trumpet::Wish;
use smooth_core::{inner, rect};
use smooth_platform::media::Cmd;
use std::rc::Rc;

/// The longest a note may get.
const NOTE: f32 = 150.0;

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

fn island_glyph(i: Island) -> char {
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
        Island::Tools => g::EDIT,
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
/// What can be chosen for a widget of that screen.
#[cfg(test)]
pub fn says(st: &State, monitor: isize, i: Island) -> Vec<String> {
    items(st, monitor, &Menu::Bar(Some(i))).into_iter().flatten().map(|i| i.label).collect()
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), note: String::new(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), note: String::new(), act, bad: true });
    match m {
        // It opens from everywhere, and ending its program would end all of Smooth.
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
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), note: String::new(), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Back(id) => vec![i(g::EDIT, tr("Crop again"), Act::Back(crate::backs::Back::Recut(id.clone()))), None, bad(g::DELETE, tr("Remove"), Act::Back(crate::backs::Back::Remove(id.clone())))],
        Menu::Bar(who) => {
            let mut v = vec![if st.arranges(monitor) { i(g::CHECK, tr("Done"), Act::Arrange(false)) } else { i(g::EDIT, tr("Arrange widgets"), Act::Arrange(true)) }, None];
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
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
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
            let missing = st.row_on(monitor).missing();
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
        Menu::More => vec![
            i(g::SPACES, tr("Workspaces"), Act::Open(crate::spaces::PANEL)),
            i(g::REFRESH, tr("Pick up where I left off"), crate::resume::again()),
            i(g::SCREEN, tr("Screen time"), Act::Open(What::Widget(Island::ScreenTime))),
            i(g::BELL, tr("Notifications"), Act::Open(What::Notes)),
            None,
            i(g::PICTURE, tr("Screenshot"), Act::Url("ms-screenclip:".into())),
            i(g::DOWNLOAD, tr("Downloads"), Act::Url("shell:Downloads".into())),
        ],
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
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
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => v.extend([
                    i(g::WINDOW, tr("Open"), Act::Url(p.clone())),
                    i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())),
                    i(g::TEXT, tr("Copy the text"), Act::StashRead(x.id)),
                    i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone())),
                ]),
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

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if let Menu::Places(who) = m {
        return super::trumpet::list_size(st, sh, who.as_deref());
    }
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    // All notes in one column, clear of the longest name.
    let notes = v.iter().flatten().map(|i| sh.measure(&i.note, 12.5, 400, None).0).fold(0.0, f32::max).min(NOTE);
    let w = w + if notes > 0.0 { notes + 22.0 } else { 0.0 };
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 2.0 * EDGE)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    if let Menu::Places(who) = m {
        return super::trumpet::list(ui, who.as_deref());
    }
    let c = ui.c;
    ui.out.place.0 = matches!(m, Menu::Uninstall(_)).into();
    let mut a = ui.p.area().inset(EDGE, EDGE);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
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
            let w = (ui.p.measure(&i.note, 12.5, 400).ceil() + 1.0).min(NOTE);
            ui.right(&i.note, rect(q.right() - w, q.y, w, q.h), 12.5, 400, c.faint);
        }
        ui.end();
    }
}
