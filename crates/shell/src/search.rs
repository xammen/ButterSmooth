//! What typing in Start finds.
use crate::calendar::Diary;
use crate::chat::Chatting;
use crate::spaces::Spacing;
use crate::state::*;
use crate::tools;
use crate::ui::g;
use smooth_core::chat::{self, Maker};
use smooth_core::i18n::{self, tr};
use smooth_core::removal::Remove;
use smooth_core::search::{self, Name, Query, SURE};
use smooth_core::{calc, quickadd};
use smooth_platform::apps::App;
use smooth_platform::files::Hit as Found;
use std::cell::RefCell;
use std::collections::HashMap;

/// Pages of Windows settings people look for: the name, what else they are called, the address, and what the list of Windows calls
/// them after `SettingsPage`.
const PAGES: &[(&str, &str, &str, &str, char)] = &[
    ("Display", "monitor;screen;écran;résolution;luminosité;brightness", "ms-settings:display", "PCSystemDisplay", g::SCREEN),
    ("Sound", "volume;audio;speakers;haut-parleurs;microphone", "ms-settings:sound", "Audio", g::SPEAKER),
    ("Bluetooth and devices", "casque;headphones;appareils", "ms-settings:bluetooth", "PCSystemDevices", g::BLUETOOTH),
    ("Wi-Fi", "wireless;wlan;sans fil", "ms-settings:network-wifi", "NetworkWiFi", g::WIFI[4]),
    ("Network and internet", "ethernet;vpn;proxy;connexion internet;adresse ip", "ms-settings:network", "GroupNetwork", g::NETWORK),
    ("Wallpaper", "background;fond d'écran;arrière-plan", "ms-settings:personalization-background", "Background", g::PICTURE),
    ("Colours", "colors;dark mode;mode sombre;thème;theme", "ms-settings:personalization-colors", "Colors", g::BRUSH),
    ("Installed apps", "uninstall;désinstaller;programmes;programs", "ms-settings:appsfeatures", "InstalledApps", g::APPS),
    ("Default apps", "navigateur par défaut;default browser", "ms-settings:defaultapps", "AppsDefaults", g::APPS),
    ("Startup apps", "démarrage;autostart;startup", "ms-settings:startupapps", "Startup", g::APPS),
    ("Windows Update", "mises à jour;updates", "ms-settings:windowsupdate", "RestoreMusUpdate", g::RESTART),
    ("Power and sleep", "battery;batterie;veille;alimentation;hibernation", "ms-settings:powersleep", "PowerAndBattery", g::POWER),
    ("Storage", "disk space;espace disque;stockage", "ms-settings:storagesense", "StorageSenseStorageOverview", g::DISK),
    ("Mouse", "touchpad;pavé tactile;curseur;cursor", "ms-settings:mousetouchpad", "PCSystemDeviceSettings", g::SETTINGS),
    ("Keyboard", "clavier", "ms-settings:easeofaccess-keyboard", "EaseOfAccessKeyboard", g::KEYBOARD),
    ("Language and region", "langue;pays;country", "ms-settings:regionlanguage", "TimeRegionLanguage", g::GLOBE),
    ("Date and time", "heure;time zone;fuseau horaire", "ms-settings:dateandtime", "TimeRegionDateTime", g::CLOCK),
    ("Printers and scanners", "imprimante;scanner", "ms-settings:printers", "DevicesPrinters", g::FILE),
    ("Accounts", "compte;profile picture;photo de profil", "ms-settings:yourinfo", "AccountsPicture", g::PERSON),
    ("Privacy and security", "confidentialité;permissions;autorisations", "ms-settings:privacy", "GroupPrivacy", g::SHIELD),
    ("Windows Security", "antivirus;defender;firewall;pare-feu", "windowsdefender:", "WindowsDefender", g::SHIELD),
    ("Night light", "blue light;lumière bleue", "ms-settings:nightlight", "", g::NIGHT),
    ("Taskbar", "barre des tâches", "ms-settings:taskbar", "Taskbar", g::APPS),
    ("About this PC", "version;système;system info;nom du pc;pc name;specs", "ms-settings:about", "About", g::INFO),
];

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let mut v = vec![];
    let start = crate::views::start::pinned(st).iter().any(|p| p == id);
    v.push(if start { (g::UNPIN, tr("Unpin from Start"), Act::StartPin(id.into(), false)) } else { (g::PIN, tr("Pin to Start"), Act::StartPin(id.into(), true)) });
    let bar = st.pins().iter().any(|p| p == id);
    v.push(if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) });
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
fn file_hit(f: &Found, score: i32) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), score);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

/// What ButterSmooth does itself, and what else that is called.
const COMMANDS: [(&str, &str, char); 30] = [
    ("Settings", "preferences;options;préférences", g::SETTINGS),
    ("Lock", "verrouiller", g::LOCK),
    ("Sleep", "suspend;mettre en veille", g::MOON),
    ("Hibernate", "hibernation;suspend to disk;veille prolongée;ruhezustand;hibernar;hibernación;hibernação;ibernazione;ibernare;hibernacja;hibernuj;гибернация;休眠", g::HIBERNATE),
    ("Update and restart", "windows update;mettre à jour", g::RESTART),
    ("Update and shut down", "windows update;mettre à jour", g::POWER),
    ("Restart", "reboot;relancer", g::RESTART),
    ("Shut down", "power off;turn off;arrêter;éteindre", g::POWER),
    ("Sign out", "log off;log out;déconnexion", g::SIGN_OUT),
    ("Switch user", "change user;other account;autre compte;autre utilisateur", g::PERSON),
    ("Close the remote connection", "disconnect;remote desktop;rdp;bureau à distance", g::SCREEN),
    ("Focus", "pomodoro", g::FOCUS),
    ("Control centre", "quick settings;paramètres rapides", g::SETTINGS),
    ("Screenshot", "snip;copie d'écran;print screen", g::PICTURE),
    ("Clipboard", "copier coller;copy paste", g::STASH),
    ("Emojis", "emoji;smiley;smileys;émoji;émojis", '\u{E76E}'),
    ("Keep the screen on until I stop it", "awake;caffeine;stay on;no sleep;screen on;écran allumé;ne pas éteindre;empêcher la veille", g::CUP),
    ("Keep the screen on for an hour", "awake;caffeine;stay on;no sleep;screen on;écran allumé;ne pas éteindre;empêcher la veille", g::CUP),
    ("Let the screen go dark as usual", "awake;caffeine;screen off;écran allumé;veille", g::CUP),
    ("Mail", "inbox;courrier;boîte de réception", g::MAIL),
    ("Screen time", "usage;temps passé", g::SCREEN),
    ("Colour picker", "color picker;pipette", g::PICKER),
    ("Task Manager", "taskmgr;processes;processus", g::SPEED),
    ("Weather", "forecast;prévisions", g::SUN),
    ("Assistants", "claude;chatgpt;gemini;chat;ai;ia", g::CHAT),
    ("Workspaces", "spaces;layouts;espaces de travail", g::SPACES),
    ("Save what is open as a workspace", "new workspace;nouvel espace", g::SPACES),
    ("Switch windows", "alt tab;alt+tab;windows of this screen;fenêtres de cet écran", g::KEYBOARD),
    ("Report a bug", "feedback;issue;problem;crash;plantage;problème", g::EDIT),
    ("Pick up where I left off", "restore windows;reopen;reprendre;rouvrir", g::REFRESH),
];
fn command(name: &str) -> Act {
    match name {
        "Lock" => Act::Session(Session::Lock),
        "Sleep" => Act::Session(Session::Sleep),
        "Hibernate" => Act::Session(Session::Hibernate),
        "Update and restart" => Act::Session(Session::UpdateRestart),
        "Update and shut down" => Act::Session(Session::UpdateShutDown),
        "Restart" => Act::Session(Session::Restart),
        "Shut down" => Act::Session(Session::ShutDown),
        "Sign out" => Act::Session(Session::SignOut),
        "Switch user" => Act::Session(Session::SwitchUser),
        "Close the remote connection" => Act::Session(Session::Disconnect),
        "Focus" => Act::Focus,
        "Control centre" => Act::Open(What::Quick(Quick::Main)),
        "Screenshot" => Act::Url("ms-screenclip:".into()),
        "Clipboard" => Act::Open(What::Clips),
        "Emojis" => Act::Emoji(crate::emoji::Emojing::Open),
        "Keep the screen on until I stop it" => Act::Awake(crate::awake::Waking::Stay),
        "Keep the screen on for an hour" => Act::Awake(crate::awake::Waking::Hour),
        "Let the screen go dark as usual" => Act::Awake(crate::awake::Waking::Off),
        "Mail" => Act::Open(What::Mail),
        "Screen time" => Act::Open(What::Widget(smooth_core::config::Island::ScreenTime)),
        "Colour picker" => Act::ColorPicker,
        "Task Manager" => Act::Url("taskmgr.exe".into()),
        "Weather" => Act::Open(What::Weather),
        "Assistants" => Act::Open(What::Chat),
        "Workspaces" => Act::Open(crate::spaces::PANEL),
        "Save what is open as a workspace" => Act::Space(Spacing::New),
        "Switch windows" => Act::Open(What::Settings(Page::Keys)),
        "Report a bug" => Act::Report(crate::report::Reporting::Start),
        "Pick up where I left off" => crate::resume::again(),
        _ => Act::Open(What::Settings(Page::General)),
    }
}

/// Names that have been made ready to be compared. There are hundreds, and they are the same for every key.
#[derive(Default)]
struct Ready {
    texts: HashMap<&'static str, Name>,
    /// The name an app had, that name, and what its program is called.
    apps: HashMap<String, (String, Name, Option<Name>)>,
}
thread_local!(static READY: RefCell<Ready> = RefCell::default());

impl Ready {
    fn text(&mut self, q: &Query, t: &'static str) -> Option<i32> {
        q.score(self.texts.entry(t).or_insert_with(|| Name::new(t)))
    }
    /// Something of ours: by its name in the language in use, in English, or as people call it.
    fn ours(&mut self, q: &Query, en: &'static str, called: &'static str) -> Option<i32> {
        let mut of = |t: &'static str| self.text(q, t);
        let named = of(tr(en)).max(of(en));
        let called = called.split(';').filter(|c| !c.is_empty()).filter_map(&mut of).filter(|s| *s >= SURE).max();
        named.max(called.map(|s| s / 2 + 60))
    }
    fn app(&mut self, q: &Query, a: &App) -> Option<i32> {
        if self.apps.get(&a.id).is_none_or(|x| x.0 != a.name) {
            let other = program(a).filter(|p| !p.eq_ignore_ascii_case(&a.name)).map(|p| Name::new(&p));
            self.apps.insert(a.id.clone(), (a.name.clone(), Name::new(&a.name), other));
        }
        let (_, name, other) = &self.apps[&a.id];
        q.score(name).max(other.as_ref().and_then(|o| q.score(o)).filter(|s| *s >= SURE).map(|s| s - 150))
    }
}
/// What the program of an app is called: "regedit" is the Registry Editor in every language, and "notepad" the one of Windows.
fn program(a: &App) -> Option<String> {
    if a.target.to_lowercase().ends_with(".exe") {
        return Some(smooth_platform::util::file_stem(&a.target));
    }
    let package = a.id.split_once('!')?.0.split('_').next()?.rsplit('.').next()?;
    let own = ["Microsoft", "Windows", "MS"].iter().find_map(|p| package.strip_prefix(p)).unwrap_or(package);
    (own.len() > 2).then(|| own.to_string())
}

/// So many results are kept. There is room for fewer, and the rest is there when one of them goes.
const KEPT: usize = 2 * crate::views::start::ROWS;

/// Everything that can be answered at once. What the index of Windows has to say arrives later, in `st.files`.
pub fn results(st: &State, typed: &str) -> Vec<Hit> {
    let typed = typed.trim();
    if typed.is_empty() {
        return vec![];
    }
    /// To put a result together takes longer than to compare it, and most of them are never seen.
    enum Of<'a> {
        App(&'a App),
        File(&'a Found),
        Hit(Box<Hit>),
    }
    let q = Query::new(typed);
    let mut v: Vec<(i32, usize, Of)> = vec![];
    let done = |h: Hit| (h.score, h.title.len(), Of::Hit(Box::new(h)));
    let comma = smooth_platform::util::decimal_comma();
    if let Some(d) = smooth_core::date::typed(typed, smooth_platform::util::day_first()) {
        // Nobody takes days from a year.
        v.push(done(hit(&i18n::capital(&i18n::long_date(d)), &d.y.to_string(), IconRef::Glyph(g::CALENDAR), tr("Calendar"), Act::Cal(Diary::Show(d)), 1500)));
    } else if let Some(x) = calc::eval(typed, comma, smooth_platform::util::thousands_dot()) {
        // Copied with a point it would be a date for a spreadsheet there.
        let s = if comma { calc::show(x).replace('.', ",") } else { calc::show(x) };
        v.push(done(hit(&s, typed, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1500)));
    }
    if let Some(s) = quickadd::timer(typed) {
        v.push(done(hit(&format!("{} {}", tr("Timer"), smooth_core::i18n::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 1490)));
    }
    if let Some((name, url)) = search::shortcut(typed) {
        let rest = typed.split_whitespace().skip(1).collect::<Vec<_>>().join(" ");
        v.push(done(hit(&format!("{name}: {rest}"), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950)));
    }
    let habits = if st.cfg.search.habits { st.habits.lifts(typed) } else { HashMap::new() };
    let lift = |what: &str| habits.get(what).copied().unwrap_or(0);
    READY.with_borrow_mut(|ready| {
        if ready.apps.len() > 2 * st.apps.len() + 64 {
            ready.apps.clear();
        }
        let mut as_tool = HashMap::new();
        for found in tools::find(st, &q, typed, |t| ready.text(&q, t), lift) {
            match found {
                tools::Found::App(a, s) => _ = as_tool.insert(&a.id, s),
                tools::Found::Tool(h) => v.push(done(*h)),
            }
        }
        for a in &st.apps {
            if let Some(s) = ready.app(&q, a).max(as_tool.get(&a.id).copied()) {
                // Something already open or often used is more likely to be meant.
                let open = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
                let usual = if st.cfg.search.habits { st.usual.get(&a.id).copied().unwrap_or(0) } else { 0 };
                v.push((s + open + usual + lift(&a.id), a.name.len(), Of::App(a)));
            }
        }
        for (name, called, glyph) in COMMANDS {
            if st.awake.is_none() && matches!(command(name), Act::Awake(crate::awake::Waking::Off)) {
                continue;
            }
            let there = match name {
                "Weather" => st.weather.is_some(),
                "Pick up where I left off" => st.left_off(),
                "Sleep" => st.can.sleep && !st.can.remote,
                "Hibernate" => st.can.hibernate && !st.can.remote,
                "Switch user" => st.can.switch,
                "Close the remote connection" => st.can.remote,
                "Update and restart" | "Update and shut down" => st.can.update,
                _ => true,
            };
            if !there {
                continue;
            }
            if let Some(s) = ready.ours(&q, name, called) {
                v.push(done(hit(tr(name), smooth_core::NAME, IconRef::Glyph(glyph), tr("Command"), command(name), s - 30)));
            }
        }
        let mut shown = vec![];
        for (name, called, url, page, glyph) in PAGES.iter().chain(tools::PAGES).filter(|p| tools::page_there(st, p.0)) {
            if let Some(s) = ready.ours(&q, name, called) {
                shown.push(*page);
                v.push(done(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), tr("Settings"), Act::Url(url.to_string()), s - 45 + lift(url))));
            }
        }
        // Files and the web want a place too.
        let mut left = 4;
        for (s, x) in st.settings.find(&q, 24) {
            let page = x.page.trim_start_matches("SettingsPage");
            if left > 0 && !(x.whole && shown.contains(&page)) {
                left -= 1;
                shown.extend(x.whole.then_some(page));
                v.push(done(hit(&x.name, tr("Windows settings"), IconRef::Glyph(g::SETTINGS), tr("Settings"), Act::Setting(x.page.clone()), s + lift(&x.page))));
            }
        }
    });
    // Also by what they all are: whoever types the word wants to see them.
    let what = [tr("Workspace"), "workspace", "espace de travail"].iter().filter_map(|w| q.score(&Name::new(w))).max().filter(|s| *s >= SURE && typed.chars().count() >= 3);
    for s in &st.spaces.all {
        if let Some(score) = q.score(&Name::new(&s.name)).map(|s| s + 20).max(what.map(|w| w / 2)) {
            let mut h = hit(
                &s.name,
                &st.apps_of(&s.what).into_iter().map(|a| a.1).collect::<Vec<_>>().join(", "),
                IconRef::Glyph(crate::views::spaces::sign(s.sign).0),
                tr("Workspace"),
                Act::Space(Spacing::Open(s.id)),
                score,
            );
            h.more = vec![(g::REFRESH, tr("Save what is open now in it"), Act::Space(Spacing::Update(s.id))), (g::EDIT, tr("Change"), Act::Space(Spacing::Rename(s.id)))];
            v.push(done(h));
        }
    }
    v.extend(crate::trumpet::hits(st, typed).into_iter().map(done));
    if typed.chars().count() >= 3 {
        for w in &st.wins {
            if let Some(s) = q.score(&Name::new(&w.title)).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(done(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70)));
            }
        }
    }
    if st.cfg.search.files && typed.chars().count() >= 2 {
        let mut seen: Vec<&str> = vec![];
        let near = st.near.iter().filter(|n| n.place || st.cfg.search.recent).map(|n| (&n.hit, n.lift));
        for (f, more) in near.chain(st.files.hits.iter().map(|f| (f, 0))) {
            let Some(s) = q.score(&Name::new(&f.name)) else { continue };
            if !seen.iter().any(|p| p.eq_ignore_ascii_case(&f.path)) {
                seen.push(&f.path);
                v.push((s - 90 + more, f.name.len(), Of::File(f)));
            }
        }
    }
    if let Some(u) = search::as_url(typed) {
        v.push(done(hit(typed, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 1480)));
    }
    // Only those that are known to answer are offered.
    let ask = |m: Maker, what: &str, score| hit(&tr("Ask {}").replace("{}", m.name()), what, IconRef::Glyph(g::CHAT), tr("Assistants"), Act::Chat(Chatting::Hand(m, what.into())), score);
    let called = chat::called(typed).filter(|(m, what)| !what.is_empty() && st.chat.answered(&st.cfg.chat, *m));
    if let Some((m, what)) = called {
        v.push(done(ask(m, what, 1495)));
    }
    let asked = st.chat.who(&st.cfg.chat).filter(|m| called.is_none() && typed.chars().count() > 2 && st.chat.answered(&st.cfg.chat, *m)).map(|m| ask(m, typed, 40));
    // Who has never asked anybody finds the way there, below everything else and only for a question.
    let never = st.chat.who(&st.cfg.chat).is_none() && (chat::asks(typed) || chat::called(typed).is_some_and(|c| !c.1.is_empty()));
    let what = chat::called(typed).map_or(typed, |c| c.1);
    let asked =
        asked.or_else(|| never.then(|| hit(tr("Ask an AI"), typed, IconRef::Glyph(g::CHAT), tr("Assistants"), Act::Chat(Chatting::Begin(if what.is_empty() { typed } else { what }.into())), 40)));
    let e = st.cfg.search.engine;
    let web = hit(typed, &tr("Search with {}").replace("{}", e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(typed)), 40);
    v.sort_by_key(|(s, len, _)| (-s, *len));
    // The web comes last. What is less alike than that is not worth a line.
    v.retain(|x| x.0 > 40);
    v.truncate(KEPT - 2);
    let make = |(s, _, of): (i32, usize, Of)| match of {
        Of::App(a) => app_hit(st, &a.id, s),
        Of::File(f) => file_hit(f, s),
        Of::Hit(h) => *h,
    };
    // A question goes to somebody who answers it, a word rather to the web.
    let (first, last) = if chat::asks(typed) && !never { (asked, Some(web)) } else { (Some(web), asked) };
    v.into_iter().map(make).chain(first).chain(last).collect()
}
/// The name a result is remembered by when it is chosen: apps and settings of Windows. What is typed to find anything
/// else, the web above all, is nobody's business and is not written down.
pub fn habit(h: &Hit) -> Option<&str> {
    match &h.act {
        Act::Launch(id) | Act::Setting(id) => Some(id),
        Act::Tool(i, _) => Some(tools::key(*i)),
        Act::Url(u) if u.starts_with("ms-settings:") => Some(u),
        _ => None,
    }
}
/// The same question after there is more to answer it with. What was at the top and fits stays there, and what was selected
/// stays selected: Enter may be on its way already.
pub fn refresh(st: &State, typed: &str) -> (Vec<Hit>, usize) {
    let mut v = results(st, typed);
    let same = |a: &Hit, b: &Hit| a.title == b.title && a.sub == b.sub && a.kind == b.kind;
    if let Some(top) = st.results.first().filter(|t| t.score >= SURE) {
        if let Some(i) = v.iter().position(|h| same(h, top)) {
            v[..=i].rotate_right(1);
        }
    }
    let at = st.results.get(st.selected).filter(|_| st.selected > 0).and_then(|s| v.iter().take(crate::views::start::ROWS).position(|h| same(h, s)));
    (v, at.unwrap_or(0))
}
/// Whether the last answer of the index holds the answer to this, too: more letters of the same name can only leave fewer.
pub fn answered(st: &State, typed: &str) -> bool {
    let (f, q) = (&st.files, Query::new(typed));
    f.query == typed || f.all && !f.query.is_empty() && typed.starts_with(&f.query) && f.hits.iter().any(|h| q.score(&Name::new(&h.name)).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| smooth_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("2026 - 12 - 29"), "1985");
        for typed in ["2026-12-29", "29/12/2026"] {
            let all = results(&st, typed);
            assert_eq!((all[0].title.as_str(), all[0].sub.as_str()), ("Tuesday, December 29", "2026"));
            assert!(matches!(all[0].act, Act::Cal(Diary::Show(d)) if d.key() == "2026-12-29"));
            assert!(!all.iter().any(|h| h.kind == "Result"));
        }
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("minuteur 10"), "Timer 10m");
        assert_eq!(first("таймер 10"), "Timer 10m");
        assert_eq!(first("таймер 1ч 30м"), "Timer 1h 30m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn a_page_of_windows_is_there_once() {
        let mut st = state();
        let s = |name: &str, page: &str, whole| search::Setting { name: name.into(), words: "PC info".into(), page: page.into(), whole };
        st.settings = search::Catalog::new(vec![s("About your PC", "SettingsPageAbout", true), s("Rename your PC", "SettingsPageAbout", false), s("About your PC again", "SettingsPageAbout", true)]);
        let titles = |q: &str| results(&st, q).into_iter().filter(|h| h.kind == tr("Settings")).map(|h| h.title).collect::<Vec<_>>();
        assert_eq!(titles("about"), ["About this PC"]);
        assert_eq!(titles("about your pc"), ["About this PC"]);
        assert_eq!(titles("pc info"), ["About your PC", "Rename your PC"]);
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::StartPin(id, x) if id == "notepad" && *x == on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.start_pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().chain(tools::PAGES).map(|p| p.0.to_string()).chain(tools::names()).chain(COMMANDS.iter().map(|c| c.0.to_string())).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !smooth_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn an_assistant_is_offered_once_it_can_answer() {
        use smooth_core::chat::{Maker, Model};
        let mut st = state();
        let rows = |st: &State, q: &str| results(st, q).iter().map(|h| h.act.clone()).collect::<Vec<_>>();
        let asks = |a: &Act| matches!(a, Act::Chat(Chatting::Hand(..)));
        assert!(!rows(&st, "ask claude why the sky is blue").iter().any(asks), "nobody is set up");
        // They are shown the way there, once and after the web, and only for something one would ask.
        let begins = |a: &Act| matches!(a, Act::Chat(Chatting::Begin(_)));
        let v = rows(&st, "why is the sky blue ?");
        assert!(matches!(v.last(), Some(Act::Chat(Chatting::Begin(what))) if what == "why is the sky blue ?") && v.iter().filter(|a| begins(a)).count() == 1);
        assert!(matches!(rows(&st, "ask claude why").last(), Some(Act::Chat(Chatting::Begin(what))) if what == "why"));
        assert!(!rows(&st, "notep").iter().any(begins));
        let site = &mut st.chat.sites[Maker::Claude as usize];
        (site.key, site.models) = (true, Some(Ok(vec![Model { id: "a".into(), name: "A".into(), first: true, ..Default::default() }])));
        assert!(!rows(&st, "why is the sky blue ?").iter().any(begins));
        assert!(matches!(&rows(&st, "ask claude why the sky is blue")[0], Act::Chat(Chatting::Hand(Maker::Claude, what)) if what == "why the sky is blue"));
        assert!(!rows(&st, "ask gemini why").iter().any(|a| matches!(a, Act::Chat(Chatting::Hand(Maker::Gemini, _)))));
        // A question comes before the web, the name of something after it.
        let at = |st: &State, q: &str| (rows(st, q).iter().position(asks).unwrap(), rows(st, q).iter().position(|a| matches!(a, Act::Url(_))).unwrap());
        let ((a, b), (c, d)) = (at(&st, "zzzz zzzz ?"), at(&st, "zzzz"));
        assert!(a < b && c > d);
        assert!(!asks(&rows(&st, "notep")[0]));
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    fn file(path: &str) -> Found {
        Found { name: path.rsplit('\\').next().unwrap().into(), path: path.into(), folder: false }
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        st.files.hits = vec![file(r"C:\notes.txt"), file(r"C:\else.txt")];
        st.results = results(&st, "note");
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "note").0;
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        let files: Vec<_> = after.iter().filter(|h| matches!(h.icon, IconRef::File(_))).map(|h| &h.title[..]).collect();
        assert_eq!(files, ["notes.txt"]);
    }
    #[test]
    fn what_arrives_later_does_not_take_the_place_of_a_good_answer() {
        let mut st = state();
        let near = |path: &str, lift| smooth_platform::files::Near { hit: file(path), lift, place: false };
        st.results = results(&st, "calc");
        st.near = vec![near(r"C:\Calc.xlsx", 200)];
        assert_eq!(results(&st, "calc")[0].title, "Calc.xlsx");
        let (v, at) = refresh(&st, "calc");
        assert_eq!((&v[0].title[..], &v[1].title[..], at), ("Calculator", "Calc.xlsx", 0));
        // What was chosen with the arrows moves down with its line.
        st.selected = st.results.iter().position(|h| h.kind == tr("Web")).unwrap();
        let (v, at) = refresh(&st, "calc");
        assert_eq!((v[at].kind, at), (tr("Web"), st.selected + 1));
        // A search on the web is only there for want of anything better.
        (st.near, st.selected) = (vec![near(r"C:\facture mars.pdf", 0)], 0);
        st.results = vec![results(&state(), "facture").remove(0)];
        assert_eq!(refresh(&st, "facture").0[0].title, "facture mars.pdf");
        // Those who do not want recent files do not find them here either.
        st.cfg.search.recent = false;
        assert_eq!(refresh(&st, "facture").0.len(), 1);
    }
    #[test]
    fn the_index_is_not_asked_twice() {
        let mut st = state();
        st.files = smooth_platform::files::Found { query: "fac".into(), hits: vec![file(r"C:\facture.pdf")], all: true };
        assert!(answered(&st, "fac") && answered(&st, "factu"));
        assert!(!answered(&st, "fa") && !answered(&st, "facile"));
        st.files.all = false;
        assert!(!answered(&st, "factu"));
        st.files = Default::default();
        assert!(!answered(&st, "fac"));
    }
    #[test]
    fn what_is_often_used_comes_first() {
        let mut st = state();
        let first = |st: &State, q: &str| results(st, q)[0].title.clone();
        assert_eq!(first(&st, "no"), "Notion");
        st.usual = HashMap::from([("notepad".into(), 80)]);
        assert_eq!((first(&st, "no"), first(&st, "notion")), ("Notepad".into(), "Notion".into()));
        st.habits.learn("cal", "steam", 1);
        st.cfg.search.habits = false;
        assert_eq!(first(&st, "no"), "Notion");
    }
    /// Whatever language Windows gave it its name in.
    #[test]
    fn an_app_is_found_by_its_program_and_a_setting_by_what_people_call_it() {
        let mut st = state();
        let app = |id: &str, name: &str, target: &str| App { id: id.into(), name: name.into(), target: target.into(), ..Default::default() };
        st.apps = vec![
            app("reg", "Éditeur du Registre", r"C:\Windows\regedit.exe"),
            app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Bloc-notes", ""),
            app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculatrice", ""),
            app("w", "Word", r"C:\Office\WINWORD.EXE"),
            app("p", "WordPad", r"C:\Windows\write.exe"),
        ];
        for (q, name) in [
            ("regedit", "Éditeur du Registre"),
            ("notepad", "Bloc-notes"),
            ("calculator", "Calculatrice"),
            ("winword", "Word"),
            ("word", "Word"),
            ("reboot", "Restart"),
            ("éteindre", "Shut down"),
            ("désinstaller", "Installed apps"),
            ("fond d'ecran", "Wallpaper"),
            ("imprimante", "Printers and scanners"),
            ("wifi", "Wi-Fi"),
            ("wi fi", "Wi-Fi"),
            ("bleutooth", "Bluetooth and devices"),
            ("antivirus", "Windows Security"),
            ("monitor", "Display"),
            ("screenshot", "Screenshot"),
        ] {
            assert_eq!(results(&st, q)[0].title, name, "{q}");
        }
        assert!(results(&st, "microsoft").iter().all(|h| !matches!(h.act, Act::Launch(_))));
    }
    /// What one key costs with many programs and windows: `cargo test -p smooth-shell --profile fast what_a_key_costs -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures"]
    fn what_a_key_costs() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "fr", accent: None, text: 1.0 };
        smooth_core::i18n::set_language("fr");
        let mut st = State::new(Default::default(), look);
        tools::look(&st.tools);
        st.apps = (0..500)
            .map(|i| smooth_platform::apps::App {
                id: format!("app{i}"),
                name: format!("{} {}", NAMES[i % 20], ["", "Beta", "Portable", "Manager"][i / 20 % 4]),
                target: format!(r"C:\Program Files\App{i}\app{i}.exe"),
                ..Default::default()
            })
            .collect();
        st.apps.sort_by(|a, b| a.name.cmp(&b.name));
        extra(&mut st);
        for _ in 0..3 {
            results(&st, "chr");
        }
        for word in ["photoshop", "gestionnaire des taches", "chorme", "luminosité"] {
            let mut line = String::new();
            let mut typed = String::new();
            for c in word.chars() {
                typed.push(c);
                let mut t: Vec<f64> = (0..60)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        std::hint::black_box(results(&st, &typed));
                        t.elapsed().as_secs_f64() * 1e6
                    })
                    .collect();
                t.sort_by(f64::total_cmp);
                line += &format!(" {:.0}", t[30]);
            }
            println!("{word}, µs for each key:{line}");
        }
    }
    const NAMES: [&str; 20] = [
        "Google Chrome",
        "Visual Studio Code",
        "Bloc-notes",
        "Calculatrice",
        "Adobe Photoshop 2025",
        "Invite de commandes",
        "Éditeur du Registre",
        "Windows PowerShell",
        "Lecteur multimédia VLC",
        "Microsoft Edge",
        "Outil Capture d’écran",
        "Counter-Strike 2",
        "LibreOffice Writer",
        "Gestionnaire des tâches",
        "Discord",
        "Spotify",
        "Observateur d’événements",
        "Explorateur de fichiers",
        "OBS Studio (64bit)",
        "Sécurité Windows",
    ];
    /// As many settings as Windows has, and files as the index finds.
    fn extra(st: &mut State) {
        let words = ["écran", "luminosité", "réseau", "imprimante", "souris", "gestion", "affichage", "photo", "tâches", "clavier", "son", "compte", "chargement", "date"];
        let name = |i: usize| format!("{} {} {i}", words[i % 14], words[i / 14 % 14]);
        let called = |i: usize| (0..12).map(|k| format!("{} {}{}", words[(i + k) % 14], words[(i * k) % 14], i / 9)).collect::<Vec<_>>().join(";");
        st.settings = search::Catalog::new((0..1300).map(|i| search::Setting { name: name(i), words: called(i), page: format!("P{i}"), whole: i % 4 == 0 }).collect());
        st.near = (0..46).map(|i| smooth_platform::files::Near { hit: file(&format!(r"C:\Users\me\{} rapport {i}.docx", words[i % 14])), lift: 0, place: false }).collect();
        st.files.hits = (0..40).map(|i| file(&format!(r"D:\Photos\photo {i} {}.jpg", words[i % 14]))).collect();
        st.usual = st.apps.iter().step_by(9).map(|a| (a.id.clone(), 50)).collect();
        (0..400).for_each(|i| st.habits.learn(&format!("{}{i}", NAMES[i % 20].to_lowercase()), &format!("app{i}"), 1));
    }
}
