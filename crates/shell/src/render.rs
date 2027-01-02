//! Draws any view into a file, without touching the screen: `ButterSmooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{Bitmap, Gfx, Painter, TextStyle};
use smooth_core::agents::{Agent, Phase};
use smooth_core::closing::{Phase as Closing, Program, Row, Why};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Agents, Config, Glass, Island, Theme};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::removal::{Entry, Remove};
use smooth_core::screens::{Plug, Reach};
use smooth_core::stash::{Picture, Sort, Source, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window};
use smooth_core::zones::Ready;
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// Three screens as somebody may have them: one on the left, the main one, and one that stands upright on the right.
pub fn desk(st: &mut State) {
    let one = |id: isize, (x, y, w, h)| os::util::Monitor { id, name: String::new(), x, y, w, h, scale: 1.0, primary: id == 1 };
    st.displays = vec![one(1, (0, 0, 2560, 1440)), one(2, (-2560, -419, 2560, 1440)), one(3, (2560, -729, 1440, 2560))];
    st.plugs = st.displays.iter().map(|m| Plug { monitor: m.id, id: format!("screen {}", m.id), main: m.primary }).collect();
    st.main = 1;
}
/// How far a list in a picture is scrolled.
static SCROLLED: AtomicU32 = AtomicU32::new(0);

/// `what out.png [light] [en|fr|pl|…] [scale=1.5] [scroll=300] [wall=picture.jpg] [accent=#rrggbb] [theme=graphite]`; with an accent the
/// picture is used as it is, so that several views can be put back into one scene.
/// Icons and wallpapers of Windows are made up, unless `real` is said; for `layers` it is the other way round, with `made-up`.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        smooth_core::i18n::set_language(args.iter().find(|a| smooth_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
        let gfx = Gfx::new()?;
        gfx.shared.set_locale(smooth_core::i18n::tag());
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        SCROLLED.store(val("scroll").and_then(|s| s.parse().ok()).unwrap_or(0), Relaxed);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        dress(&mut st, val("theme"), !has("light"));
        if let Some(px) = val("icons").and_then(|s| s.parse().ok()) {
            st.cfg.bar.icon_size = px;
        }
        let name = args.first().map_or("bar", |s| s.as_str());
        // What this makes may be shown to anybody. The layers are put together elsewhere, by somebody who says so.
        crate::icons::MADE_UP.store(if name == "layers" { has("made-up") } else { !has("real") }, Relaxed);
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && *a != "made-up" && smooth_core::i18n::find(a).is_none() && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                dress(&mut st, val("theme"), !has("light"));
                st.notes[0].face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        if name.starts_with("clips-") {
            words(&mut st, name, val("picture"));
        }
        // `windows=<folder>`: what is in the windows of the large Alt+Tab.
        let live = val("windows").map_or(vec![], |dir| shop::live(&mut st, dir));
        // `cover=<file>`: with a cover of one's own.
        if let Some(p) = val("cover").and_then(|p| os::image::load(p, 1080).ok()) {
            let tint = smooth_core::color::accent(&p.rgba());
            st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
        }
        // The first pass finds out which pictures are needed.
        for _ in 0..2 {
            gfx.shared.cut();
            let (w, h, px) = paint(&gfx, &st, &list, scale, name, &live)?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            for k in wanted {
                let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
            os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
        }
        for s in gfx.shared.cut() {
            eprintln!("does not fit: {s}");
        }
        Ok(())
    }
}

/// The control centre in one of its layouts, and on a PC of any kind: `gauges`, `ruler-wired-dim-many-sound`.
fn controls(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::config::{Controls, Tile};
    use smooth_core::links::{Phase, Way};
    let mut parts = name.split('-');
    st.cfg.look.controls = match parts.next()? {
        "tiles" => Controls::Tiles,
        "gauges" => Controls::Gauges,
        "meters" => Controls::Meters,
        "ruler" => Controls::Ruler,
        "big" => Controls::Big,
        _ => return None,
    };
    st.wifi_ask = None;
    let dev = |id: usize, name: &str, headphones| os::audio::Device { id: id.to_string(), name: name.into(), headphones };
    let mut page = Quick::Main;
    for p in parts {
        match p {
            "sound" => page = Quick::Sound,
            "wifi" => page = Quick::Wifi,
            "bluetooth" => page = Quick::Bluetooth,
            "vpn" => page = Quick::Vpn,
            "hotspot" => page = Quick::Hotspot,
            // Everything a PC can have, and all of it chosen.
            "links" => {
                st.links = demo_links();
                st.cfg.look.tiles = vec![Tile::Quiet, Tile::Dark, Tile::Screenshot, Tile::NightLight, Tile::Vpn, Tile::Hotspot, Tile::Wireless, Tile::Saver];
            }
            "few" => st.cfg.look.tiles.truncate(2),
            "none" => st.links = Default::default(),
            "trouble" => link_trouble(st),
            "working" => {
                st.links.vpns.iter_mut().for_each(|v| (v.phase, v.trouble) = (Phase::Coming, None));
                st.links.share.iter_mut().for_each(|s| s.phase = Phase::Coming);
                st.devices.iter_mut().filter(|d| d.way != Way::None).for_each(|d| d.going = Some(!d.connected));
            }
            "idle" => {
                st.links.vpns.iter_mut().for_each(|v| (v.phase, v.trouble) = (Phase::Off, None));
                st.links.share.iter_mut().for_each(|s| s.phase = Phase::Off);
            }
            "key" => st.share_key = Some("7q83#Zk2-beurre".into()),
            "flight" => {
                st.links.air = Some(smooth_core::links::Air { flight: true, silent: true, refused: false });
                (st.net.name, st.net.online, st.net.wireless, st.net.wifi, st.net.bluetooth) = (String::new(), false, false, Some(false), Some(false));
            }
            "paired" => st.devices = demo_paired(),
            "power" => page = Quick::Power,
            // No brightness to set, and no battery: a PC on a desk.
            "desk" => (st.screens, st.battery) = (vec![], None),
            "dim" => st.screens.clear(),
            "muted" => st.sound.muted = true,
            "full" => st.sound.volume = 1.0,
            "low" => st.sound.volume = 0.04,
            "silent" => (st.sound.devices, st.sound.inputs, st.sound.sessions, st.sound.device) = (vec![], vec![], vec![], String::new()),
            // By cable, and without a radio.
            "wired" => (st.net.wireless, st.net.wifi, st.net.name, st.net.networks) = (false, None, "Réseau de la maison".into(), vec![]),
            "both" => {
                (st.net.wireless, st.net.name) = (false, "Réseau de la maison".into());
                st.net.networks.iter_mut().for_each(|n| n.connected = false);
            }
            "off" => (st.net.wifi, st.net.bluetooth, st.net.wireless, st.net.name, st.net.online) = (Some(false), Some(false), false, String::new(), false),
            "nobt" => {
                st.net.bluetooth = None;
                st.devices.clear();
            }
            "devices" => st.devices = demo_batteries(),
            "ask" => st.wifi_ask = Some("Library".into()),
            "networks" => {
                let wifi = |s: &str, signal, known, connected| os::net::Wifi {
                    ssid: s.into(),
                    signal,
                    secure: signal != 70,
                    known,
                    connected,
                    auto: known.then_some(!s.starts_with("iPhone")),
                    by_windows: signal == 38,
                    ..Default::default()
                };
                st.net.networks = vec![
                    wifi("Livebox-A4F2_5GHz-Salon-et-Bureau-du-fond", 82, true, true),
                    wifi("Freebox-7C31D0", 64, false, false),
                    wifi("SFR WiFi FON", 70, false, false),
                    wifi("Bbox-2.4GHz-Répéteur du deuxième étage gauche", 41, true, false),
                    wifi("eduroam", 38, false, false),
                    wifi("iPhone d’Aurélie", 27, true, false),
                    wifi("NUMERICABLE-0B52", 12, false, false),
                    wifi("Atelier", 8, false, false),
                ];
                st.net.name = st.net.networks[0].ssid.clone();
                st.net.failed = Some("Freebox-7C31D0".into());
            }
            "many" => {
                let names = [
                    "Haut-parleurs (Realtek(R) Audio)",
                    "Casque (WH-1000XM4 Hands-Free AG Audio)",
                    "Écouteurs (WH-1000XM4 Stereo)",
                    "DELL U2723QE (NVIDIA High Definition Audio)",
                    "LG ULTRAGEAR (NVIDIA High Definition Audio)",
                    "Realtek Digital Output (Realtek(R) Audio)",
                    "Haut-parleurs (Focusrite USB Audio)",
                    "Ligne (Steinberg UR22mkII, entrées et sorties arrière)",
                    "CABLE Input (VB-Audio Virtual Cable)",
                    "Voicemeeter Input (VB-Audio Voicemeeter VAIO)",
                    "Haut-parleurs (Steam Streaming Speakers)",
                    "Une enceinte dont le nom n’en finit pas, dans le salon du bas",
                ];
                st.sound.devices = names.iter().enumerate().map(|(i, n)| dev(i, n, (1..=2).contains(&i))).collect();
                st.sound.device = "6".into();
            }
            _ => return None,
        }
    }
    Some(What::Quick(page))
}

/// A preview of Discord.
pub fn discord(st: &mut State, kind: &str) {
    use smooth_core::voice::{Says, Silent, Voice};
    let voice = |muted, deafened| Some(Says::Voice(501, Voice { muted, deafened }));
    st.discord = match kind {
        "waiting" => None,
        "silent" => Some(Says::Nothing(Silent::NoAnswer)),
        "minimised" => Some(Says::Nothing(Silent::Minimised)),
        "muted" => voice(true, false),
        "deafened" => voice(true, true),
        _ => voice(false, false),
    };
    let win = os::wins::Win { hwnd: 501, title: "Discord".into(), aumid: "Discord".into(), exe: "Discord.exe".into(), pid: 1, minimized: kind != "on", monitor: 1, size: (1280.0, 800.0) };
    st.owner.insert(501, "Discord".into());
    st.wins.push(win);
    if kind == "media" {
        let (title, artist) = Default::default();
        st.players.push(os::media::Player { key: 1, app: "Discord".into(), title, artist, album: false, playing: true, can_play_pause: true, can_prev: true, can_next: true });
    }
}

/// A call in Discord, since `min` minutes.
pub fn call(st: &mut State, kind: &str, min: u64) {
    use smooth_core::call::Talk;
    use smooth_core::voice::{Says, Silent, Voice};
    let voice = |muted, deafened| Some(Says::Voice(501, Voice { muted, deafened }));
    let says = match kind {
        "waiting" => None,
        "old" => Some(Says::Nothing(Silent::Minimised)),
        "muted" => voice(true, false),
        "deafened" => voice(true, true),
        _ => voice(false, false),
    };
    let leave = matches!(says, Some(Says::Voice(..))).then_some(501);
    st.call = (kind != "none").then(|| Talk { exe: "Discord.exe".into(), since: Instant::now().checked_sub(Duration::from_secs(min * 60)), says, leave });
    own(st);
}
/// The owner is in the list as the switches say.
fn own(st: &mut State) {
    use smooth_core::voice::Says;
    let (Some(Says::Voice(_, v)), Some(room)) = (st.call.as_ref().and_then(|t| t.says), &mut st.company.room) else { return };
    if let Some(p) = room.people.iter_mut().find(|p| Some(&p.id) == st.company.me.as_ref()) {
        (p.muted, p.deafened) = (v.muted, v.deafened);
    }
}

/// The devices of a call, with names as Windows has them, and two who talk. `stays`: Discord has a microphone of its own.
pub fn devices(st: &mut State, stays: bool) {
    use smooth_platform::line::{Device, Side};
    let of = |all: &[(&str, bool)]| all.iter().enumerate().map(|(i, (n, h))| Device { id: i.to_string(), name: n.to_string(), headphones: *h }).collect();
    st.line = Some([
        Side {
            devices: of(&[("Microphone (Full HD Webcam)", false), ("HDMI (Capture 4K)", false), ("Casque-micro (Arctis Dongle)", false), ("Microphone (Studio Mic)", false)]),
            chosen: "3".into(),
            stays,
            lags: false,
        },
        Side {
            devices: of(&[
                ("VISTA 27Q E2 (NVIDIA High Definition Audio)", false),
                ("PV27QHD (NVIDIA High Definition Audio)", false),
                ("LUMEN 32U Pro (NVIDIA High Definition Audio)", false),
                ("Oreillette de casque (Arctis Dongle)", true),
                ("Headphones (Studio Mic)", true),
            ]),
            chosen: "3".into(),
            stays: false,
            lags: false,
        },
    ]);
    st.levels = [21, 9];
}
/// The same as Discord tells it, once it lets us choose. Nothing of it is told by Windows any more.
pub fn theirs(st: &mut State) {
    use smooth_core::company::{Right, DEFAULT};
    use smooth_platform::line::Device;
    st.company.right = Right::Given;
    st.theirs = st.line.clone().map(|s| {
        s.map(|mut e| {
            e.devices.insert(0, Device { id: DEFAULT.into(), name: "Default".into(), headphones: false });
            e.stays = false;
            e
        })
    });
}

/// People who do not exist, for the call: `n` others and the owner. The names are what one meets there.
pub fn company(st: &mut State, n: usize) {
    use smooth_core::company::{Company, Link, Person, Room};
    const NAMES: [&str; 25] = [
        "Alix",
        "Noor",
        "Sam",
        "Маша",
        "Jules",
        "Inès 🌿",
        "ليلى",
        "Robin",
        "さくら",
        "Lou-Anne de la Très Longue Rivière du Nord",
        "Max",
        "Zoé",
        "🦊",
        "דנה",
        "Kim",
        "Ada",
        "Theo",
        "Mina",
        "Oskar",
        "Yuki",
        "Éloi",
        "Billie",
        "Tomás",
        "Wren",
        "Nils",
    ];
    let person = |i: usize, name: &str| Person {
        id: (1000 + i).to_string(),
        name: name.into(),
        picture: if i % 4 == 3 { String::new() } else { format!("made{i}") },
        muted: i == 2 || i == 9,
        deafened: i == 4,
    };
    let mut people: Vec<Person> = (0..n).map(|i| person(i + 1, NAMES[i % NAMES.len()])).collect();
    people.insert(0, person(0, "Me"));
    // Heads and shoulders in front of a sky.
    for p in people.iter().filter(|p| !p.picture.is_empty()) {
        let hue = p.id.parse::<f32>().unwrap_or(0.0) * 0.38;
        let of = |k: f32, l: f32| ((hue + k).fract() * std::f32::consts::TAU).cos() * 0.22 + l;
        let face = (0..64 * 64).flat_map(|i| {
            let (x, y) = ((i % 64) as f32 - 31.5, (i / 64) as f32);
            let body = x.hypot(y - 25.0) < 12.0 || (x / 23.0).hypot((y - 64.0) / 23.0) < 1.0;
            let l = if body { 0.9 } else { 0.62 - y * 0.004 };
            [of(0.66, l), of(0.33, l), of(0.0, l), 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
        });
        st.icons.borrow_mut().insert(format!("{}{}", crate::icons::PERSON, p.picture), Some(Bitmap::new(64, 64, face.collect())));
    }
    for p in people.iter().filter(|p| p.picture.is_empty()) {
        st.icons.borrow_mut().insert(format!("{}{}", crate::icons::PERSON, p.picture), None);
    }
    st.cfg.bar.discord = "123456789012345678".into();
    let room = Room { id: "1".into(), name: if smooth_core::i18n::language_code() == "fr" { "Soirée jeux" } else { "Games night" }.into(), people };
    st.company = Company { link: Link::On, me: Some("1000".into()), room: Some(room), speaking: vec!["1001".into()], ..Default::default() };
    own(st);
}
/// The guide for that, `join-1` to `join-4`, and what can come of it, `join-tester`. The row that leads there: `join-offer`, `join-linked`.
fn joining(st: &mut State, word: &str) -> Option<What> {
    use smooth_core::company::{Guide, Link, Step, Trouble, REDIRECT};
    let mut g = Guide::at(Step::Allow);
    if matches!(word, "offer" | "linked") {
        st.cfg.bar.order.push(Island::Discord);
        if word == "linked" {
            st.company.link = Link::On;
        }
        return Some(What::Settings(Page::Bar));
    }
    match word {
        "more" => (g.more, st.company.link) = (true, Link::On),
        "waiting" => st.company.link = Link::Waiting,
        "done" => st.company.link = Link::On,
        n => match n.split('-').next()?.parse::<usize>() {
            Ok(i) => {
                g = Guide::at(*Step::ALL.get(i.checked_sub(1)?)?);
                g.opened = n.ends_with("opened");
                g.copied = n.ends_with("copied").then_some(REDIRECT);
                if n.ends_with("wrong") {
                    st.drafts.insert(Field::DiscordId, TextBox::new("my client id"));
                    g.trouble = Some(Trouble::NotAnId);
                }
                st.field = (g.step == Step::ClientId).then_some(Field::DiscordId);
            }
            Err(_) => st.company.link = Link::Stopped(Trouble::ALL.into_iter().find(|t| format!("{t:?}").to_lowercase() == n)?),
        },
    }
    st.company.guide = Some(g);
    Some(What::Settings(Page::Bar))
}

/// What a computer has, and something typed: `search:chorme`.
fn searched(st: &mut State, typed: &str) {
    crate::tools::look(&st.tools);
    let fr = smooth_core::i18n::language_code() == "fr";
    let store = |id: &str| format!("{id}_8wekyb3d8bbwe!App");
    let app = |id: String, en: &str, name: &str, target: &str| os::apps::App { id, name: if fr { name } else { en }.into(), target: target.into(), ..Default::default() };
    st.apps = vec![
        app("Chrome".into(), "Google Chrome", "Google Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        app("MSEdge".into(), "Microsoft Edge", "Microsoft Edge", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        app(store("Microsoft.WindowsNotepad"), "Notepad", "Bloc-notes", ""),
        app(store("Microsoft.WindowsCalculator"), "Calculator", "Calculatrice", ""),
        app(store("Microsoft.Paint"), "Paint", "Paint", ""),
        app(store("Microsoft.WindowsTerminal"), "Terminal", "Terminal", ""),
        app(store("Microsoft.ScreenSketch"), "Snipping Tool", "Outil Capture d’écran", ""),
        app(store("Microsoft.WindowsCamera"), "Camera", "Caméra", ""),
        app(store("Microsoft.WindowsAlarms"), "Clock", "Horloge", ""),
        app("Microsoft.Windows.Explorer".into(), "File Explorer", "Explorateur de fichiers", r"C:\Windows\explorer.exe"),
        app(r"C:\Windows\regedit.exe".into(), "Registry Editor", "Éditeur du Registre", r"C:\Windows\regedit.exe"),
        app(r"C:\Windows\System32\charmap.exe".into(), "Character Map", "Table des caractères", r"C:\Windows\System32\charmap.exe"),
    ];
    (st.tasks, st.wins) = (vec![], vec![]);
    st.usual = std::collections::HashMap::from([("Chrome".into(), 120), ("Microsoft.Windows.Explorer".into(), 60)]);
    let setting = |en: &str, name: &str, words: &str| smooth_core::search::Setting { name: if fr { name } else { en }.into(), words: words.into(), page: name.into(), whole: false };
    st.settings = smooth_core::search::Catalog::new(vec![
        setting("Change brightness", "Modifier la luminosité de l’écran", "éclairage;écran sombre;brightness"),
        setting("Change the size of text", "Agrandir ou réduire le texte à l’écran", "zoom;police"),
        setting("Adapt brightness to the light", "Adapter la luminosité à la lumière", "capteur;écran"),
        setting("Rename this PC", "Renommer ce PC", "nom de l’ordinateur"),
    ]);
    let file = |name: &str, dir: &str| os::files::Hit { name: name.into(), path: format!(r"C:\Users\Ada\{dir}\{name}"), folder: !name.contains('.') };
    st.files.hits = vec![
        file("Résumé de la réunion.docx", "Documents"),
        file("Résultats 2026.xlsx", "Documents"),
        file("Facture électricité mai.pdf", "Downloads"),
        file("Factures 2026", "Documents"),
        file("Charte graphique.pdf", "Documents"),
        file("Luminaires salon.png", "Pictures"),
    ];
    st.drafts.insert(Field::Search, TextBox::new(typed));
    st.field = Some(Field::Search);
    (st.results, st.selected) = (crate::search::results(st, typed), 0);
    // These files are nowhere, but others of their kind have the same icons.
    for h in st.files.hits.clone() {
        let like = std::env::temp_dir().join(format!("buttersmooth-kind-{}", std::process::id())).join(if h.folder { "folder" } else { &h.name });
        let _ = std::fs::create_dir_all(if h.folder { &like } else { like.parent().unwrap_or(&like) });
        if !h.folder {
            let _ = std::fs::write(&like, "");
        }
        for of in ["", "preview:"] {
            let picture = crate::icons::load(&like.to_string_lossy(), None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(format!("{of}{}", h.path), picture);
        }
        let _ = if h.folder { std::fs::remove_dir(&like) } else { std::fs::remove_file(&like) };
        let _ = like.parent().map(std::fs::remove_dir);
    }
}

/// Its icon beside the clock, by which one sees that it runs.
fn trumpet_icon(st: &mut State) {
    let mut icon = os::tray::Icon::default();
    icon.hwnd = 1;
    icon.pin_key = "app:BetterTrumpet:0".into();
    st.tray.push(icon);
}
/// The panel of its widget: `trumpet-panel`, with `-outputs`, `-route` and `-back` (with the newer one, which can do more),
/// `-rest` (the same without its list), `-save`, `-taken`, `-first` (no preset yet), `-many`, `-fifteen`, `-full` (nearly all at their
/// loudest), `-one` (output), `-same` (two outputs with one name), `-long` (many outputs), `-ask` and `-presets` (the menus), `-quiet`, `-silent`, `-muted`, `-starting`, `-away` and `-none`.
fn mixer_panel(st: &mut State, words: &str) -> Option<What> {
    use smooth_core::trumpet::*;
    let has = |w: &str| words.split('-').any(|x| x == w);
    let dev = |id: &str, name: &str, headphones| os::audio::Device { id: id.into(), name: name.into(), headphones };
    st.sound.devices = vec![
        dev("a", "LUMEN 32U Pro (NVIDIA High Definition Audio)", false),
        dev("b", "VISTA 27Q E2 (NVIDIA High Definition Audio)", false),
        dev("c", "PV27QHD (NVIDIA High Definition Audio)", false),
        dev("d", "Oreillette de casque (Arctis Dongle)", true),
        dev("e", "Headphones (Studio Mic)", true),
    ];
    if has("one") {
        st.sound.devices.retain(|d| d.id == "e");
    }
    if has("same") {
        (st.sound.devices[0].name, st.sound.devices[3].name) = ("Haut-parleurs (Realtek(R) Audio)".into(), "Haut-parleurs (USB Audio Device)".into());
    }
    if has("long") {
        st.sound.devices.extend((0..9).map(|i| dev(&format!("x{i}"), &format!("Sortie de scène numéro {i} (Table de mixage du studio)"), false)));
    }
    (st.sound.device, st.sound.volume, st.sound.muted) = ("e".into(), 0.46, has("muted"));
    st.sound.sessions.clear();
    // Name, where its icon is, how loud, muted, whether it plays, where, and how much of it is heard.
    let mut apps = vec![
        ("Spotify", "Spotify", 0.72, false, true, "e", 15),
        ("Discord", "com.squirrel.Discord.Discord", 1.0, false, true, "d", 9),
        ("Helium", "Helium", 0.55, false, true, "e", 12),
        ("Steam", "Steam", 0.3, true, false, "e", 0),
        ("Wispr Flow", "com.squirrel.WisprFlow.WisprFlow", 1.0, false, false, "e", 0),
        ("Wallpaper Engine", "Wallpaper Engine", 1.0, false, false, "e", 0),
    ];
    if has("many") {
        apps.extend([
            ("Counter-Strike 2", "Counter-Strike 2", 0.8, false, true, "e", 18),
            ("Enregistreur de réunions et de notes vocales", "Recorder", 0.35, false, true, "c", 5),
            ("Films et TV", "Films", 0.64, false, true, "a", 8),
            ("OBS Studio", "OBS", 0.9, false, true, "e", 0),
            ("Visual Studio Code", "Code", 0.5, false, false, "e", 0),
            ("Zoom", "Zoom", 0.66, false, true, "d", 11),
        ]);
    }
    if has("full") {
        (st.sound.device, st.sound.volume, st.cfg.look.controls) = ("d".into(), 1.0, smooth_core::config::Controls::Tiles);
        apps = vec![
            ("Discord", "com.squirrel.Discord.Discord", 1.0, false, true, "d", 0),
            ("Helium", "Helium", 0.97, false, true, "d", 6),
            ("Spotify", "Spotify", 1.0, false, true, "d", 0),
            ("T3 Code (Nightly)", "T3 Code (Nightly)", 1.0, false, true, "d", 0),
            ("Wispr Flow", "com.squirrel.WisprFlow.WisprFlow", 0.0, false, true, "d", 0),
            ("Steam", "Steam", 1.0, false, false, "d", 0),
        ];
    }
    if has("fifteen") {
        apps = (0..15)
            .map(|i| {
                (["Spotify", "Discord", "Helium", "Steam", "Arc", "Zoom", "Slack", "Teams", "VLC", "OBS", "Notion", "Figma", "Mumble", "Brave", "Foobar"][i], "", i as f32 / 14.0, false, true, "e", 4)
            })
            .collect();
    }
    if has("silent") {
        apps.clear();
    }
    let real = os::apps::installed();
    let mut its = vec![];
    for (n, (name, id, volume, muted, playing, on, peak)) in apps.into_iter().enumerate() {
        let exe = format!(r"C:\Demo\{name}.exe");
        let id = real.iter().find(|a| a.id == id || a.name == name).map_or(id, |a| &a.id);
        let picture = crate::icons::load(id, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
        st.icons.borrow_mut().insert(exe.clone(), picture);
        st.names.insert(exe.clone(), name.into());
        if playing || muted {
            st.wins.push(os::wins::Win { hwnd: 600 + n as isize, title: name.into(), aumid: String::new(), exe: exe.clone(), pid: 1, minimized: false, monitor: 1, size: (1280.0, 800.0) });
        }
        its.push((on, App { exe: name.into(), name: name.into(), pid: if has("back") { 100 + n as u32 } else { 0 } }));
        st.peaks.push((exe.clone(), peak));
        st.sound.sessions.push(os::audio::Session { exe, volume, muted, playing, on: vec![on.into()] });
    }
    st.sound.sessions.push(os::audio::Session { exe: String::new(), volume: 1.0, muted: false, playing: false, on: vec!["e".into()] });
    let of = |d: &os::audio::Device| Output { id: d.id.clone(), name: d.name.clone(), apps: its.iter().filter(|a| a.0 == d.id).map(|a| a.1.clone()).collect() };
    let outputs = st.sound.devices.iter().map(of).collect();
    let preset = |name: &str, last| Preset { name: name.into(), summary: String::new(), last };
    let presets = if has("first") { vec![] } else { vec![preset("Jeu", false), preset("Réunion", true), preset("Musique", false), preset("Soirée film", false)] };
    st.apps.retain(|a| a.name != NAME);
    if !has("none") {
        st.apps.push(os::apps::App { id: "BetterTrumpet".into(), name: NAME.into(), ..Default::default() });
    }
    if !has("away") && !has("none") {
        let can = if has("back") { [OPEN_SETTINGS, OPEN_MIXER, BY_ID].map(String::from).to_vec() } else { vec![] };
        st.trumpet = crate::trumpet::Trumpet { running: true, known: Some(Known { version: "3.5.3.0".into(), can, starting: has("starting"), outputs, presets }), ..Default::default() };
        trumpet_icon(st);
    }
    if has("quiet") {
        st.unfolded.push(views::trumpet::QUIET);
    }
    if has("outputs") {
        st.trumpet.routing = Some(String::new());
    }
    if has("route") || has("back") {
        let app = if has("full") { "Spotify" } else { "Discord" };
        st.trumpet.routing = Some(format!(r"C:\Demo\{app}.exe"));
    }
    if has("rest") {
        st.trumpet.routing = None;
    }
    if has("save") || has("taken") {
        st.trumpet.naming = true;
        st.field = Some(Field::Preset);
        st.drafts.insert(Field::Preset, TextBox::new(if has("taken") { "réunion" } else { "Soir au calme" }));
    }
    if has("ask") {
        return Some(What::Menu(Menu::Preset("Musique".into())));
    }
    if has("presets") {
        return Some(What::Menu(Menu::Presets));
    }
    Some(crate::trumpet::PANEL)
}
/// With BetterTrumpet, and more of everything than there is room for: `trumpet-sound`, `-mixer`, `-menu`, `-output`, `-silent`,
/// `-settings`, `-search:mode`. `trumpet-away-…` has it installed, but not running, and `trumpet-none-…` not at all.
fn trumpet(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::trumpet::*;
    let (away, none) = (name.strip_prefix("away-"), name.strip_prefix("none-"));
    let view = away.or(none).unwrap_or(name);
    let dev = |id: &str, name: &str, headphones| os::audio::Device { id: id.into(), name: name.into(), headphones };
    let app = |id: &str, name: &str, target: &str| os::apps::App { id: id.into(), name: name.into(), target: target.into(), ..Default::default() };
    let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let paint = r"C:\Windows\System32\Taskmgr.exe";
    let scribe = r"C:\Windows\regedit.exe";
    if let Some(typed) = view.strip_prefix("search:") {
        searched(st, typed);
    }
    st.apps.retain(|a| !["MSEdge", "Notes"].contains(&a.id.as_str()));
    st.apps.extend([
        app("MSEdge", "Microsoft Edge", edge),
        app("Notes", "Notes", r"C:\Windows\notepad.exe"),
        app(paint, "Counter-Strike 2", paint),
        app(scribe, "Enregistreur de réunions et de notes vocales", scribe),
    ]);
    if none.is_none() {
        st.apps.push(app("BetterTrumpet", NAME, r"C:\Program Files\BetterTrumpet\BetterTrumpet.exe"));
    }
    let ses = |exe: &str, volume, muted, on: &str| os::audio::Session { exe: exe.into(), volume, muted, playing: true, on: vec![on.into()] };
    st.sound.device = "a".into();
    st.sound.devices = vec![dev("a", "Casque (Arctis Nova 7)", true), dev("b", "Enceintes (Realtek(R) Audio)", false), dev("c", "LG ULTRAGEAR+ (NVIDIA High Definition Audio)", false)];
    st.sound.sessions = vec![ses(edge, 0.64, false, "b"), ses(paint, 1.0, false, "a"), ses(scribe, 0.35, false, "c"), ses(r"C:\Windows\notepad.exe", 0.4, true, "a"), ses("", 0.5, false, "a")];
    let preset = |name: &str, last| Preset { name: name.into(), summary: String::new(), last };
    if away.or(none).is_none() {
        let presets = vec![preset("Jeu", false), preset("Réunion", true), preset("Soirée film avec les voisins qui dorment déjà", false)];
        let outputs = vec![Output { id: "a".into(), name: "Casque (Arctis Nova 7)".into(), apps: vec![] }];
        st.trumpet = crate::trumpet::Trumpet { running: true, known: Some(Known { version: "3.5.3.0".into(), outputs, presets, ..Default::default() }), ..Default::default() };
        trumpet_icon(st);
    }
    st.trumpet.heard = Some(("MSEdge".into(), vec![edge.into()]));
    st.owner.insert(401, "MSEdge".into());
    st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights".into(), aumid: "MSEdge".into(), exe: edge.into(), pid: 1, minimized: false, monitor: 1, size: (1280.0, 800.0) });
    Some(match view {
        "sound" => What::Quick(Quick::Sound),
        "mixer" => {
            st.mixer = true;
            What::Quick(Quick::Main)
        }
        "menu" => What::Menu(Menu::App("MSEdge".into())),
        "output" => What::Menu(Menu::Output("MSEdge".into())),
        "silent" => {
            st.trumpet.heard = Some(("Notes".into(), vec![]));
            What::Menu(Menu::Output("Notes".into()))
        }
        "settings" => What::Settings(Page::Music),
        v if v.starts_with("search:") => {
            st.results = crate::search::results(st, &v[7..]);
            What::Start
        }
        _ => return None,
    })
}

/// A question of the very first start, over the bar as it is then: `2`, `2-two-same`. Without a number of screens there are three.
fn first_card(st: &mut State, name: &str) -> Option<Vec<What>> {
    use smooth_core::tour::{choose, put, Choice, Moment};
    let mut parts = name.split('-');
    let at = Moment::from(parts.next()?.parse().ok()?);
    st.cfg.bar = Config::default().bar;
    st.cfg.general.welcomed = false;
    desk(st);
    let (mut others, mut style, mut ends) = (Choice::Light, None, false);
    let mut t = Tour { at, boot: !st.packaged, levels: [0.72, 0.4, 0.92], ..Default::default() };
    for p in parts {
        match p {
            "one" | "two" => {
                let n = if p == "one" { 1 } else { 2 };
                st.displays.truncate(n);
                st.plugs.truncate(n);
            }
            "same" => others = Choice::Same,
            "off" => others = Choice::Nothing,
            "more" | "all" => t.more = true,
            "copied" => t.copied = true,
            "fired" => (t.copied, t.fired) = (true, true),
            "fresh" => (t.fresh, t.file) = (true, Leftover::There),
            "tube" | "spotify" | "else" => t.source = Some(["tube", "spotify", "else"].iter().position(|x| *x == p)? as u8),
            "size" => t.size = Some(Island::Mail),
            "face" => st.cfg.home.face = smooth_core::config::Face::Fill,
            "adrift" => (t.boot, st.loose, st.adrift) = (false, true, true),
            "islands" => style = Some(smooth_core::config::BarStyle::Islands),
            "ends" => ends = true,
            "beside" => smooth_core::asking::settle(&mut st.cfg, smooth_core::asking::Place::Beside, Default::default()),
            "once" => (st.noted.windows, st.cfg.alerts.follow_windows) = (Some(true), false),
            "twice" => st.noted.windows = Some(false),
            "discord" => st.apps.push(os::apps::App { id: "com.squirrel.Discord.Discord".into(), name: "Discord".into(), ..Default::default() }),
            "some" => [Island::Mail, Island::Cpu, Island::ScreenTime].into_iter().for_each(|i| put(&mut st.cfg.bar, i, true)),
            _ => return None,
        }
    }
    let plugs = st.plugs.clone();
    choose(&mut st.cfg.bar, &plugs, others);
    st.cfg.bar.style = style.unwrap_or(st.cfg.bar.style);
    if ends {
        st.cfg.bar.zones = [(Island::Apps, smooth_core::zones::Zone::Left), (Island::Status, smooth_core::zones::Zone::Right)].into();
    }
    st.tour = Some(t);
    Some(vec![What::Welcome(at as u8)])
}

/// What the package from the Microsoft Store asks: `asked-may`, `asked-may-offers`, `asked-which`, `asked-which-offers`.
fn asked(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::asking::Question;
    let question = match name.split('-').next()? {
        "may" => Question::May,
        "which" => Question::Which,
        _ => return None,
    };
    let offers = name.ends_with("-offers");
    st.asked = Some(Asked { question, offers, brings: offers, stay: Default::default() });
    Some(What::Asked)
}

/// So many windows for Alt+Tab, the last used one first. The second one is chosen, as it is after the first press.
pub fn windows(st: &mut State, n: usize) {
    // Whose it is, and what it is called.
    let titles = [
        (2, "Annecy in a weekend: what to do in two days"),
        (0, "Pictures"),
        (1, "Packing list"),
        (2, "Tart with leeks and cheese, the way my aunt makes it"),
        (3, "The Quiet Hours"),
        (2, "Comparison of folding bicycles"),
        (4, "cargo build"),
        (5, "Quarterly report with all the figures, comments and corrections from the last meeting (final version 3)"),
        (2, "Timetable of the boats on the lake"),
        (1, "Birthday ideas"),
        (6, "Garden in July"),
    ];
    let known: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    (st.wins, st.switch, st.far) = (vec![], vec![], vec![]);
    for i in 0..n {
        let (app, title) = titles[i % titles.len()];
        let (hwnd, id) = (1000 + i as isize, known[app % known.len()].clone());
        st.owner.insert(hwnd, id.clone());
        let title = format!("{title} - {}", st.app_name(&id));
        st.wins.push(os::wins::Win { hwnd, title, aumid: id, exe: String::new(), pid: 1, minimized: i % 8 == 4, monitor: 1, size: (1280.0, 800.0) });
        st.switch.push(hwnd);
    }
    st.selected = 1.min(n.saturating_sub(1));
}

pub fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| Page::ALL.into_iter().find(|p| format!("{p:?}").to_lowercase() == s);
    // As it is in the package from the Store.
    if let Some(name) = name.strip_prefix("store-") {
        st.packaged = true;
        smooth_core::asking::fit(&mut st.cfg);
        let what = pick(st, name);
        shop::dress(st, name);
        return what;
    }
    // Somebody has the volume of the music: `tune-tab-player`, `tune-browser-muted-face-wave`. With `turned` the wheel turns it now.
    if let Some(name) = name.strip_prefix("tune-") {
        let (who, mut name) = name.split_once('-')?;
        let mut has = |w: &str| name.strip_prefix(w).map(|n| name = n).is_some();
        let (muted, turned) = (has("muted-"), has("turned-"));
        let what = pick(st, name)?;
        crate::tune::sample(st, who, smooth_core::mixer::Loud { volume: 0.42, muted })?;
        if turned {
            let t = st.tuned()?;
            st.level = Some(crate::state::Level { app: t.icon, note: t.note, monitor: 1, loud: Some(t.loud), over: true });
        }
        return Some(what);
    }
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    // A page of the settings with everything unfolded.
    if let Some(folded) = name.strip_suffix("-open") {
        st.unfolded = views::settings::FOLDS.to_vec();
        let what = pick(st, folded);
        // Of the limits only those of one account: that is how it is used.
        if let Some(p) = st.accounts.iter().rfind(|p| p.windows.len() > 1).filter(|_| folded.starts_with("limits")) {
            st.limits_open.push(smooth_core::usage::subscriptions(st.accounts.iter(), os::util::now()).into_iter().find(|s| s.ids.contains(&p.id))?.plan.id);
        }
        return what;
    }
    Some(vec![match name {
        "bar" => return Some(vec![]),
        // The toolbox in the bar, and the same with its tools beside it.
        "toolbox" | "toolbox-out" => {
            st.cfg.bar.order = vec![Island::Apps, Island::System, Island::Toolbox, Island::Status];
            st.toolbox.open = name.ends_with("out").then_some(1);
            return Some(vec![]);
        }
        // The bar as the tools of a screenshot: `shoot-pick`, `shoot-edit`, `shoot-text`, `shoot-none`, `shoot-colour`.
        _ if name.starts_with("shoot-") => {
            use crate::shoot::Said;
            let said = match &name[6..] {
                "text" => Said::Text("La boucle fait 9 km, avec 310 m de montée. Comptez trois heures avec les pauses.".into()),
                "none" => Said::NoText,
                "colour" => Said::Color("#F2A765".into()),
                n => return Some(vec![What::Guise(if n == "edit" { crate::guise::Guise::Edit } else { crate::guise::Guise::Pick })]),
            };
            st.shoot.said = Some(said);
            What::Guise(crate::guise::Guise::Say)
        }
        // The bar as a dictation, in all it can say: `dictate-offer`, `-fetch`, `-ready`, `-starts`, `-talk`, `-over`, `-kept`, `-copied`,
        // `-none`, `-refused`, `-unplugged`, `-lost`.
        _ if name.starts_with("dictate-") => crate::dictation::pick(st, &name[8..])?,
        // Nothing plays: the button for it, large or small.
        "bar-idle" | "bar-idle-compact" | "bar-idle-tube" => {
            if name.ends_with("tube") {
                st.cfg.music.source = smooth_core::sites::TUBE.into();
            }
            (st.track, st.heard_out, st.cfg.music.idle) = (None, true, smooth_core::config::Idle::Button);
            if name.ends_with("compact") {
                st.cfg.bar.resize(Island::Music, smooth_core::config::Width::Compact);
            }
            return Some(vec![]);
        }
        // Three of them: one like the main one, one with a bar of its own. "-main", "-off", "-light": chosen, without, lighter.
        n if n.starts_with("desk") => {
            desk(st);
            let plugs = st.plugs.clone();
            let b = &mut st.cfg.bar;
            for i in [Island::Memory, Island::Cpu, Island::Music, Island::Github, Island::Ai] {
                b.arrange(&plugs, 3, Reach::Here, |r| r.take_off(i));
            }
            st.desk = Some(if n.ends_with("main") { 1 } else { 3 });
            if n.ends_with("off") {
                b.switch(&plugs, 3, false);
            }
            if n.ends_with("light") {
                b.lighten(&plugs);
            }
            return Some(vec![What::Settings(Page::Bar)]);
        }
        n if n.starts_with("mailbar") => return mailbar(st, n),
        n if n.starts_with("asked-") => asked(st, &n[6..])?,
        "dock" | "dock-joined" => {
            st.cfg.bar.order = Config::default().bar.row.order;
            return Some(vec![]);
        }
        _ if name.starts_with("resume-") || name.starts_with("spaces") => return crate::sample::pick(st, name),
        _ if name.starts_with("calendar") => crate::calendar_demo::pick(st, name)?,
        _ if name.starts_with("widgets") => return widgets(st, name),
        _ if name.starts_with("limits") => limits(st, name)?,
        _ if name.starts_with("mail") => mail(st, name)?,
        _ if name.starts_with("chat") => chat(st, name)?,
        _ if name.starts_with("connect") => connect(st, name)?,
        _ if name.starts_with("spotify") => spotify(st, name)?,
        _ if name.starts_with("lyrics") => lyrics(st, name)?,
        _ if name.starts_with("tube") => tube(st, name)?,
        _ if name.starts_with("trumpet-panel") => mixer_panel(st, &name[13..])?,
        _ if name.starts_with("trumpet-") => trumpet(st, &name[8..])?,
        _ if name.starts_with("web-") => web(st, name)?,
        _ if name.starts_with("day") => day(st, name)?,
        _ if name.starts_with("face-") => face(st, name)?,
        _ if name.starts_with("music") => {
            return music(st, name);
        }
        "home" => What::Home,
        "player" => What::Player,
        // The clock: `face-ring`, `home-day`, `home-far`, `home-low`…
        _ if name.starts_with("home-") => home(st, &name[5..])?,
        "month" => What::Home,
        "menu-face" => What::Menu(Menu::Face),
        "menu-more" => What::Menu(Menu::More),
        "menu-tools" => What::Menu(Menu::Tools),
        "menu-tools-update" => {
            st.can.update = true;
            What::Menu(Menu::Tools)
        }
        "menu-wifi" => What::Menu(Menu::Wifi("Lighthouse".into())),
        "menu-power" => What::Menu(Menu::Power),
        "menu-power-switch" | "menu-power-remote" => {
            (st.can.switch, st.can.remote) = (name.ends_with("switch"), name.ends_with("remote"));
            What::Menu(Menu::Power)
        }
        "menu-power-update" => {
            st.can.update = true;
            What::Menu(Menu::Power)
        }
        "menu-keyboard" => What::Menu(Menu::Keyboard),
        "menu-keyboard-ja" => {
            crate::keyboard::sample(st, &["en", "ja"], 1);
            What::Menu(Menu::Keyboard)
        }
        "timer-begin" => What::Timer,
        "notes" => What::Notes,
        _ if name.strip_prefix("notes-").is_some_and(|w| goes_on(st, w).is_some()) => What::Notes,
        "menu-note" => {
            crate::notes::made(st, "apps");
            What::Menu(Menu::Note(11))
        }
        "timer" => {
            goes_on(st, "rest-timer")?;
            What::Timer
        }
        "start" => What::Start,
        "search" => {
            st.drafts.insert(Field::Search, TextBox::new("no"));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, "no");
            What::Start
        }
        _ if name.starts_with("search:") => {
            searched(st, &name[7..]);
            What::Start
        }
        "code" => What::Code,
        // What the bar says of a new version, its menu, and how the packet looks: `packet-tip-held`, `packet-menu-news`, `packet-dock-loading`.
        _ if name.starts_with("packet-") => {
            st.update = new_version(!name.ends_with("news"));
            match name.rsplit('-').next() {
                Some("loading") => st.update.stage = Stage::Fetching(0.46),
                Some("held") => st.update.stage = Stage::Held,
                Some("stuck") => st.update.stage = Stage::Failed(tr("The new version did not start, so this one stays").into()),
                Some("news") => st.update.news = true,
                _ => {}
            }
            match name.split('-').nth(1) {
                Some("menu") => What::Menu(Menu::Packet),
                Some("dock") => What::Island(Island::Status),
                _ => {
                    st.update.why = (st.update.stage == Stage::Held).then(|| tr("Something is full screen."));
                    What::Packet
                }
            }
        }
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        // The notes with their scenes: `showcase-n4-p2`, with four of them and the third page; `-offer`, `-loading`, `-stuck`, `-only` without a last page,
        // `-real` those of the next version, `-asks` with the page about the welcome.
        _ if name.starts_with("showcase") => {
            let has = |w: &str| name.split('-').any(|x| x == w);
            let of = |c: char, or: usize| name.split('-').find_map(|x| x.strip_prefix(c)?.parse().ok()).unwrap_or(or);
            let next = include_str!("../../../CHANGELOG.md").split("\n## ").nth(1).and_then(|t| t.split_once('\n')).map_or("", |t| t.1);
            let md = if has("real") { next.into() } else { told(&["clock", "screens", "themes", "clips", "call", "calendar"][..of('n', 4).min(6)], !has("only")) };
            st.update = new_version(true);
            let r = st.update.release.as_mut()?;
            (r.body, r.day) = (md, Some(Date::new(2026, 12, 28)));
            st.update.papers = vec![r.paper()];
            if has("loading") {
                st.update.stage = Stage::Fetching(0.46);
            } else if has("stuck") {
                st.update.stage = Stage::Failed(tr("The new version did not start, so this one stays").into());
            } else if !has("offer") {
                st.update.release = None;
            }
            (st.update.page, st.update.asks) = (of('p', 0), has("asks"));
            What::Update
        }
        // Eighty of all sorts, see `messy`: `clips-many-picked`, `-deleted`, `-search`, `-pictures`.
        _ if name.starts_with("clips-many") => {
            messy(st);
            st.field = Some(Field::Clips);
            if name.contains("search") {
                st.drafts.insert(Field::Clips, TextBox::new("port"));
            }
            if name.contains("pictures") {
                st.sort = Sort::Pictures;
            }
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = 0;
            if name.contains("picked") {
                st.picked = st.clips.iter().skip(2).step_by(2).take(3).chain(st.clips.iter().take(1)).copied().collect();
            }
            // `-at5`: that one is chosen, `-closer`: and shown from close by, `-pointing`: the pointer is on it.
            if let Some(n) = name.split('-').find_map(|p| p.strip_prefix("at")?.parse().ok()) {
                st.selected = n;
            }
            (st.closer, st.pointing) = (name.contains("closer"), name.contains("pointing"));
            if name.contains("deleted") {
                let ids: Vec<u64> = st.clips.iter().skip(1).take(3).copied().collect();
                st.deleted.push(st.stash.take(&ids));
                st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            }
            What::Clips
        }
        // Some passwords among them, none of them real: `secrets-at1`, `-pointing`, `-closer`, `-seen` by the eye, `-search`.
        _ if name.starts_with("secrets") => {
            secrets(st);
            st.field = Some(Field::Clips);
            if name.contains("search") {
                st.drafts.insert(Field::Clips, TextBox::new(&tr("Password").to_lowercase()));
            }
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = name.split('-').find_map(|p| p.strip_prefix("at")?.parse().ok()).unwrap_or(0);
            (st.closer, st.pointing) = (name.contains("closer"), name.contains("pointing"));
            if let Some(id) = st.clips.get(st.selected).filter(|_| name.contains("seen")) {
                st.stash.lift(*id);
            }
            if name.contains("menu") {
                let id = st.clips[st.selected];
                return Some(vec![What::Menu(Menu::Stash(id))]);
            }
            What::Clips
        }
        // The other place of the panel, for `scale=1.5`: `emojis`, `emojis-new` with none used yet, `emojis-search`, `-tone`.
        _ if name.starts_with("emojis") => {
            copy(st);
            st.field = Some(Field::Clips);
            if name.contains("search") {
                st.drafts.insert(Field::Clips, TextBox::new("coeur"));
            }
            if name.contains("nothing") {
                st.drafts.insert(Field::Clips, TextBox::new("xyz"));
            }
            if name.contains("tone") {
                st.emoji.used.tone = 4;
            }
            if !name.contains("new") {
                ["🎉", "👍", "😂", "❤️", "🙏", "🔥", "😅", "👀", "✅", "🤔", "☕", "🚀"].iter().rev().for_each(|s| st.emoji.used.add(s));
            }
            let typed = st.draft(Field::Clips).to_string();
            st.emoji.stand(&typed, 1.5);
            What::Clips
        }
        // The way to it in the bar.
        "clips-widget" => {
            st.cfg.bar.order = vec![Island::Apps, Island::Clips, Island::Chat, Island::System, Island::Status];
            What::Island(Island::Clips)
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "clips-text" | "clips-reading" | "clips-notext" | "clips-nolanguage" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = 0;
            What::Clips
        }
        // `report`, or with some of `filled`, `crash`, `long`, `without`, `opened`, `copied`: `report-filled-opened`.
        _ if name.starts_with("report") => crate::sample::report(st, &name["report".len()..])?,
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Notes
        }
        // Alt+Tab in the bar: `switch`, `switch-15` with that many windows, `-islands`, `-hidden` without a bar, `-small` for one
        // that is minimised, `-far` for one on another desktop, `-at7` for another one that is chosen.
        _ if name.starts_with("switch") => {
            let has = |w: &str| name.split('-').any(|x| x == w);
            windows(st, name.split('-').find_map(|x| x.parse().ok()).unwrap_or(8));
            if has("islands") {
                st.cfg.bar.style = smooth_core::config::BarStyle::Islands;
            }
            if let Some(n) = name.split('-').find_map(|x| x.strip_prefix("at")?.parse().ok()) {
                st.selected = n;
            }
            if has("small") {
                st.selected = 4;
            }
            if has("far") {
                let w = st.wins.remove(1);
                st.far.push((w, 2));
            }
            What::Switch
        }
        // The large one in the middle: `centre`, `centre-15`, `centre-at3`. Its live pictures come from a folder, see `shop.rs`.
        _ if name.starts_with("centre") => {
            windows(st, name.split('-').find_map(|x| x.parse().ok()).unwrap_or(8));
            if let Some(n) = name.split('-').find_map(|x| x.strip_prefix("at")?.parse().ok()) {
                st.selected = n;
            }
            What::Overview
        }
        "windows" => What::Windows("Notes".into()),
        // How the previews look with: one window, three, minimised ones, odd shapes, many.
        _ if name.starts_with("windows-") => {
            let win = |hwnd, title: &str, size, minimized| os::wins::Win { hwnd, title: title.into(), aumid: "Notes".into(), exe: String::new(), pid: 1, minimized, monitor: 1, size };
            let (hd, long) = ((1920.0, 1040.0), "Everything worth packing for two weeks in the mountains, and what can stay at home");
            let mut words = name[8..].split('-');
            let kind = words.next().unwrap_or_default();
            HOVER.set(words.next().and_then(|n| n.parse().ok()));
            let list = match kind {
                "one" => vec![win(900, "Packing list", hd, false)],
                "long" => vec![win(900, long, hd, false)],
                "three" => vec![win(900, "Packing list", hd, false), win(901, long, (1200.0, 900.0), false), win(902, "Recipes", hd, false)],
                "minimised" => vec![win(900, "Packing list", hd, true), win(901, "Recipes", hd, false)],
                "small" => vec![win(900, "Packing list", hd, true)],
                "odd" => vec![win(900, "Timeline", (3440.0, 700.0), false), win(901, "Chat", (420.0, 1300.0), false), win(902, "Timer", (180.0, 90.0), false)],
                _ => (0..11).map(|i| win(900 + i, ["Packing list", "Recipes", "Ideas for the garden"][i as usize % 3], [hd, (900.0, 1000.0), (1400.0, 900.0)][i as usize % 3], i % 5 == 3)).collect(),
            };
            st.owner.retain(|_, a| a != "Notes");
            st.active = list[0].hwnd;
            for w in list {
                st.owner.insert(w.hwnd, "Notes".into());
                st.wins.push(w);
            }
            What::Windows("Notes".into())
        }
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player {
                key: 1,
                app: id.into(),
                title: String::new(),
                artist: String::new(),
                album: false,
                playing: name == "media-preview",
                can_play_pause: true,
                can_prev: true,
                can_next: true,
            });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win {
                hwnd: 401,
                title: "Northern Lights – The Quiet Hours".into(),
                aumid: id.into(),
                exe: String::new(),
                pid: 1,
                minimized: true,
                monitor: 1,
                size: (1280.0, 800.0),
            });
            What::Windows(id.into())
        }
        // The call: `company-3` with so many people, `company-none` without a list. `-old`, `-muted`, `-deafened`, `-waiting`; `-stays`:
        // Discord has a microphone of its own; `-all`: everybody is shown; `-mic`, `-sound`: that list is open; `-many`, `-nothing`: so
        // many devices. `-reads`: Discord is connected and may only be read; `-theirs`: its own devices can be chosen; `-missed`: that
        // has not worked.
        _ if name.starts_with("company-") => {
            let mut words = name[8..].split('-');
            let many = words.next()?;
            let words: Vec<&str> = words.collect();
            let kind = words.iter().find(|w| ["old", "muted", "deafened", "waiting"].contains(w));
            call(st, kind.unwrap_or(&"on"), 64);
            if many != "none" {
                company(st, many.parse().ok()?);
            }
            devices(st, words.contains(&"stays"));
            if words.contains(&"reads") {
                st.company.right = smooth_core::company::Right::Missing;
            }
            if words.contains(&"theirs") {
                theirs(st);
            }
            st.company.missed = words.contains(&"missed").then(|| words.contains(&"sound") as usize);
            if words.contains(&"all") {
                st.unfolded.push(views::company::PEOPLE);
            }
            for side in st.line.iter_mut().flatten() {
                if words.contains(&"nothing") {
                    side.devices.clear();
                } else if words.contains(&"many") {
                    let more = |n: usize| {
                        (n..n + 14)
                            .map(|i| os::line::Device { id: i.to_string(), name: format!("Une entrée au nom vraiment très long, la numéro {i} (Voicemeeter Virtual ASIO)"), headphones: false })
                    };
                    side.devices.extend(more(side.devices.len()));
                }
            }
            for (word, list) in ["mic", "sound"].into_iter().zip(views::company::LISTS) {
                if words.contains(&word) {
                    st.unfolded.push(list);
                }
            }
            What::Widget(Island::Discord)
        }
        _ if name.starts_with("join-") => joining(st, &name[5..])?,
        // Discord with its switches: `discord-on`, `-muted`, `-deafened`, `-waiting`, `-silent`, `-minimised`, and `-media`.
        _ if name.starts_with("discord-") => {
            discord(st, &name[8..]);
            What::Windows("Discord".into())
        }
        _ if name.starts_with("closing") => closing(st, name)?,
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        // The screen is kept on: `awake-quick`, `awake-stay-quick`, and any other view, such as `awake-bar`.
        _ if name.starts_with("awake-") => {
            let (now, rest) = (os::util::now(), &name["awake-".len()..]);
            st.awake = Some(smooth_core::store::Awake::new(now, Some(42 * 60)));
            let Some(stay) = rest.strip_prefix("stay-") else { return pick(st, rest) };
            st.awake = Some(smooth_core::store::Awake::new(now, None));
            return pick(st, stay);
        }
        _ if name.starts_with("controls-") => controls(st, &name[9..])?,
        "tray-quick" | "tray-pins" | "tray-bar" => {
            for (id, label) in [
                ("Microsoft.Windows.Explorer", "Explorer"),
                (r"C:\Windows\System32\notepad.exe", "Notepad"),
                (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
                ("MSEdge", "Microsoft Edge"),
                (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
                (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
            ] {
                let Some(p) = crate::icons::load(id, None) else { continue };
                let i = st.tray.len();
                st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
                let mut icon = os::tray::Icon::default();
                icon.tip = label.into();
                icon.pin_key = id.into();
                icon.image = Some(Arc::new(p));
                st.tray.push(icon);
                if matches!(i, 0 | 2 | 3) {
                    st.cfg.bar.toggle_tray_pin(id);
                }
            }
            match name {
                "tray-bar" => {
                    st.cfg.bar.order.retain(|i| !matches!(i, Island::Wallpaper | Island::Github | Island::Ai));
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                "tray-quick" => What::Quick(Quick::Main),
                _ => What::Quick(Quick::Tray),
            }
        }
        "wifi" | "wifi-refreshing" => {
            st.net.scanning = name == "wifi-refreshing";
            What::Quick(Quick::Wifi)
        }
        "bluetooth" => What::Quick(Quick::Bluetooth),
        // Five devices, long names, one nearly empty.
        "bluetooth-batteries" | "bluetooth-batteries-off" | "battery-quick" => {
            st.devices = demo_batteries();
            st.net.bluetooth = Some(name != "bluetooth-batteries-off");
            What::Quick(if name == "battery-quick" { Quick::Main } else { Quick::Bluetooth })
        }
        "mixer" | "mixer-empty" => {
            st.mixer = true;
            if name == "mixer-empty" {
                st.sound.sessions.clear();
            }
            What::Quick(Quick::Main)
        }
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu" => {
            let f = smooth_platform::frames::Frame { can_minimize: true, can_maximize: true, can_close: true, ..Default::default() };
            st.frames = st.windows_on("Notes", 1).iter().map(|w| (w.hwnd, f)).collect();
            What::Menu(Menu::App("Notes".into()))
        }
        "menu-clock" => What::Menu(Menu::Bar(Some(Island::Status))),
        "menu-system" => What::Menu(Menu::Bar(Some(Island::System))),
        // On the picture of a window: `menu-window`, or `menu-window-large` for a maximised one.
        "menu-window" | "menu-window-large" => {
            let h = st.windows_on("Notes", 1)[0].hwnd;
            let f = smooth_platform::frames::Frame { maximized: name.ends_with("large"), can_minimize: true, can_maximize: true, can_close: true, ..Default::default() };
            desk(st);
            st.displays.truncate(2);
            st.frames = vec![(h, f)];
            What::Menu(Menu::Window(h))
        }
        // With what the app has to offer itself: `menu-jumps`, or `menu-jumps-top` under a bar at the top.
        "menu-jumps" | "menu-jumps-top" => {
            if name.ends_with("top") {
                st.cfg.bar.edge = smooth_core::config::Edge::Top;
            }
            st.jumps = Some(made_jumps());
            What::Menu(Menu::App("Notes".into()))
        }
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code  Win+2".into()),
        // Any other view with one of the small tips in it: `tip-faces-home`, `tip-volume-quick`, `tip-take-arrivals-one`…
        _ if name.starts_with("tip-") => {
            let (id, rest) = name[4..].split_once('-')?;
            st.tip = Some(smooth_core::tips::ALL.iter().find(|r| r.id == id)?.tip);
            return pick(st, rest);
        }
        "level" | "level-quiet" | "level-silent" => {
            goes_on(st, name.split_once('-').map_or("loud", |n| n.1))?;
            What::Level
        }
        // Windows can be asked, and somebody is muted; `settings-alerts-once` when it keeps its own to itself.
        "settings-alerts-twice" | "settings-alerts-once" => {
            (st.noted.windows, st.cfg.alerts.follow_windows) = (Some(name.ends_with("once")), !name.ends_with("once"));
            st.cfg.alerts.muted = vec!["MSEdge".into()];
            What::Settings(Page::Alerts)
        }
        // More small tiles to choose from than there is room for.
        "settings-tiles" => {
            st.links = demo_links();
            What::Settings(Page::Look)
        }
        // The longest words for which windows a bar shows.
        "settings-forbidden" => {
            (st.starts, st.neighbour) = (Some(os::package::Starts::Forbidden), true);
            What::Settings(Page::General)
        }
        "settings-install" => {
            (st.loose, st.adrift) = (true, true);
            What::Settings(Page::General)
        }
        // With several screens, Alt+Tab can keep to one of them.
        "settings-keys-screens" => {
            desk(st);
            st.cfg.general.alt_tab_of = smooth_core::config::AltTabOf::Here;
            What::Settings(Page::Keys)
        }
        // Finished downloads: `arrivals`, `arrivals-one`, `arrivals-list`, `arrivals-quiet`, and the menu of one that would do something.
        // On their way: `arrivals-coming`, `arrivals-coming-list`, and with `-quiet`, `-unknown`, `-several`, `-paused` or `-failed`.
        "arrivals"
        | "arrivals-one"
        | "arrivals-list"
        | "arrivals-quiet"
        | "arrivals-menu"
        | "arrivals-all"
        | "arrivals-coming"
        | "arrivals-coming-list"
        | "arrivals-coming-quiet"
        | "arrivals-coming-0"
        | "arrivals-coming-15"
        | "arrivals-coming-50"
        | "arrivals-coming-80"
        | "arrivals-coming-100"
        | "arrivals-coming-unknown"
        | "arrivals-coming-several"
        | "arrivals-coming-paused"
        | "arrivals-coming-failed" => {
            arrived(st, name);
            What::Menu(if name == "arrivals-all" { Menu::Arrivals } else { Menu::Arrival(st.arrivals.shelf.items[1.min(st.arrivals.shelf.items.len() - 1)].id) })
        }
        // With the toolbox on the bar, what there is to choose about it.
        "settings-bar-tools" => {
            pick(st, "toolbox")?;
            st.toolbox.folder = r"C:\Users\Camille\Pictures\Screenshots".into();
            What::Settings(Page::Bar)
        }
        "settings-bar-main" | "settings-bar-own" => {
            use smooth_core::config::AppsOn;
            st.cfg.bar.apps_on = if name.ends_with("main") { AppsOn::MainAndOwn } else { AppsOn::Own };
            What::Settings(Page::Bar)
        }
        n if n.starts_with("welcome") => return first_card(st, &n[7..]),
        _ => match name.split_once('-') {
            Some(("settings", p)) => What::Settings(page(p)?),
            Some(("widget", i)) => What::Widget(island(i)?),
            // What goes on beside the clock: the widget alone, the bar with all its neighbours, and the centre.
            Some((where_, mode)) if matches!(where_, "clock" | "system" | "dock" | "centre") => {
                goes_on(st, mode)?;
                match where_ {
                    "system" => What::Island(Island::System),
                    "clock" => What::Island(Island::Status),
                    "dock" => return Some(vec![]),
                    _ => What::Home,
                }
            }
            _ => return None,
        },
    }])
}

/// The assistants, one word after the other: `chat-long-list`. Nobody said any of this.
fn chat(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::chat::{End, Maker, Message, Model, Picture as Shown, Talk, Trouble};
    let words: Vec<&str> = name.split('-').skip(1).collect();
    let has = |w: &str| words.contains(&w);
    let model = |id: &str, name: &str, first| Model { id: id.into(), name: name.into(), eyes: true, room: 64_000, first, paid: None };
    let c = &mut st.chat;
    use crate::chat::{Entry, Held, Stage};
    use smooth_core::accounts::{Gate, Snag};
    let step = |g, s| Some(Entry::new(g, s));
    c.entry = words.iter().find_map(|w| match *w {
        "fetching" => step(Gate::Helper, Stage::Fetching(34_000_000, 78_069_192)),
        "checking" => step(Gate::Helper, Stage::Checking),
        "arrived" => step(Gate::Helper, Stage::Waiting),
        "browser" => step(Gate::ChatGpt, Stage::Browser),
        "ready" => step(Gate::ChatGpt, Stage::Ready),
        "plan" => step(Gate::ChatGpt, Stage::Failed(Snag::Plan)),
        "denied" => step(Gate::ChatGpt, Stage::Failed(Snag::Denied)),
        "full" => step(Gate::Helper, Stage::Failed(Snag::Room(426))),
        "wrong" => step(Gate::Helper, Stage::Failed(Snag::False)),
        "stopped" => step(Gate::Helper, Stage::Failed(Snag::Cut)),
        _ => None,
    });
    if has("first") && has("ready") {
        (c.signed, st.cfg.chat.maker) = (true, Maker::ChatGpt);
    }
    if !has("first") {
        let all = [
            vec![
                model("a", "Claude Opus 5.6", true),
                model("b", "Claude Sonnet 5.6", false),
                model("c", "Claude Haiku 5.5", false),
                model("d", "Claude Fable 5.2", false),
                model("e", "Claude Opus 5.5", false),
                model("f", "Claude Opus 5", false),
                model("g", "Claude Sonnet 5", false),
            ],
            vec![model("a", "GPT-5.6 Sol", true), model("b", "GPT-5.6 Luna", false), model("c", "GPT-5.5", false)],
            vec![],
            if has("router") {
                st.cfg.chat.maker = Maker::Router;
                let costs = |m: Model, p| Model { paid: Some(p), ..m };
                vec![
                    costs(model("a", "GLM 5.3", true), false),
                    costs(model("b", "Gemma 4 26B A4B", false), false),
                    costs(model("c", "Nemotron 3.5 Super VL", false), false),
                    costs(model("d", "INTELLECT-4", false), false),
                    costs(model("e", "Claude Opus 5.6", false), true),
                    costs(model("f", "GPT-6.3 Astra", false), true),
                ]
            } else {
                vec![]
            },
        ];
        if has("account") {
            c.signed = true;
            st.cfg.chat.maker = Maker::ChatGpt;
        }
        if has("helper") {
            c.helper = smooth_platform::helper::State { version: Some("0.180.0"), bytes: 100_237_312, signed_in: true, ..Default::default() };
            (st.cfg.chat.codex, st.cfg.chat.maker) = (true, Maker::ChatGpt);
        }
        for (s, v) in c.sites.iter_mut().zip(all) {
            (s.key, s.models) = (!v.is_empty(), (!v.is_empty()).then_some(Ok(v)));
        }
    }
    let now = os::util::now();
    let ask = |text: &str| Message { mine: true, text: text.into(), at: now, ..Default::default() };
    let say = |maker, text: &str, end| Message { maker, text: text.into(), at: now, end, ..Default::default() };
    let long = include_str!("answer.md");
    let mut first = vec![
        ask("Comment trier un très gros fichier CSV sans tout charger en mémoire ? J’ai 40 Go de relevés et 16 Go de RAM."),
        say(
            if has("account") || has("helper") {
                Maker::ChatGpt
            } else if has("router") {
                Maker::Router
            } else {
                Maker::Claude
            },
            long,
            End::Whole,
        ),
    ];
    if has("short") {
        first[1].text = "Oui, avec un tri externe : le fichier est découpé en morceaux triés un par un, puis fusionnés.".into();
    }
    if has("picture") {
        let p = st.cover.as_ref().map(|c| c.1.clone())?;
        let (w, h) = (640, 400);
        first[0].pictures = vec![Shown { file: "one".into(), kind: "image/png".into(), w, h }];
        c.seen.borrow_mut().insert("one".into(), Some(p.clone()));
        c.pictures = vec![(Shown { file: "one".into(), kind: "image/png".into(), w, h }, p)];
    }
    if has("streaming") {
        let half = long.char_indices().nth(1100).map_or(long.len(), |c| c.0);
        first[1].text = long[..half].into();
    }
    if has("waiting") {
        first[1].text.clear();
    }
    let trouble = |t| End::Trouble(t);
    let end = words.iter().find_map(|w| {
        Some(match *w {
            "offline" => trouble(Trouble::Offline),
            "limit" => trouble(Trouble::Limit(Some(now + st.now - os::util::to_local(now) + 4500))),
            "used" => trouble(Trouble::Used(has("helper").then(|| now + st.now - os::util::to_local(now) + 4500))),
            "signedout" => trouble(Trouble::SignIn),
            "key" => trouble(Trouble::BadKey),
            "credit" => trouble(Trouble::NoCredit),
            "lost" => trouble(Trouble::Lost),
            "refused" => trouble(Trouble::Refused),
            "cut" => End::Long,
            _ => return None,
        })
    });
    if let Some(e) = end {
        first[1].end = e;
        first[1].text = if matches!(e, End::Long | End::Trouble(Trouble::Lost)) {
            "Le plus simple est un **tri externe** : le fichier est découpé en morceaux qui tiennent en mémoire, chacun est trié, puis tous sont".into()
        } else {
            String::new()
        };
    }
    let day = 86_400;
    let talk = |id: &str, title: &str, used: i64, messages: Vec<Message>| Talk { id: id.into(), title: title.into(), named: false, used, messages };
    let short = |m| vec![ask("…"), say(m, "…", End::Whole)];
    let mut talks = vec![
        talk("1", "Comment trier un très gros fichier CSV sans tout charger en mémoire", now, first),
        talk("2", "Lettre de résiliation de l’assurance habitation", now - 3 * 3600, short(Maker::ChatGpt)),
        talk("3", "Idées de repas pour la semaine, sans lactose", now - day, short(Maker::Claude)),
        talk("4", "Pourquoi mon joint de fenêtre laisse-t-il passer l’air ?", now - 2 * day, short(Maker::Gemini)),
        talk("5", "Itinéraire de quatre jours dans les Cévennes avec Anne-Charlotte", now - 6 * day, short(Maker::Claude)),
        talk("6", "SQL", now - 12 * day, short(Maker::ChatGpt)),
        talk("7", "Relire mon discours pour le mariage de Jean-Baptiste", now - 20 * day, short(Maker::Claude)),
    ];
    if has("none") {
        talks.clear();
    }
    let open = (!talks.is_empty() && !has("new") && !has("first")).then_some(0);
    c.list = has("list");
    c.choosing = has("choosing");
    c.more = has("more");
    if has("naming") {
        c.naming = Some("3".into());
        st.drafts.insert(Field::ChatName, TextBox::new("Repas sans lactose"));
    }
    c.gone = has("gone").then(|| talks.remove(1));
    crate::chat::pretend(c, talks, open, has("streaming") || has("waiting"));
    let mut t = TextBox::tall("");
    if has("written") {
        t.insert("Et si les lignes n’ont pas toutes la même longueur ?\nCertaines contiennent des retours à la ligne entre guillemets, d’autres sont vides, et une bonne partie vient d’un vieux logiciel de caisse qui écrit en Latin-1.");
    }
    if has("asked") {
        let q = "Comment choisir une bonne poêle pour la cuisine de tous les jours ?";
        t = TextBox::tall(q);
        c.held = Some(Held::Draft(q.into()));
    }
    if has("ways") {
        st.unfolded.push(crate::chat::WAYS);
    }
    if has("editing") {
        c.editing = Some("1".into());
    }
    st.drafts.insert(Field::Chat, t);
    st.field = Some(if has("naming") { Field::ChatName } else { Field::Chat });
    Some(match (has("settings"), has("bar")) {
        (true, _) => What::Settings(Page::Chat),
        (_, true) => {
            c.unseen = has("news").then(|| "1".into());
            What::Island(Island::Chat)
        }
        _ => What::Chat,
    })
}
/// What goes on, one word after the other: `clock-timer-code`. Whatever is not named is not there.
fn home(st: &mut State, words: &str) -> Option<What> {
    use smooth_core::config::{Clock, Face};
    for w in words.split('-') {
        match w {
            "dial" => st.cfg.home.face = Face::Dial,
            "ring" => st.cfg.home.face = Face::Ring,
            "fill" => st.cfg.home.face = Face::Fill,
            "rolls" => st.cfg.home.face = Face::Rolls,
            "course" => (st.cfg.home.face, st.cfg.weather.town) = (Face::Course, None),
            "disc" => st.cfg.home.face = Face::Disc,
            "tracks" => st.cfg.home.face = Face::Tracks,
            "flaps" => st.cfg.home.face = Face::Flaps,
            "words" => st.cfg.home.face = Face::Words,
            "dots" => st.cfg.home.face = Face::Dots,
            "day" => (st.cal.chosen, st.field) = (true, Some(Field::Add)),
            "other" => (st.cal.chosen, st.field, st.day) = (true, Some(Field::Add), st.today().add(1)),
            "join" => joins(st),
            "seconds" => st.now += 37,
            "session" => st.timer = Some(Timer::new(1500, Duration::from_millis(1_111_900), true, st.now)),
            "paused" => st.timer.as_mut()?.pause(st.now),
            "calm" => st.field = None,
            "free" => (st.cal.chosen, st.field, st.day) = (true, Some(Field::Add), st.today().add(9)),
            "far" => st.cal.page = Some(st.today().add_months(2)),
            "empty" => (st.todos, st.own, st.events) = (vec![], vec![], vec![]),
            "twelve" => st.cfg.general.clock = Clock::H12,
            "north" => st.place = (69.65, 18.96),
            // How large the screen is.
            _ if w.strip_prefix(['w', 'h']).is_some_and(|n| n.parse::<f32>().is_ok()) => {}
            // `at2130`: half past nine in the evening.
            _ => {
                let t: i64 = w.strip_prefix("at")?.parse().ok()?;
                st.now = st.today().at(t / 100 * 60 + t % 100);
            }
        }
    }
    Some(What::Home)
}
/// A meeting that is about to begin.
fn joins(st: &mut State) {
    let e = &mut st.events[0];
    (e.start, e.end, e.link) = (st.now + 120, st.now + 2820, Some("https://meet.google.com/abc-defg-hij".into()));
}
fn goes_on(st: &mut State, words: &str) -> Option<()> {
    (st.code, st.timer) = (None, None);
    st.seen = st.notes.iter().map(|n| n.id).collect();
    if !st.cfg.bar.order.contains(&Island::Wallpaper) || words.contains("small") {
        st.cfg.bar.order = Config::default().bar.row.order;
    }
    // The review is not about to begin unless asked for.
    st.events[0].start += 40 * 60;
    let soon = Instant::now() + Duration::from_secs(60);
    for word in words.split('-') {
        match word {
            // Nothing at all.
            "rest" => st.track = None,
            // What is said about a device running low.
            "battery" => {
                let devices = demo_batteries();
                let low: Vec<_> = devices.iter().filter(|d| d.low()).collect();
                let (title, body) = views::quick::low_words(&low);
                let note =
                    smooth_platform::notify::Note { id: 0, app: smooth_core::NAME.into(), aumid: String::new(), title, body, at: os::util::now(), face: None, link: None, launch: None, tray: None };
                st.toast = Some(Toast { note, until: soon, to: To::Sender });
            }
            "music" | "small" => {}
            // The clock in its other sizes.
            "less" => st.cfg.bar.resize(Island::Status, smooth_core::config::Width::Compact),
            "more" => st.cfg.bar.resize(Island::Status, smooth_core::config::Width::Wide),
            // Some widgets on a dock: the music, the apps, the system, the clock and the limits.
            "some" => {
                st.cfg.bar.order = vec![Island::Music, Island::Apps, Island::System, Island::Status, Island::Ai];
                st.cfg.bar.resize(Island::Ai, smooth_core::config::Width::Compact);
            }
            "islands" => st.cfg.bar.style = smooth_core::config::BarStyle::Islands,
            "pins" => {
                (st.lists, st.track) = (true, None);
                (st.up_next, st.cfg.music.pins) = made_pins(st, 3);
                st.up_next.iter_mut().flatten().for_each(|n| n.plays = false);
            }
            "message" => st.toast = st.notes.first().map(|n| Toast { note: n.clone(), until: soon, to: To::Sender }),
            "count" => st.seen.clear(),
            // Several came while the computer was locked.
            "away" => st.toast = Some(Toast { note: crate::missed::line(3), until: soon, to: To::List }),
            "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
            "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
            "code" => st.code = Some(Code { digits: "482913".into(), from: "GitHub".into(), copied: false, by_itself: false, until: soon, mail: false, way: None }),
            "volume" => st.volume_until = Some(soon),
            // That of an app: `dock-some-loud`. "quiet" is muted, "silent" has no sound, "above" has no music on the bar.
            "loud" | "quiet" | "silent" => {
                let loud = smooth_core::mixer::Loud { volume: 0.62, muted: word == "quiet" };
                st.level = Some(crate::state::Level { app: "Notes".into(), note: None, monitor: 1, loud: (word != "silent").then_some(loud), over: st.cfg.bar.order.contains(&Island::Music) });
            }
            // How far programs are, one state after the other.
            "loads" => st.loads = made_loads(st),
            "timer" => st.timer = Some(Timer::new(1500, Duration::from_millis(1_111_900), true, st.now)),
            "paused" => st.timer.as_mut()?.pause(st.now),
            // The timer is pointed at.
            "ontimer" => {
                HOVER.set(Some(0));
                st.on_timer = Some(1);
            }
            "event" => st.events[0].start = st.now + 720,
            "join" => joins(st),
            "shot" => copy(st),
            // From several apps, with long ones among them; `apart` with one unfolded, `whole` with all of an app, `mute` just after one was muted.
            "apps" | "apart" | "whole" | "mute" => crate::notes::made(st, word),
            // More notifications than there is room for.
            "many" => {
                let more: Vec<_> = st.notes.iter().chain(&st.notes).map(|n| os::notify::Note { at: n.at - 7200, ..n.clone() }).collect();
                st.notes.extend(more);
                st.notes.iter_mut().enumerate().for_each(|(i, n)| n.id = i as u32 + 1);
            }
            "lit" => HOVER.set(Some(ALL)),
            "empty" => {
                (st.notes, st.todos, st.own, st.events) = (vec![], vec![], vec![], vec![]);
            }
            "copied" => {
                let note = os::notify::Note {
                    id: 0,
                    app: smooth_core::NAME.into(),
                    aumid: String::new(),
                    title: tr("Text copied").into(),
                    body: "Réunion décalée à l’été prochain · Voici les numéros".into(),
                    at: os::util::now(),
                    face: None,
                    link: None,
                    launch: None,
                    tray: None,
                };
                st.toast = Some(Toast { note, until: soon, to: To::Sender });
            }
            "watched" => st.in_use.screen = vec!["Teams".into()],
            _ if join(st, word).is_some() => {}
            // As wide as the screen, `w900`, see `paint`.
            _ if word.strip_prefix('w').is_some_and(|w| w.parse::<f32>().is_ok()) => {}
            _ => return None,
        }
    }
    st.cfg.alerts.agents = Agents::All;
    Some(())
}

/// One app is busy, one is running, one waits, one has failed.
fn made_loads(st: &State) -> std::collections::BTreeMap<isize, smooth_core::progress::Load> {
    use smooth_core::progress::{Kind, Load};
    let all = [(Kind::Running, 62), (Kind::Paused, 45), (Kind::Failed, 30), (Kind::Busy, 0), (Kind::Running, 8)];
    let open = st.tasks.iter().filter_map(|t| t.windows.first());
    open.zip(all).map(|(w, (kind, percent))| (*w, Load { kind, percent })).collect()
}
/// Nobody's files.
pub(crate) fn made_jumps() -> crate::jumps::Jumps {
    use smooth_platform::jumps::{Entry, Go, Head, Section};
    let (fr, file) = (smooth_core::i18n::language_code() == "fr", |t: &str| Entry { title: t.into(), icon: None, go: Go::File(format!("C:\\{t}")) });
    let files = |all: [&str; 4]| all.map(file).to_vec();
    let recent = if fr {
        files(["Liste des courses.txt", "Budget du voyage en Islande, version finale.xlsx", "Recette du pain.md", "Idées pour le jardin.txt"])
    } else {
        files(["Shopping list.txt", "Budget for the trip to Iceland, final version.xlsx", "Bread recipe.md", "Ideas for the garden.txt"])
    };
    let tasks = if fr { ["Nouvelle note", "Nouvelle liste"] } else { ["New note", "New list"] };
    crate::jumps::Jumps::new(
        "Notes".into(),
        vec![Section { head: Head::Recent, entries: recent }, Section { head: Head::Tasks, entries: tasks.map(|t| Entry { title: t.into(), icon: None, go: Go::Link(Default::default()) }).to_vec() }],
    )
}

/// `join.status.start`: these are one widget. `onto.status.start`: the first is in the hand, over the second.
fn join(st: &mut State, word: &str) -> Option<()> {
    let find = |s: &str| [Island::Start].iter().chain(Island::ALL).copied().find(|i| format!("{i:?}").to_lowercase() == s);
    let (what, all) = word.split_once('.')?;
    let all = all.split('.').map(find).collect::<Option<Vec<_>>>()?;
    match (what, &all[..]) {
        // The first of them stays where it is.
        ("join", all) => all.windows(2).for_each(|p| st.cfg.bar.join(p[1], p[0], true)),
        ("onto", [who, to]) => {
            let at = |i| st.cfg.bar.order.iter().position(|o| *o == i);
            (st.arranging, st.held, st.joining) = (Some(1), Some(*who), Some((*who, *to, *to == Island::Start || at(*who) > at(*to))));
        }
        _ => return None,
    }
    Some(())
}

/// Start under its band, on a day like any other: `day`, `day-none` (no tasks, no workspaces, nothing opened), `day-tasks`
/// (nothing opened lately), `day-files` (nothing to do), `day-bare` (no wallpaper), `day-am` (with half days), and
/// `day-search:facture`, `day-none-lone` (one pin), `day-nowall` (the wallpaper switched off). More than one can be said:
/// `day-none-bare`.
fn day(st: &mut State, name: &str) -> Option<What> {
    let (words, typed) = name.split_once(':').map_or((name, None), |(a, b)| (a, Some(b)));
    crate::sample::pick(st, "spaces")?;
    let kept = std::mem::take(&mut st.apps);
    searched(st, typed.unwrap_or_default());
    let known: Vec<_> = kept.into_iter().filter(|a| st.apps.iter().all(|b| b.id != a.id)).collect();
    st.apps.extend(known);
    let fr = smooth_core::i18n::language_code() == "fr";
    for (exe, en, name) in [("mstsc", "Remote Desktop Connection", "Connexion Bureau à distance"), ("msinfo32", "System Information", "Informations système")] {
        let at = format!(r"C:\Windows\System32\{exe}.exe");
        st.apps.push(os::apps::App { id: at.clone(), name: if fr { name } else { en }.into(), target: at, ..Default::default() });
    }
    st.cfg.bar.start_pins = Some(st.apps.iter().take(14).map(|a| a.id.clone()).collect());
    st.cfg.look.start = smooth_core::config::Start::Band;
    let file = |dir: &str, name: &str| (name.to_string(), format!(r"C:\Users\Ada\{dir}\{name}"));
    st.recent = vec![
        file("Documents", "Compte rendu de l’assemblée générale des copropriétaires du 12 mai (version corrigée).docx"),
        file("Downloads", "Facture électricité mai.pdf"),
        file(r"Documents\Maison", "Devis toiture.xlsx"),
        file("Pictures", "IMG_20260511_184502.jpg"),
        file("Documents", "notes.txt"),
    ];
    let today = st.today();
    st.todos = [("Rappeler le plombier", false), ("Relire le contrat et l’envoyer signé avant ce soir", false), ("Acheter du pain", true)]
        .map(|(t, done)| Todo { text: t.into(), day: today, done, ..Default::default() })
        .to_vec();
    for w in words.split('-').skip(1) {
        match w {
            "none" => {
                st.spaces = Default::default();
                (st.recent, st.todos, st.events, st.own) = (vec![], vec![], vec![], vec![]);
            }
            "tasks" => st.recent = vec![],
            "files" => (st.todos, st.events, st.own) = (vec![], vec![], vec![]),
            "bare" => (st.wallpaper, st.scene) = (None, None),
            // One pinned app and nothing else chosen.
            "lone" => {
                st.cfg.bar.start_pins = Some(vec![st.apps.iter().find(|a| a.name.to_lowercase().contains("explor")).unwrap_or(&st.apps[0]).id.clone()]);
                // As many apps as on a PC, with the same pictures again.
                for (i, a) in st.apps.clone().into_iter().enumerate() {
                    let id = format!("more{i}");
                    st.cfg.bar.icons.insert(id.clone(), a.id);
                    st.apps.push(os::apps::App { id, name: format!("{} 2", a.name), ..a });
                }
            }
            w if folders(st, w) => {}
            "nowall" => st.cfg.search.band = smooth_core::config::Band::None,
            "am" => st.cfg.general.clock = smooth_core::config::Clock::H12,
            "plain" => st.cfg.look.start = smooth_core::config::Start::Plain,
            "search" => {}
            "next" => st.now += 60,
            _ => return None,
        }
    }
    if typed.is_none() {
        st.drafts.remove(&Field::Search);
        st.results = vec![];
    }
    // The files are nowhere, but others of their kind look the same.
    for (name, path) in st.recent.clone() {
        let like = std::env::temp_dir().join(format!("buttersmooth-kind-{}-{name}", std::process::id()));
        let _ = std::fs::write(&like, "");
        let i = crate::icons::load(&like.to_string_lossy(), None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
        let _ = std::fs::remove_file(&like);
        st.icons.borrow_mut().insert(path, i);
    }
    Some(What::Start)
}
/// The folders of Start: `day-folder`, and after that `-many` (forty pins), `-card` (it is open), `-name` (it is written), `-onto` and `-into`
/// (something hangs over an app, over the folder), `-gap` (or between two), `-offer`.
fn folders(st: &mut State, word: &str) -> bool {
    use crate::pins::Held;
    use smooth_core::folders::{Folder, Key, Place};
    let pins = st.cfg.bar.start_pins.clone().unwrap_or_default();
    match word {
        "folder" => {
            let of = |words: &[&str]| -> Vec<String> { words.iter().filter_map(|w| st.apps.iter().find(|a| a.name.to_lowercase().contains(w))).map(|a| a.id.clone()).collect() };
            let tools = of(&["remote", "distance", "information", "calc", "notepad", "bloc", "paint"]);
            let others = of(&["code", "github", "terminal"]);
            let mut all: Vec<String> = pins.into_iter().filter(|p| !tools.contains(p) && !others.contains(p)).collect();
            all.splice(2..2, tools.iter().cloned());
            all.splice(1..1, others.iter().cloned());
            st.cfg.bar.start_pins = Some(all);
            let name = |id: u32, apps: Vec<String>, st: &State| Folder { id, name: st.suggested(&apps), apps };
            st.pins.folders.all = vec![Folder { name: "Outils".into(), ..name(1, tools, st) }, name(2, others, st)];
        }
        "many" => {
            let mut all = pins.clone();
            for i in 0..40usize.saturating_sub(pins.len()) {
                let (id, like) = (format!("many{i}"), st.apps[i % st.apps.len()].clone());
                st.cfg.bar.icons.insert(id.clone(), like.id.clone());
                st.apps.push(os::apps::App { id: id.clone(), ..like });
                all.push(id);
            }
            st.cfg.bar.start_pins = Some(all);
        }
        "card" => st.pins.open = Some(1),
        "name" => {
            st.pins.open = Some(1);
            let mut t = TextBox::new(&st.folder_name(st.board().folder(1).unwrap()));
            t.select_all();
            st.drafts.insert(Field::Folder, t);
            st.field = Some(Field::Folder);
        }
        "onto" | "into" | "gap" => {
            let b = st.board();
            let key = b.0.iter().rev().find_map(|e| e.app()).unwrap().to_string();
            let onto = b.0.iter().map(|e| e.key()).find(|k| matches!(k, Key::Folder(1)) == (word == "into") && !matches!(k, Key::Folder(2)));
            let gap = if word == "gap" { Some(Place::Top(3)) } else { b.place(&Key::App(key.clone())) };
            st.pins.held = Some(Held::new(Key::App(key), gap, onto.filter(|_| word != "gap")));
        }
        "offer" => st.pins.offer = true,
        _ => return false,
    }
    true
}
/// The faces of the player: `face-cover`, `face-colour`, `face-wave`, with whose music it is and what is said of it:
/// `face-colour-spotify`, `face-cover-tube-long`, `face-wave-bare-live`, `face-cover-film`, `-second` (another song).
fn face(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::config::Player;
    let words: Vec<&str> = name.split('-').skip(1).collect();
    let way = match *words.first()? {
        "cover" => Player::Cover,
        "colour" => Player::Colour,
        "wave" => Player::Wave,
        _ => return None,
    };
    if words.contains(&"spotify") {
        spotify(st, "spotify-queue")?;
    } else if words.contains(&"tube") {
        tube(st, "tube")?;
    }
    for w in &words[1..] {
        match *w {
            "spotify" | "tube" => {}
            "film" => film(st),
            "second" => second(st),
            "bare" => st.cover = None,
            "grey" => st.cover.as_mut()?.2 = None,
            _ => {
                let t = st.track.as_mut()?;
                match *w {
                    "paused" => t.playing = false,
                    "live" => (t.live, t.duration, t.can_seek) = (true, 0.0, false),
                    "long" => {
                        (t.title, t.artist) =
                            ("Everything the Harbour Remembers When the Last Boat Has Gone Home for the Winter".into(), "The Quiet Hours, Harbour Choir, Ada & the Tidewater Orchestra".into())
                    }
                    "ends" => (t.shuffle, t.repeat) = (Some(true), Some(os::media::Repeat::One)),
                    "words" => st.lyrics.open = true,
                    "next" => {
                        (t.title, t.artist, t.position) = ("Tidewater".into(), "Harbour Choir".into(), 4.0);
                        let (p, ..) = st.cover.take()?;
                        let mut p = (*p).clone();
                        p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].rotate_left(1));
                        let tint = smooth_core::color::accent(&p.rgba());
                        st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                    }
                    "others" => t.others = vec![os::media::Other { key: 2, app: "Spotify.exe".into(), title: "Tidewater".into(), artist: "Ada".into(), album: true, playing: false }],
                    _ => return None,
                }
            }
        }
    }
    (st.cfg.look.player, st.face) = (way, true);
    Some(What::Player)
}
/// The music in the bar on its way to its buttons, `music-50` in percent, with what matters about it:
/// `music-100-paused-one-dock`. With `dock` or `bar` its neighbours are there too.
fn music(st: &mut State, name: &str) -> Option<Vec<What>> {
    use os::media::Repeat;
    st.code = None;
    let mut t = st.track.as_mut()?;
    let (mut whole, mut at) = (false, 0.0);
    for word in name.split('-').skip(1) {
        match word {
            "paused" => t.playing = false,
            "one" => t.repeat = Some(Repeat::One),
            "off" => t.repeat = Some(Repeat::Off),
            "long" => t.title = "Northern Lights over the Quiet Harbour of an Island Far Away".into(),
            "short" => (t.title, t.artist) = ("Io".into(), "Ada".into()),
            // Players that can do less: a stream, a page in the browser.
            "locked" => (t.can_prev, t.can_next, t.can_seek, t.repeat) = (false, false, false, None),
            "live" => (t.duration, t.can_seek, t.repeat) = (0.0, false, None),
            "start" => t.position = 1.0,
            "film" => {
                film(st);
                t = st.track.as_mut()?;
            }
            "second" => {
                second(st);
                t = st.track.as_mut()?;
            }
            "bare" => st.cover = None,
            "dock" => (whole, st.cfg.bar.order) = (true, Config::default().bar.row.order),
            "bar" => (whole, st.cfg.bar.style) = (true, smooth_core::config::BarStyle::Islands),
            n => at = n.parse::<f32>().ok()? / 100.0,
        }
    }
    if at > 0.0 {
        let w = views::bar::size(
            st,
            &Gfx::fonts().ok()?,
            Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false },
            Island::Music,
        )
        .0;
        st.controls = Some(Controls { monitor: 1, w, at });
    }
    Some(if whole { vec![] } else { vec![What::Island(Island::Music)] })
}

/// The panel of the AI limits, with made-up accounts: `limits-usual`, `limits-critical`, `limits-many`…
fn limits(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::usage::Access;
    const H: i64 = 3600;
    const D: i64 = 24 * H;
    st.accounts.clear();
    let now = os::util::now();
    // Session and week: how much is used, and how long until they are back.
    let mut add = |id: &str, name: &str, maker: &str, limits: &[(&str, f32, i64, i64)], ago: i64| {
        let mut windows: Vec<_> = limits.iter().map(|(label, used, left, length)| Window { label: (*label).into(), used: *used, resets_at: now + left, length: *length }).collect();
        let tier = smooth_core::usage::tier(&mut windows);
        st.accounts.push(Plan { id: id.into(), name: name.into(), maker: maker.into(), tier, windows, seen: now - ago, ..Default::default() });
    };
    let two = |s: f32, s_left: i64, w: f32, w_left: i64| [("", s, s_left, 5 * H), ("", w, w_left, 7 * D)];
    let kind = name.split_once('-').map_or("usual", |n| n.1);
    // The pointer on the second of them.
    let kind = kind.strip_suffix("-hover").inspect(|_| HOVER.set(Some(1))).unwrap_or(kind);
    match kind {
        "one" => add("claude", "Claude", "Claude", &two(31.0, 2 * H + 1500, 22.0, 4 * D), 20),
        "usual" | "spent" | "used" => {
            add("claude", "Studio", "Claude", &two(if kind == "spent" { 47.0 } else { 34.0 }, 2 * H + 900, 41.0, 3 * D + 5 * H), 20);
            add("claude-2", "Perso", "Claude", &two(0.0, 5 * H, 18.0, 5 * D + 2 * H), 40);
            add("codex", "Codex", "Codex", &two(58.0, H + 2400, 33.0, 4 * D + 7 * H), 60);
            st.using.insert("claude".into(), now - 30);
        }
        "critical" | "renewed" => {
            let back = kind == "renewed";
            add("claude", "Studio", "Claude", &two(if back { 0.0 } else { 88.0 }, if back { 5 * H } else { 2 * H + 600 }, 64.0, 3 * D), 20);
            add("claude-2", "Perso", "Claude", &two(12.0, 3 * H, 18.0, 5 * D), 40);
            add("codex", "Codex", "Codex", &two(100.0, H + 1500, 57.0, 4 * D), 60);
            add("cursor", "Cursor", "Cursor", &[("", 26.0, 12 * D, 30 * D)], 200);
            st.using.insert("claude".into(), now - 30);
            st.accounts[0].spare = 2;
            if back {
                st.renewed.insert(("claude".into(), String::new(), 5 * H), now);
            }
        }
        "pace" => {
            add("codex", "Atelier", "Codex", &two(62.0, 3 * H + 1200, 40.0, 4 * D), 20);
            add("claude", "Claude", "Claude", &two(20.0, 2 * H, 30.0, 4 * D), 20);
        }
        "many" => {
            add("claude", "Studio", "Claude", &two(91.0, H + 1200, 64.0, 3 * D), 20);
            add("claude-2", "Perso", "Claude", &two(12.0, 3 * H, 18.0, 5 * D), 40);
            add("claude-3", "Atelier", "Claude", &two(37.0, 2 * H, 55.0, 2 * D), 40);
            add("codex", "Codex", "Codex", &two(28.0, 2 * H, 57.0, 4 * D), 60);
            add("antigravity", "Antigravity", "Antigravity", &[("Gemini", 45.0, 3 * H, 5 * H), ("Claude", 10.0, 4 * H, 5 * H)], 60);
            add("cursor", "Cursor", "Cursor", &[("", 26.0, 12 * D, 30 * D)], 200);
            add("copilot", "Équipe", "GitHub Copilot", &[("", 100.0, 9 * D, 30 * D)], 200);
            add("opencode", "OpenCode", "OpenCode", &[], 200);
            st.accounts[7].access = Access::SignedOut;
        }
        // Several accounts of few services: some untouched limits, old numbers, and one plan that is read in three places.
        "real" | "parted" => {
            const OLD: i64 = H + 1450;
            add("antigravity", "Antigravity", "Antigravity", &[("", 92.0, 4 * D + 7 * H, 7 * D)], OLD);
            add("claude", "Studio", "Claude", &[("", 78.0, 900, 7 * D), ("Fable", 0.0, 0, 7 * D)], 20);
            add("claude-2", "Perso", "Claude", &[("", 3.0, D + 12 * H, 7 * D), ("Fable", 0.0, 0, 7 * D)], 40);
            for (i, name) in ["OpenCode", "Atelier", "Nuage"].into_iter().enumerate() {
                let session = if kind == "parted" && i == 2 { 60.0 } else { 4.0 };
                let go = [("Go session", session, 3 * H + 1340, 5 * H), ("Go weekly", 75.0, D + H, 7 * D), ("Go monthly", 35.0, 26 * D + H, 30 * D)];
                add(&format!("opencode-{i}"), name, "OpenCode", &go, OLD);
            }
        }
        "out" => {
            add("claude", "Studio", "Claude", &two(100.0, 1500, 72.0, 2 * D), 20);
            add("codex", "Codex", "Codex", &two(0.0, 5 * H, 100.0, 2 * D + 4 * H), 60);
            st.accounts[1].spare = 1;
        }
        "stale" => {
            add("claude", "Studio", "Claude", &two(34.0, 2 * H, 41.0, 3 * D), 20);
            add("codex", "Codex", "Codex", &[("", 85.0, 2 * D, 7 * D)], 17 * H);
            add("cursor", "Cursor", "Cursor", &[("", 26.0, 12 * D, 30 * D)], 2 * D);
        }
        "lost" => {
            add("claude", "Claude", "Claude", &two(34.0, 2 * H, 41.0, 3 * D), 20);
            add("codex", "Atelier", "Codex", &[], 20);
            add("gemini", "Gemini", "Gemini", &[], 20);
            st.accounts[1].access = Access::SignedOut;
            st.accounts[2].access = Access::Silent;
            st.cfg.ai.sources = vec!["https://limits.example.com/me.json".into()];
            st.found.own = vec![0];
        }
        "long" => {
            add("claude", "Atelier de création numérique et photographique", "Claude", &two(86.0, 2 * H, 41.0, 3 * D), 17 * H);
            add("other", "Un service au nom vraiment interminable, version longue", "Another Service With A Long Name", &[("Requêtes premium du modèle le plus avancé", 34.0, 28 * D, 30 * D)], 20);
        }
        "empty" => {}
        "loading" => st.found.read = false,
        _ => return None,
    }
    if kind == "used" {
        st.cfg.ai.count = smooth_core::config::Count::Used;
    }
    Some(What::Widget(Island::Ai))
}
/// The bar with widgets of any size: `widgets-memory.wide-cpu.compact-status`, in that order, and what else matters
/// about it: `arrange`, `still` (without movement), `islands`, `top`, `joined`, `idle`, `next` (songs that follow), `going` (to the second),
/// `w1440` (the screen), `held.cpu.400` (in the hand there). `all.wide` stands for all of them. `add` and `menu.cpu` are
/// the menus, `list` the page of the settings.
fn widgets(st: &mut State, name: &str) -> Option<Vec<What>> {
    use smooth_core::config::{Edge, Offers, Width};
    st.code = None;
    let find = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    let size = |s: &str| Width::ALL.iter().copied().find(|w| format!("{w:?}").to_lowercase() == s);
    st.cfg.bar.order.clear();
    let (mut one, mut hover, mut ready) = (None, false, None);
    for word in name.split('-').skip(1) {
        match word {
            "arrange" => st.arranging = Some(1),
            // The arrangements that are ready: `ready.windows`, `ready.spread`.
            _ if word.starts_with("ready.") => ready = Ready::ALL.into_iter().find(|r| format!("{r:?}").to_lowercase() == word[6..]),
            // Three screens, and `apart`: one of them has a bar of its own. `every`: what is changed counts for all.
            "screens" => desk(st),
            "apart" => {
                let plugs = st.plugs.clone();
                st.cfg.bar.part_from(&plugs, 2);
            }
            // How clear the glass is, in hundredths, and the shadow: `clear.60`, `shadow.none`.
            _ if word.starts_with("clear.") => {
                st.cfg.look.clear(word[6..].parse::<f32>().ok()? / 100.0);
                st.pal = st.colours(&st.cfg.look);
            }
            _ if word.starts_with("shadow.") => st.cfg.look.shadow = smooth_core::config::Shadow::ALL.iter().copied().find(|s| format!("{s:?}").to_lowercase() == word[7..])?,
            "look" => one = Some(What::Settings(Page::Look)),
            "every" => st.reach = smooth_core::screens::Reach::Everywhere,
            "still" => st.look.animations = false,
            "islands" => st.cfg.bar.style = smooth_core::config::BarStyle::Islands,
            "top" => st.cfg.bar.edge = Edge::Top,
            "idle" => {
                st.track = None;
                st.events.clear();
            }
            "names" => st.cfg.ai.detail = smooth_core::config::Detail::Names,
            "numbers" => st.cfg.ai.detail = smooth_core::config::Detail::Numbers,
            // The accounts of `limits-…`.
            _ if word.starts_with("limits.") => _ = limits(st, &word.replace('.', "-"))?,
            // The call in Discord: `call.on`, `.muted`, `.deafened`, `.old`, `.waiting`, and `.none`, where only the mark stays.
            _ if word.starts_with("call.") => {
                call(st, &word[5..], 64);
                st.cfg.bar.discord_stays = true;
            }
            // And who is in it: `call.on people.4`.
            _ if word.starts_with("people.") => company(st, word[7..].parse().ok()?),
            "unread" => {
                discord(st, "on");
                let dot = (0..32 * 32).flat_map(|i| if ((i % 32) as f32 - 15.5).hypot((i / 32) as f32 - 15.5) < 15.0 { [66, 63, 242, 255] } else { [0; 4] }).collect();
                st.badges.insert(501, Bitmap::new(32, 32, dot));
            }
            // BetterTrumpet runs, and Windows is muted.
            "awake" => trumpet_icon(st),
            "silenced" => st.sound.muted = true,
            "busy" => st.cfg.bar.disk = smooth_core::config::DiskShows::Activity,
            "next" => {
                st.track.as_mut()?.app = "Spotify.exe".into();
                for (i, (title, artist)) in [("Tidewater", "The Quiet Hours"), ("Paper Boats", "Ada"), ("Lanterns", "Harbour Choir"), ("Fourth", "")].into_iter().enumerate() {
                    // The same cover in other colours.
                    let cover = st.cover.as_ref().filter(|_| i != 2).map(|c| {
                        let mut px = c.0.bgra.clone();
                        px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].rotate_left(1 + i % 2));
                        Bitmap::new(c.0.w, c.0.h, px)
                    });
                    if i == 3 {
                        break;
                    }
                    st.up_next.push(Some(Next {
                        key: format!("song:{}", i + 1),
                        uri: format!("spotify:track:made{i}"),
                        title: title.into(),
                        artist: artist.into(),
                        cover,
                        going: false,
                        plays: false,
                        gone: false,
                    }));
                }
            }
            // Playlists instead: `pins.3`. The first one plays.
            _ if word.starts_with("pins.") => {
                let n = word[5..].parse::<usize>().ok()?;
                st.lists = true;
                st.track.as_mut()?.app = "Spotify.exe".into();
                (st.up_next, st.cfg.music.pins) = made_pins(st, n);
                st.cfg.music.offers = Offers::Playlists;
            }
            // The first one is that of the liked songs.
            "likes" => {
                let n = st.up_next.first_mut()?.as_mut()?;
                (n.uri, n.title) = (smooth_core::spotify::LIKED.into(), tr("Liked Songs").into());
                n.cover = crate::icons::load(crate::icons::MINE, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            }
            // The bar says what is sung, at that second: `sings.54`.
            _ if word.starts_with("sings") => _ = lyrics(st, &format!("lyrics-{}", word.replacen("sings", "at", 1).replace('.', "-")))?,
            "film" => film(st),
            "second" => second(st),
            "tube" => _ = tube(st, "tube")?,
            "live" => (st.track.as_mut()?.duration, st.track.as_mut()?.can_seek, st.track.as_mut()?.live) = (0.0, false, true),
            "start" => st.track.as_mut()?.position = 1.0,
            // It is in a list of others.
            "listed" => st.track.as_mut()?.can_prev = true,
            // None of them plays.
            "other" => st.up_next.iter_mut().flatten().for_each(|n| n.plays = false),
            // One of them is not there any more.
            "linked" => st.music.link = smooth_core::music::Link::On,
            // The menu of the second place.
            "offer" => {
                let n = st.up_next.get(1)?.as_ref()?;
                one = Some(What::Menu(Menu::Offer(n.uri.clone(), n.title.clone())));
            }
            "gone" => st.up_next.last_mut()?.as_mut()?.gone = true,
            // The pointer is on the left zone, or on one of the places on the right.
            "lit" => HOVER.set(Some(ALL)),
            "left" => HOVER.set(Some(0)),
            // Or on the last of the buttons, or on play.
            _ if word.starts_with("on.") => HOVER.set(Some(word[3..].parse().ok()?)),
            _ if word.starts_with("over.") => st.over = Some(Over::Offer(1, word[5..].parse().ok()?)),
            "paused" => {
                st.track.as_mut()?.playing = false;
                st.events.clear();
            }
            "long" => (st.track.as_mut()?.title, st.track.as_mut()?.artist) = ("Northern Lights over the Quiet Harbour of an Island".into(), "The Harbour Choir and Friends".into()),
            "grey" => st.cover.as_mut()?.2 = None,
            _ if word.starts_with("tint.") => st.cover.as_mut()?.2 = Some(rgb(u32::from_str_radix(&word[5..], 16).ok()?)),
            // One of them was clicked.
            "going" => st.up_next.get_mut(1)?.as_mut()?.going = true,
            "hover" => hover = true,
            "add" => one = Some(What::Menu(Menu::Add)),
            "list" => one = Some(What::Settings(Page::Bar)),
            _ => {
                let mut parts = word.split('.');
                match (parts.next()?, parts.next()) {
                    ("menu", w) => one = Some(What::Menu(Menu::Bar(w.and_then(find)))),
                    ("all", w) => {
                        for i in Island::ALL {
                            st.cfg.bar.add(*i);
                            st.cfg.bar.resize(*i, w.and_then(size).unwrap_or_default());
                        }
                    }
                    ("held", who) => st.held = who.and_then(find),
                    ("joined", _) => {}
                    _ if join(st, word).is_some() => {}
                    (w, _) if w.strip_prefix('w').is_some_and(|n| n.parse::<f32>().is_ok()) => {}
                    (i, w) => {
                        let i = find(i)?;
                        st.cfg.bar.add(i);
                        st.cfg.bar.resize(i, w.and_then(size).unwrap_or_default());
                    }
                }
            }
        }
    }
    st.cfg.repair();
    if let Some(r) = ready {
        st.cfg.bar.ready(r);
    }
    if hover {
        let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let w = layout::islands(st, &Gfx::fonts().ok()?, &mut ctx, None).iter().find(|i| i.0 == Island::Music)?.1.w;
        st.controls = Some(Controls { monitor: 1, w, at: 1.0 });
    }
    Some(one.into_iter().collect())
}
/// A film in the browser instead of the song, with a long title as they have.
pub fn film(st: &mut State) {
    let (w, h) = (320u32, 180u32);
    let mut px = vec![];
    for y in 0..h {
        for x in 0..w {
            // A low sun over hills.
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let sun = (1.0 - ((fx - 0.68).hypot((fy - 0.42) * 0.56) / 0.16)).clamp(0.0, 1.0).sqrt();
            let hill = fy > 0.62 + 0.09 * (fx * 7.0).sin() + 0.04 * (fx * 17.0).cos();
            let c = if hill { [70.0, 52.0, 30.0 + 40.0 * fx] } else { [150.0 - 90.0 * fy, 90.0 + 60.0 * fy + 90.0 * sun, 60.0 + 170.0 * fy + 60.0 * sun] };
            px.extend(c.map(|v| v.min(255.0) as u8));
            px.push(255);
        }
    }
    let p = Arc::new(Pixels { w, h, bgra: px });
    let tint = smooth_core::color::accent(&p.rgba());
    st.cover = Some((p.clone(), Bitmap::new(w, h, p.bgra.clone()), tint));
    if let Some(t) = &mut st.track {
        (t.app, t.title, t.artist, t.cover) = ("MSEdge".into(), "The Long Way over the Mountains, told by those who walked it".into(), "Quiet Roads Channel".into(), Some(p));
        (t.position, t.duration, t.can_prev, t.can_next, t.can_seek, t.repeat) = (9.0, 1260.0, false, true, true, None);
        st.sites.insert((t.app.clone(), t.title.clone()), "YouTube");
    }
}
/// YouTube Music in a browser, `tube`, with whatever it can say or leave out: `tube-long`, `tube-bare-live`, `tube-lyrics`.
pub fn tube(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::sites::TUBE;
    let words = name.contains("lyrics");
    if words {
        lyrics(st, "lyrics-at-53")?;
    }
    (st.mini, st.large, st.lyrics.open) = (false, true, words);
    let seconds = st.track.as_ref()?.position;
    // What there is to see is the picture of a video.
    film(st);
    let t = st.track.as_mut()?;
    let p = t.cover.clone()?;
    t.square = Some(Arc::new(p.crop(smooth_core::thumb::middle(p.w, p.h))));
    (t.app, t.title, t.artist) = ("Chrome".into(), "The Quiet Hours - Northern Lights (Official Video)".into(), "TheQuietHoursVEVO".into());
    (t.position, t.duration, t.can_prev, t.can_next, t.can_seek) = (if words { seconds } else { 83.0 }, 214.0, true, true, true);
    for word in name.split('-').skip(1) {
        match word {
            "lyrics" => {}
            "long" => {
                (t.title, t.artist) = (
                    "Everything the Harbour Remembers When the Last Boat Has Gone Home for the Winter (Live at the Old Lighthouse) [Official Audio]".into(),
                    "The Quiet Hours, Harbour Choir, Ada & the Tidewater Orchestra".into(),
                )
            }
            "bare" => (t.artist, t.cover, t.square) = (String::new(), None, None),
            "live" => (t.duration, t.can_seek, t.can_prev, t.live) = (0.0, false, false, true),
            "ends" => (t.shuffle, t.repeat) = (Some(true), Some(os::media::Repeat::One)),
            "paused" => t.playing = false,
            "second" => t.others = vec![os::media::Other { key: 2, app: "Spotify.exe".into(), title: "Tidewater".into(), artist: "Ada".into(), album: true, playing: false }],
            _ => return None,
        }
    }
    let t = st.track.take()?;
    st.sites.clear();
    for title in [t.title.clone(), smooth_core::sites::song(&t.title, &t.artist).0] {
        st.sites.insert((t.app.clone(), title), TUBE);
    }
    let t = st.dressed(&t);
    st.cover = t.cover.clone().map(|p| (p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), smooth_core::color::accent(&p.rgba())));
    st.track = Some(t);
    if let Some(p) = crate::icons::load(crate::icons::TUBE, None) {
        st.icons.borrow_mut().insert(crate::icons::TUBE.into(), Some(Bitmap::new(p.w, p.h, p.bgra)));
    }
    Some(What::Player)
}
/// Words that nobody sings, made up for pictures and films. So many seconds in there is everything a song can have: short
/// lines and one that is much too long, a break, and other scripts.
const MADE: &str = "[00:06.00]The harbour keeps one lantern lit
[00:10.20]for whoever still rows home
[00:14.60]I count the windows on the hill
[00:18.90]and none of them is mine
[00:23.40]
[00:31.00]So let the northern lights come down
[00:35.20]and lie across the bay
[00:39.50]Every boat that ever left this town in winter knows the long way round the islands and never once complained about the weather
[00:47.80]Oh, stay
[00:49.60]Stay
[00:51.20]A little while
[00:53.00]The kettle sings, the tide turns slow
[00:57.40]Nobody asks us where we go
[01:01.80]Чайник поёт, и лодки молчат
[01:06.00]港の灯りがひとつだけ残っている
[01:10.40]المصباح الأخير فوق الميناء
[01:15.00]We want the shutters blue again
[01:19.30]and wait for April and the rain
[01:23.90]So let the northern lights come down
[01:28.20]and lie across the bay
[01:32.60]
[01:52.00]The harbour keeps one lantern lit
[01:56.40]and this time it is ours";
const FAITES: &str = "[00:06.00]Le port garde une lampe allumée
[00:10.20]pour ceux qui rament encore
[00:14.60]Je compte les fenêtres du village
[00:18.90]aucune n’est à moi
[00:23.40]
[00:31.00]Laisse descendre la lumière du nord
[00:35.20]qu’elle se couche sur la baie
[00:39.50]Tous les bateaux partis d’ici en plein hiver connaissent le grand détour des îles et ne se sont jamais plaints du temps qu’il fait
[00:47.80]Oh, reste
[00:49.60]Reste
[00:51.20]Encore un peu
[00:53.00]L’eau chante, la marée tourne
[00:57.40]Personne ne demande où l’on va
[01:01.80]On repeint les volets en bleu
[01:06.00]et le jardin nous attend
[01:10.40]Quand avril reviendra
[01:15.00]on ouvrira la porte en grand
[01:19.30]et la pluie pourra entrer
[01:23.90]Laisse descendre la lumière du nord
[01:28.20]qu’elle se couche sur la baie
[01:32.60]
[01:52.00]Le port garde une lampe allumée
[01:56.40]et cette fois c’est la nôtre";
/// The words of the song, `lyrics`, at another moment, `lyrics-at-24`, or whatever else there can be to say.
pub fn lyrics(st: &mut State, name: &str) -> Option<What> {
    use crate::lyrics::Stage;
    use smooth_core::lyrics::{lrc, plain, Words};
    spotify(st, "spotify");
    let (cfg, t) = (&mut st.cfg.music, st.track.as_mut()?);
    (t.title, cfg.lyrics) = ("Northern Lights".into(), true);
    (t.position, t.duration, t.at) = (84.5, 214.0, Instant::now());
    let made = if smooth_core::i18n::language_code() == "fr" && !name.contains("scripts") { FAITES } else { MADE };
    st.field = None;
    st.lyrics.open = true;
    st.lyrics.know(lrc(made), 0);
    let mut words = name.split('-').skip(1);
    while let Some(word) = words.next() {
        match word {
            // In a browser.
            "home" => (st.mini, t.app) = (false, "MSEdge".into()),
            // In a program nobody knows, and without an account anywhere.
            "alone" => (st.mini, t.app, st.music.link) = (false, "Player.exe".into(), Default::default()),
            "at" => t.position = words.next().map_or(Some(84.5), |s| s.parse().ok())?,
            "scripts" => t.position = 67.0,
            "paused" => t.playing = false,
            "tune" => st.lyrics.tuning = true,
            "later" => (st.lyrics.tuning, st.lyrics.shift) = (true, 750),
            "hand" => st.lyrics.by_hand = true,
            "none" => st.lyrics.know(Words::None, 0),
            "instrumental" => st.lyrics.know(Words::Instrumental, 0),
            "plain" => st.lyrics.know(plain(&made.lines().map(|l| &l[10..]).collect::<Vec<_>>().join("\n")), 0),
            "offer" => cfg.lyrics = false,
            "long" => st.lyrics.stage = Stage::Long,
            "failed" => st.lyrics.stage = Stage::Failed,
            _ => return None,
        }
    }
    let now = st.lyrics.now(st.track.as_ref()?);
    st.lyrics.hear(now);
    Some(What::Player)
}
/// There is another player too: Spotify beside a film, and a film beside anything else.
pub fn second(st: &mut State) {
    let dot = (0..4096i32).flat_map(|i| if (i % 64 * 2 - 63).pow(2) + (i / 64 * 2 - 63).pow(2) < 3900 { [84, 185, 30, 255] } else { [0; 4] }).collect();
    st.icons.borrow_mut().insert("Spotify.exe".into(), Some(Bitmap::new(64, 64, dot)));
    let film = st.film();
    let Some(t) = &mut st.track else { return };
    let (app, title) = if film { ("Spotify.exe", "Northern Lights") } else { ("MSEdge", "The Long Way over the Mountains") };
    t.others = vec![os::media::Other { key: 2, app: app.into(), title: title.into(), artist: String::new(), album: false, playing: true }];
    if !film {
        st.sites.insert((app.into(), title.into()), "YouTube");
    }
}
fn made_pins(st: &State, n: usize) -> (Vec<Option<Next>>, Vec<smooth_core::config::Pin>) {
    let names = ["Morning Light", "Focus, no words", "Sunday Records"];
    let pin = |i: usize| {
        let uri = format!("spotify:playlist:made{i}");
        let cover = st.cover.as_ref().map(|c| {
            let mut px = c.0.bgra.clone();
            px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].rotate_left(2 - i % 2));
            Bitmap::new(c.0.w, c.0.h, px)
        });
        let next = Next { key: uri.clone(), uri: uri.clone(), title: names[i].into(), artist: String::new(), cover, going: false, plays: i == 0, gone: false };
        (Some(next), smooth_core::config::Pin { uri, name: names[i].into(), cover: String::new() })
    };
    (0..n.min(3)).map(pin).unzip()
}
/// Programs being closed: `closing`, `closing-cpu`, `closing-hover`, `closing-gone`, `closing-long`, `closing-early`.
fn closing(st: &mut State, name: &str) -> Option<What> {
    let list = &mut st.top.list;
    let phases = [Closing::Rest, Closing::Rest, Closing::Asked(0), Closing::Question, Closing::Offered(0), Closing::Offered(0)];
    let mut island = Island::Memory;
    match name.strip_prefix("closing")?.trim_start_matches('-') {
        kind @ ("" | "cpu" | "long") => {
            list.iter_mut().zip(phases).for_each(|(r, p)| (r.phase, r.window) = (p, 1));
            list[5].program.hosts = true;
            if kind == "cpu" {
                island = Island::Cpu;
            }
            if kind == "long" {
                let name = "Studio for Pictures and Sound of the Quiet Harbour, 64-bit edition";
                st.names.extend(list.iter().map(|r| (r.program.exe.clone(), name.to_string())));
                list[2].program.memory = 1 << 41;
            }
        }
        "gone" => {
            for (i, p) in [(1, Closing::Gone(0, Some(420 << 20))), (2, Closing::Gone(0, None)), (3, Closing::Refused(0)), (4, Closing::Ending(0))] {
                list[i].phase = p;
            }
        }
        "early" => (st.top.early, island) = (true, Island::Cpu),
        "hover" => HOVER.set(Some(2)),
        why => {
            let all = [Why::Windows, Why::Ours, Why::Shared, Why::Account, Why::Rights, Why::Guarded, Why::Unknown];
            return Some(What::Tip(views::programs::reason(*all.get(why.strip_prefix("why")?.parse::<usize>().ok()?)?).into()));
        }
    }
    Some(What::Widget(island))
}
/// What a place belongs to: a button that hides is part of something else.
fn owner(out: &Out, i: usize) -> usize {
    out.reveals.iter().find(|r| r.at == i).map_or(i, |r| r.of)
}
/// The buttons that show only there, as the compositor would.
fn hidden(p: &Painter, st: &State, out: &Out) {
    if let Some(b) = out.butter {
        smooth_compose::butter::paint(p, b.r, b.known.then(|| b.way.target()), b.held, st.pal.dark);
    }
    let on = HOVER.get().map(|i| (i, owner(out, i)));
    for y in out.yields.iter().filter(|y| on.is_none_or(|o| o.1 != y.of)) {
        p.text(&y.text, y.r, y.style);
    }
    for x in out.reveals.iter().filter(|x| x.look == Look::On || on.is_some_and(|o| o.1 == x.of)) {
        let s = &out.spots[x.at];
        if on.is_some_and(|o| o.0 == x.at) && !s.off {
            p.fill(s.r, soft(s.r.h), st.pal.track);
        }
        let (col, much) = x.look.paint(&st.pal);
        p.icon(x.glyph, s.r, CROSS, col.alpha(col.a * much));
    }
}
/// All places at once, to see how their grounds lie next to each other.
const ALL: usize = usize::MAX;
thread_local!(static HOVER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });

/// The panel with the mailboxes. The guide: `mail-address`, `mail-to-gmail` with an address, `mail-google` and what can come of
/// it, `mail-proton-1`; `mail-inbox` and `mail-letter`. The page in the settings: `mail-accounts`.
fn mail(st: &mut State, name: &str) -> Option<What> {
    use os::mail::Status;
    use smooth_core::guide::{Guide, Proof, Provider, Step, Trouble};
    let connect = |st: &mut State, user: &str, status: Status| {
        let server = if user.contains("proton") { "127.0.0.1:1143" } else { smooth_core::mail::guess(user) };
        st.cfg.mail.accounts.push(smooth_core::config::Mailbox { user: user.into(), server: server.into(), enabled: true, ..Default::default() });
        st.mail.insert(user.into(), status);
        Guide::resume(st.cfg.mail.accounts.last().unwrap())
    };
    let hash = || Status::Confirm("0123456789ABCDEF".repeat(4));
    let write = |st: &mut State, f: Field, t: &str| drop(st.drafts.insert(f, TextBox::new(t)));
    const GOOGLE: &str = "camille.delacroix@gmail.com";
    let mut other = Guide::new(Provider::Other);
    st.field = Some(Field::MailUser);
    let g = match name.strip_prefix("mail-").unwrap_or("") {
        "" => None,
        "accounts" => {
            for (user, status) in [(GOOGLE, Status::Connected), ("camille@icloud.com", Status::Rejected), ("c.delacroix@proton.me", hash()), ("camille.delacroix@orange.fr", Status::Offline)] {
                connect(st, user, status);
            }
            smooth_core::boxes::colour(&mut st.cfg.mail.accounts);
            return Some(What::Settings(Page::Mail));
        }
        "others" => {
            for user in [GOOGLE, "camille@yahoo.fr", "camille@fastmail.com", "camille@free.fr", "camille@icloud.com", "camille@orange.fr"] {
                connect(st, user, Status::Connected);
            }
            return Some(What::Settings(Page::Mail));
        }
        n @ ("own" | "naming" | "many" | "facts") => {
            letters(st, if n == "many" { "boxes-long" } else { "boxes" });
            if n == "facts" {
                // With what is read and kept.
                st.unfolded.push("mail");
            }
            st.field = None;
            if n == "naming" {
                let user = "camille.travail@gmail.com";
                write(st, Field::MailName, "Travail");
                (st.post.naming, st.field) = (Some(user.into()), Some(Field::MailName));
            }
            return Some(What::Settings(Page::Mail));
        }
        "already" => {
            letters(st, "boxes");
            write(st, Field::MailUser, "camilletravail@gmail.com");
            other.trouble = Some(Trouble::Already);
            Some(other)
        }
        "address" => Some(other),
        "microsoft" => {
            write(st, Field::MailUser, "camille@outlook.fr");
            Some(other)
        }
        n @ ("looking" | "look" | "server") => {
            write(st, Field::MailUser, "camille@atelier-delacroix.fr");
            other.looking = n == "looking";
            if n == "server" {
                other.found = Some(("atelier-delacroix.fr".into(), None));
                st.field = Some(Field::MailServer);
            }
            Some(other)
        }
        n if n.starts_with("to-") => {
            write(st, Field::MailUser, &format!("camille.delacroix@{}.{}", &n[3..], if n.len() < 8 && n != "to-gmx" { "fr" } else { "com" }));
            Some(other)
        }
        n @ ("orange" | "orange-connecting" | "orange-done" | "orange-wrong" | "orange-imap" | "orange-app" | "orange-offline") => {
            let user = "camille.delacroix@orange.fr";
            write(st, Field::MailUser, user);
            write(st, Field::MailPassword, "a password");
            st.field = Some(Field::MailPassword);
            let status = match n {
                "orange" => {
                    return {
                        st.guide = Some(other);
                        Some(What::Mail)
                    }
                }
                "orange-connecting" => Status::Connecting,
                "orange-done" => Status::Connected,
                "orange-imap" => Status::ImapOff,
                "orange-app" => Status::AppPassword,
                "orange-offline" => Status::Offline,
                _ => Status::Rejected,
            };
            Some(connect(st, user, status))
        }
        n if n.starts_with("google") || n.starts_with("icloud") => {
            let google = n.starts_with("google");
            let user = if google { GOOGLE } else { "camille.delacroix@icloud.com" };
            write(st, Field::MailUser, user);
            let full = |st: &mut State| {
                write(st, Field::MailPassword, &"•".repeat(16));
                st.post.taken = true;
            };
            st.field = Some(Field::MailPassword);
            let mut g = match &n[6..] {
                "-connecting" => {
                    full(st);
                    connect(st, user, Status::Connecting)
                }
                "-done" => {
                    full(st);
                    connect(st, user, Status::Connected)
                }
                "-rejected" => connect(st, user, Status::Rejected),
                "-offline" => {
                    full(st);
                    connect(st, user, Status::Offline)
                }
                _ => {
                    let mut g = Guide::new(if google { Provider::Gmail } else { Provider::Icloud });
                    g.go(Step::AppPassword);
                    g.two = n.ends_with("two");
                    g
                }
            };
            if g.user.is_some() && !n.ends_with("rejected") {
                st.field = None;
            }
            g.opened = true;
            Some(g)
        }
        n if n.starts_with("proton") => {
            write(st, Field::MailUser, "c.delacroix@proton.me");
            write(st, Field::MailPort, "1143");
            let mut g = Guide::new(Provider::Proton);
            let step = n[7..].chars().next().and_then(|c| c.to_digit(10)).unwrap_or(1) as usize;
            g.go(Provider::Proton.steps()[step]);
            st.field = (g.step == Step::SignIn).then_some(Field::MailPassword);
            g.trouble = n.ends_with("port").then_some(Trouble::Port);
            Some(g)
        }
        "bridge" => Some(connect(st, "c.delacroix@proton.me", Status::BridgeDown)),
        "changed" => {
            let mut g = connect(st, "c.delacroix@proton.me", Status::ChangedCertificate);
            g.step = Step::Certificate;
            Some(g)
        }
        n if n.starts_with("check") => {
            let mut c = connect(st, "c.delacroix@proton.me", hash());
            c.step = Step::Certificate;
            c.by_hand = n == "check-hand";
            c.proof = match n {
                "check-same" => Some(Proof::Same),
                "check-different" => Some(Proof::Different),
                "check-unreadable" => Some(Proof::Unreadable),
                _ => None,
            };
            Some(c)
        }
        n if n.starts_with("sorted") => {
            sorted::show(st, n);
            if n.ends_with("settings") {
                (st.field, st.post.open) = (None, None);
                st.unfolded.push("always");
                return Some(What::Settings(Page::Mail));
            }
            None
        }
        n => {
            letters(st, n);
            None
        }
    };
    if !matches!(g.as_ref().map(|g| g.step), Some(Step::Address | Step::AppPassword | Step::SignIn)) {
        st.field = None;
    }
    st.guide = g;
    Some(What::Mail)
}
/// A link that was offered, as a made-up mail brings it.
pub fn sample_link(confirm: bool, carried: bool) -> Code {
    let (subject, words, label) = match confirm {
        true => ("Confirmez votre adresse e-mail", "Plus qu’une étape.", "Confirmer mon adresse"),
        false => ("Connexion à Acme", "Ce lien expire dans 10 minutes.", "Se connecter"),
    };
    let house = if carried { "u48213377.ct.sendgrid.net/ls/click" } else { "app.acme.example/in" };
    let raw = format!("From: Acme <no-reply@acme.example>\r\nSubject: {subject}\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p>{words}</p><a href=\"https://{house}?token=eyJhbGciOiJIUzI1NiJ9\">{label}</a>\r\n");
    let pass = smooth_core::letter::Letter::read(raw.as_bytes()).pass.expect("a link to offer");
    let way = Way { pass, user: "camille.delacroix@gmail.com".into(), uid: 99, calm: None };
    Code { digits: String::new(), from: "Acme".into(), copied: false, by_itself: false, until: Instant::now() + Duration::from_secs(60), mail: true, way: Some(way) }
}
/// The widget of the mail on a bar: `mailbar`, and what can be with it: `compact`, `wide`, `read` (nothing unread), `many`, `boxes`,
/// `offline`, `refused`, `connecting`, `none` (no mailbox), `code`, `copied`, `link`, `confirm`, `carried`, `opened`, `long`, `watched`, `islands`.
fn mailbar(st: &mut State, name: &str) -> Option<Vec<What>> {
    use os::mail::Status;
    use smooth_core::config::Width;
    use smooth_core::mail::Action;
    (st.code, st.track) = (None, None);
    st.cfg.bar.order = vec![Island::Apps, Island::Mail, Island::System, Island::Status];
    let has = |w: &str| name.split('-').any(|x| x == w);
    if !has("none") {
        letters(
            st,
            if has("connecting") {
                "inbox-waiting"
            } else if has("boxes") {
                "boxes"
            } else if has("one") {
                "inbox-one"
            } else {
                "inbox"
            },
        );
    }
    let first = "camille.delacroix@gmail.com";
    for word in name.split('-').skip(1) {
        match word {
            "compact" => st.cfg.bar.resize(Island::Mail, Width::Compact),
            "wide" => st.cfg.bar.resize(Island::Mail, Width::Wide),
            "islands" => st.cfg.bar.style = smooth_core::config::BarStyle::Islands,
            "read" => st.post.boxes.values_mut().flat_map(|b| &mut b.heads).for_each(|h| h.seen = true),
            "many" => {
                let b = st.post.boxes.get_mut(first)?;
                let one = b.heads.first()?.clone();
                b.heads.extend((1..120).map(|i| smooth_core::letter::Head { uid: 1000 + i, at: one.at - i as i64, ..one.clone() }));
            }
            "long" => {
                st.post.hear(first, Action::Gone(100));
                st.post.hear(first, Action::Gone(99));
            }
            "offline" => drop(st.mail.insert(first.into(), Status::Offline)),
            "refused" => drop(st.mail.insert(first.into(), Status::Rejected)),
            "connecting" => st.mail.values_mut().for_each(|s| *s = Status::Connecting),
            "itself" => {
                let c = st.code.as_mut()?;
                (c.copied, c.by_itself) = (true, true);
            }
            "code" | "copied" => {
                st.post.hear(first, Action::Gone(100));
                st.code =
                    Some(Code { digits: "482913".into(), from: tr("Mail").into(), copied: word == "copied", by_itself: false, until: Instant::now() + Duration::from_secs(60), mail: true, way: None });
            }
            "link" | "opened" | "confirm" | "carried" => {
                st.post.hear(first, Action::Gone(100));
                let mut way = sample_link(word == "confirm", word == "carried");
                (way.copied, way.until) = (word == "opened", Instant::now() + Duration::from_secs(60));
                st.code = Some(way);
            }
            "watched" => st.in_use.screen.push(Default::default()),
            "none" | "one" | "boxes" => {}
            _ => return None,
        }
    }
    Some(vec![])
}

/// An inbox: `inbox`, `inbox-one` with one mailbox, `inbox-unread`, `inbox-trouble`, `inbox-undo`, `inbox-empty`, `inbox-waiting`,
/// `inbox-codes` with two codes in it, `inbox-links` with two links besides, `inbox-led`, `inbox-taken`, `inbox-asking`, `inbox-silent`, `inbox-lost`, `inbox-widget`; and a mail of it: `letter`, `letter-code`, `letter-link`, `letter-lies`, `letter-loading`.
/// Four mailboxes: `boxes`, `boxes-work` with one of them chosen, `boxes-slow`, `boxes-silent`, `boxes-lost`, `boxes-long` with five
/// long addresses, `boxes-letter`. In the settings: `mail-own`, `mail-naming`, `mail-many`. A second time the same one: `mail-already`.
fn letters(st: &mut State, n: &str) {
    use crate::post::Open;
    use os::mail::Status;
    use smooth_core::letter::{Head, Letter};
    use smooth_core::mail::{Action, Place};
    // Four of them, or five with names that are long and alike.
    let (many, n) = n.strip_prefix("boxes").map_or((false, n), |rest| (true, rest.trim_start_matches('-')));
    let boxes: &[&str] = match n {
        "inbox-one" => &["camille.delacroix@gmail.com"],
        "long" => &[
            "camille.delacroix.atelier@gmail.com",
            "camille.delacroix.atelier.compta@gmail.com",
            "camille.delacroix.atelier.presse@gmail.com",
            "camille.delacroix@icloud.com",
            "contact@atelier-delacroix-et-associes.fr",
        ],
        _ if many => &["camille.delacroix@gmail.com", "camille.travail@gmail.com", "camille@icloud.com", "camille.delacroix@orange.fr"],
        _ => &["camille.delacroix@gmail.com", "camille.delacroix@orange.fr"],
    };
    // Which mail of the list below came where.
    let owner = |k: usize, of: usize| if many { [0, 1, 3, 0, 2, 3, 2, 0, 1, 0, 2][k] } else { of };
    // Whoever is asked about the bar is asked once, and that has a picture of its own.
    st.cfg.mail.offered = n != "inbox-offer";
    let other = match n {
        "inbox-trouble" => Status::Rejected,
        "inbox-lost" | "lost" => Status::Offline,
        _ => Status::Connected,
    };
    for (i, user) in boxes.iter().enumerate() {
        st.cfg.mail.accounts.push(smooth_core::config::Mailbox { user: user.to_string(), server: smooth_core::mail::guess(user).into(), enabled: true, ..Default::default() });
        st.mail.insert(user.to_string(), if i > 0 && i + 1 == boxes.len() { other.clone() } else { Status::Connected });
    }
    if many && n != "long" {
        st.cfg.mail.accounts[0].name = "Perso".into();
        st.cfg.mail.accounts[1].name = "Travail".into();
    }
    smooth_core::boxes::colour(&mut st.cfg.mail.accounts);
    st.post.follow(&st.cfg.mail);
    if n == "inbox-waiting" {
        return;
    }
    // Minutes ago, by the clock of the picture.
    let now = st.now - (os::util::to_local(os::util::now()) - os::util::now());
    st.post.now = Some(now);
    let all = [
        (0, 12, "Léa Fontaine", "lea.fontaine@example.fr", "Dîner jeudi, ça tient toujours ?", false),
        (0, 34, "GitHub", "noreply@github.com", "Votre code de connexion est 482 913", false),
        (1, 95, "Marie-Christine de La Rochefoucauld-Montbel", "mc@example.fr", "Compte rendu de la réunion de copropriété du 14 septembre et devis des travaux de la cage d’escalier", false),
        (0, 170, "La Poste – Colissimo", "noreply@example.fr", "Votre colis arrive demain entre 9 h et 13 h", true),
        (1, 1500, "Papa", "papa@example.fr", "", true),
        (0, 1610, "Impots.gouv.fr", "ne-pas-repondre@example.fr", "Votre avis d’impôt est disponible dans votre espace particulier", false),
        (1, 1700, "Żaneta Wójcik", "zaneta@example.pl", "Zdjęcia z wakacji", true),
        (0, 4400, "Free Mobile", "facture@example.fr", "Votre facture de décembre est disponible", true),
        (0, 4700, "山田 太郎", "taro@example.jp", "Re: Rendez-vous de la semaine prochaine", true),
        (
            1,
            5900,
            "newsletter@une-tres-longue-adresse-de-newsletter.example.com",
            "newsletter@une-tres-longue-adresse-de-newsletter.example.com",
            "-40 % sur tout le site ce week-end seulement, ne passez pas à côté",
            true,
        ),
        (0, 6100, "Docteur Benoît Lefèvre", "cabinet@example.fr", "Rappel de votre rendez-vous", true),
    ];
    for (i, user) in boxes.iter().enumerate() {
        let heads = all.iter().enumerate().filter(|(k, m)| owner(*k, m.0) == i && n != "inbox-empty");
        let heads = heads
            .map(|(k, m)| Head { uid: 100 - k as u32, name: m.2.into(), address: m.3.into(), subject: m.4.into(), at: now - m.1 * 60, seen: m.5, id: format!("{k}@example.fr"), ..Default::default() })
            .collect();
        st.post.hear(user, Action::Places(true, true, true));
        st.post.hear(user, Action::List(1, heads));
    }
    st.post.boxes.values_mut().for_each(|b| (b.at, b.full) = (Some(now), [true; 4]));
    if let Some(b) = boxes.last().and_then(|b| st.post.boxes.get_mut(*b)).filter(|_| matches!(n, "inbox-lost" | "lost")) {
        b.at = Some(now - 3 * 3600);
    }
    st.post.unread = n == "inbox-unread";
    if many {
        let b = st.post.boxes.get_mut(boxes[1]).unwrap();
        if let Some(h) = b.heads.iter_mut().find(|h| h.uid == 99) {
            h.subject = "Votre code de connexion".into();
        }
        st.post.found(boxes[1], 99, Some("482913".into()), None);
    }
    if matches!(n, "inbox-codes" | "inbox-links" | "inbox-led" | "inbox-taken" | "inbox-asking" | "inbox-silent" | "inbox-lost" | "inbox-widget") {
        if let Some(h) = st.post.boxes.get_mut(boxes[0]).and_then(|b| b.heads.iter_mut().find(|h| h.uid == 99)) {
            (h.at, h.subject) = (now - 4 * 60, "Votre code de connexion".into());
        }
        let bank = Head {
            uid: 120,
            name: "Caisse d’Épargne Rhône Alpes".into(),
            address: "ne-pas-repondre@example.fr".into(),
            subject: "Confirmez votre opération".into(),
            at: now - 41 * 60,
            seen: true,
            ..Default::default()
        };
        st.post.hear(boxes[1], Action::New(bank));
        st.post.found(boxes[0], 99, Some("482913".into()), None);
        st.post.found(boxes[1], 120, Some("70418265".into()), None);
    }
    if matches!(n, "inbox-links" | "inbox-led") {
        for (uid, ago, name, subject, confirm) in [(121, 2, "Acme", "Connexion à Acme", false), (122, 52, "Atelier Nord, l’équipe des comptes", "Confirmez votre adresse e-mail", true)] {
            let head = Head { uid, name: name.into(), address: "no-reply@acme.example".into(), subject: subject.into(), at: now - ago * 60, ..Default::default() };
            st.post.hear(boxes[0], Action::New(head));
            st.post.led(boxes[0], uid, sample_link(confirm, confirm).way.map(|w| w.pass));
        }
        if let Some(b) = st.post.boxes.get_mut(boxes[0]) {
            b.heads.sort_by_key(|h| std::cmp::Reverse(h.at));
        }
    }
    if n == "inbox-led" {
        st.post.taken_way = Some((boxes[0].into(), 121, smooth_core::pass::Deed::SignIn));
    }
    match n {
        "inbox-taken" => st.post.taken_code = Some((boxes[0].into(), 99)),
        "inbox-asking" => st.post.since = Some(Instant::now()),
        "work" => st.post.only = Some(boxes[1].into()),
        "slow" => st.post.wait_for(boxes[2]),
        "silent" => {
            st.post.silent.insert(boxes[2].into());
            st.post.failed = Some(crate::post::SILENT);
        }
        "inbox-silent" => st.post.failed = Some(crate::post::SILENT),
        "inbox-widget" => {
            st.cfg.bar.add(Island::Mail);
            st.post.apart = true;
        }
        _ => {}
    }
    if n == "inbox-undo" {
        st.post.put(boxes[0], 97, Place::Archive);
    }
    if n == "inbox-failed" {
        st.post.hear(boxes[0], Action::Failed(smooth_core::mail::Order::Seen(97, false)));
    }
    if let Some(h) = st.post.boxes.get_mut(boxes[0]).and_then(|b| b.heads.iter_mut().find(|h| h.uid == 100)).filter(|_| n == "letter-link") {
        (h.name, h.address, h.subject) = ("Acme".into(), "no-reply@acme.example".into(), "Connexion à Acme".into());
    }
    if let Some(kind) = n.strip_prefix("letter") {
        let uid = if kind == "-code" { 99 } else { 100 };
        let user = boxes[owner(100 - uid as usize, 0)];
        let html = match kind {
            "-code" => "<h1>Votre code de connexion</h1><p>Bonjour Camille,</p><p>Votre code est <b>482913</b>. Il est valable pendant 10 minutes.</p><p>Vous n’avez rien demandé ? <a href='https://github.com/settings/security'>Vérifiez la sécurité de votre compte</a>.</p>",
            "-link" => "<h1>Bon retour parmi nous !</h1><p>Cliquez sur le bouton pour vous connecter à Acme. Le lien expire dans 10 minutes.</p><p><a href='https://app.acme.example/in?token=eyJhbGciOiJIUzI1NiJ9'>Me connecter maintenant</a></p><p>Vous n’avez rien demandé ? Ignorez simplement ce mail.</p>",
            "-lies" => "<h2>Votre colis est bloqué</h2><p>Des frais de douane de 1,99 € sont à régler avant demain.</p><p><a href='https://colis-suivi.example.ru/pay?id=1'>www.laposte.fr/suivi</a></p>",
            _ => "<p>Coucou Camille,</p><p>Je confirme pour jeudi soir, 20 h chez nous. Paul fait son fameux gratin et Élodie apporte le dessert. Si tu peux passer prendre du pain en route, ce serait parfait&nbsp;!</p><p>Pour venir :</p><ul><li>Métro Jules Joffrin, sortie rue Ordener</li><li>Le code de la porte n’a pas changé</li><li>Troisième étage, à gauche</li></ul><p><a href='https://maps.example.com/xyz?utm=1'>Voir l’itinéraire</a></p><p>À jeudi,<br>Léa</p><blockquote>Le 14 décembre, Camille Delacroix a écrit :<br>On se voit toujours cette semaine ? Je peux aussi vendredi si c’est plus simple pour vous.</blockquote>",
        };
        let files = if kind.is_empty() { "--b\r\nContent-Type: image/jpeg; name=\"plan.jpg\"\r\nContent-Disposition: attachment; filename=\"plan de l'immeuble.jpg\"\r\n\r\n\r\n" } else { "" };
        let from = if kind == "-link" { "Acme <no-reply@acme.example>\r\nSubject: Connexion" } else { "x" };
        let raw = format!("From: {from}\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n{files}--b--\r\n");
        st.post.open = Some(Open { letter: (kind != "-loading").then(|| Letter::read(raw.as_bytes())), ..st.post.opened(user, uid, false) });
    }
}

/// The guide for Spotify, `connect-1` to `connect-5`, and what can come of it, `connect-timedout`.
fn connect(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::music::{Guide, Link, Step, Trouble};
    let mut g = Guide::at(Step::Allow);
    let word = name.strip_prefix("connect-").unwrap_or("");
    match word {
        "" => {}
        "lyrics" => st.cfg.music.lyrics = true,
        "only" => st.cfg.music.only = true,
        "on" | "off" => {
            st.cfg.music.spotify = "0123456789abcdef".repeat(2);
            st.music.link = if word == "on" { Link::On } else { Link::Out };
        }
        "waiting" => st.music.link = Link::Waiting,
        "done" => st.music.link = Link::On,
        n => match n.split('-').next()?.parse::<usize>() {
            Ok(i) => {
                g = Guide::at(*Step::ALL.get(i.checked_sub(1)?)?);
                g.opened = n.ends_with("opened");
                g.copied = n.ends_with("copied").then_some(smooth_core::spotify::REDIRECT);
                if n.ends_with("wrong") {
                    st.drafts.insert(Field::SpotifyId, TextBox::new("my client id"));
                    g.trouble = Some(Trouble::NotAnId);
                }
                st.field = (g.step == Step::ClientId).then_some(Field::SpotifyId);
            }
            Err(_) => st.music.link = Link::Stopped(Trouble::ALL.into_iter().find(|t| format!("{t:?}").to_lowercase() == n)?),
        },
    }
    if !matches!(word, "" | "lyrics" | "only" | "on" | "off") {
        st.music.guide = Some(g);
    }
    Some(What::Settings(Page::Music))
}

/// The panel for Spotify, `spotify-playlists`, with whatever can be the matter: `spotify-queue-offline`. The songs are made up.
pub fn spotify(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::library::Library;
    use smooth_core::music::{Link, Load, Music, Tab, Trouble, Word};
    use smooth_core::spotify::{Answer, Ask, Card, Content, Fault, Found, Kind as Sort, Name, Off, Only, Part, Playlist, Queue, Thing, Track};
    let p = if name.starts_with("web") { "tube" } else { "spotify" };
    let songs = [
        ("Harbour Lights", "The Quiet Hours", 0x31546e),
        ("Seven Small Boats", "Mara Lindqvist", 0xb5583c),
        ("A Letter from the Very Last House at the End of the Long Road", "Orchestra of the Northern Islands, Mara Lindqvist, The Quiet Hours", 0x5d7a4a),
        ("Tin Roof", "Okello & Sons", 0xc9a227),
        ("Blue Hour", "Nine Rooms", 0x3d3f8f),
        ("Paper Moon", "Lena Park", 0x8c3f6d),
        ("Slow Train Home", "Tomas Vale", 0x2f7a78),
        ("Winter Garden", "Nine Rooms", 0x6b6f7a),
        ("First Snow", "Lena Park", 0xa9c4d4),
    ];
    // A cover: two colours and a circle, so that cutting one off would show.
    let cover = |st: &State, i: usize, tone: u32| {
        let url = format!("https://i.scdn.co/image/made{i}");
        let (a, n) = (rgb(tone), 160u32);
        let px = (0..n * n).flat_map(|k| {
            let (x, y) = ((k % n) as f32 / n as f32 - 0.5, (k / n) as f32 / n as f32 - 0.5);
            let at = ((0.42 - (x * x + y * y).sqrt()) * n as f32).clamp(0.0, 1.0);
            let c = a.mix(Color::BLACK, 0.25 + y * 0.5).mix(Color::WHITE, at * if x > y { 0.42 } else { 0.18 });
            [c.b, c.g, c.r, 1.0].map(|v| (v * 255.0) as u8)
        });
        st.icons.borrow_mut().insert(format!("{}{url}", crate::icons::COVER), Some(Bitmap::new(n, n, px.collect())));
        Some(url)
    };
    let names = [
        "Harbour Lights",
        "Small Boats",
        "Letters, Maps and Other Things That Were Found in the Very Last House",
        "Tin Roof",
        "Blue Hour",
        "Paper Moon",
        "Slow Train Home",
        "Winter Garden",
        "First Snow",
    ];
    let by = |a: &str| Name { uri: Some(format!("{p}:artist:{}", a.replace(|c: char| !c.is_ascii_alphanumeric(), ""))), name: a.into() };
    let tracks: Vec<Track> = songs
        .iter()
        .enumerate()
        .map(|(i, (t, a, tone))| Track {
            uri: format!("{p}:track:made{i}"),
            title: t.to_string(),
            artist: a.to_string(),
            cover: cover(st, i, *tone),
            album: Some(format!("{p}:album:made{i}")),
            on: names[i].into(),
            by: a.split(", ").map(by).collect(),
            lasts: 151 + i as i64 * 47,
            explicit: i % 4 == 2,
            off: None,
            number: i as u32 + 1,
            disc: 1,
        })
        .collect();
    let album = |i: usize| {
        let t = &tracks[i % 9];
        let kind = [Sort::Album, Sort::Album, Sort::Album, Sort::Single, Sort::Compilation][i % 5];
        Card { uri: format!("{p}:album:made{i}"), name: names_of(t), kind, by: t.by.clone(), year: (2024 - i).to_string(), cover: t.cover.clone() }
    };
    let artist = |i: usize| Card { uri: tracks[i].by[0].uri.clone().unwrap_or_default(), name: tracks[i].by[0].name.clone(), kind: Sort::Artist, cover: tracks[i].cover.clone(), ..Default::default() };
    let names = ["Morning run", "Rain on the window", "Songs for a long drive through the mountains", "Kitchen", "Focus", "Sunday", "New finds", "Old friends", "Quiet", "Garden party"];
    let lists: Vec<Playlist> =
        (0..20).map(|i| Playlist { uri: format!("{p}:playlist:made{i}"), name: names[i % 10].into(), cover: if i == 4 { None } else { tracks[i * 4 % 9].cover.clone() } }).collect();
    let list = |i: usize| Card {
        uri: lists[i].uri.clone(),
        name: lists[i].name.clone(),
        kind: Sort::Playlist,
        by: vec![Name { uri: None, name: "Lena".into() }],
        year: String::new(),
        cover: lists[i].cover.clone(),
    };
    let found = Found {
        best: Some(Thing::Card(album(4))),
        songs: tracks[2..].to_vec(),
        albums: (0..9).map(album).collect(),
        artists: vec![artist(4), artist(2)],
        playlists: (0..5).map(list).collect(),
        more: vec![Only::Albums],
    };
    if let Some(t) = &mut st.track {
        t.app = "Spotify.exe".into();
        t.title = if name.contains("long") { tracks[2].title.clone() } else { "Northern Lights".into() };
        t.artist = "The Quiet Hours".into();
    }
    let now = Track {
        uri: format!("{p}:track:now"),
        title: st.track.as_ref()?.title.clone(),
        artist: "The Quiet Hours".into(),
        album: Some(format!("{p}:album:made0")),
        on: "Harbour Lights".into(),
        by: vec![by("The Quiet Hours")],
        ..Default::default()
    };
    st.mini = true;
    if name.contains("pin") {
        // Two of them, or all there can be.
        lists[1..if name.contains("pinfull") { 4 } else { 3 }].iter().for_each(|l| st.cfg.music.toggle_pin(l));
    }
    // The pointer is on the sixth playlist, or on its pin. Each of them has three places, and the liked songs come first.
    if name.contains("over") {
        HOVER.set(Some(if name.contains("overpin") { 17 } else { 15 }));
        st.over = Some(Over::List(lists[4].uri.clone()));
    }
    let m = if p == "tube" { &mut st.web } else { &mut st.music };
    (m.link, m.settled, m.liked) = (Link::On, true, Some((now.uri.clone(), name.contains("liked"))));
    m.queue = Load::Here(Queue { now: Some(now), next: tracks.clone() });
    // Three more came without a word, or nobody has so many.
    let many = |n: usize| (0..n).map(|i| Card { uri: format!("{p}:playlist:made{i}"), ..list(i % 20) }).collect::<Vec<_>>();
    let shelf = |m: &mut Music, ask: Ask, cards: Vec<Card>, more: u32, next: Option<u32>| {
        m.lists.due(0);
        let total = cards.len() as u32 + more;
        m.lists.came(&ask, Part { cards, total, next });
    };
    shelf(m, Ask::Playlists(0), many(20), 0, None);
    m.browse.found = Load::Here(found.clone());
    let (mut page, mut part, mut failed) = (None, "", None);
    for word in name.split('-').skip(1) {
        let fault = match word {
            "menu" | "queue" | "liked" | "long" | "pinned" | "pinfull" | "over" | "overpin" => None,
            "playlists" => {
                m.tab = Tab::Playlists;
                st.drafts.insert(Field::Lists, TextBox::default());
                st.field = Some(Field::Lists);
                None
            }
            "many" | "kept" | "alone" | "some" | "few" => {
                m.lists = Default::default();
                let n = match word {
                    "many" => 1000,
                    "alone" => 0,
                    "few" => 3,
                    _ => 11,
                };
                shelf(m, Ask::Playlists(0), many(n), if word == "kept" { 4 } else { 0 }, (word == "some").then_some(50));
                None
            }
            "records" => {
                m.lists.shelf = smooth_core::library::Shelf::Albums;
                shelf(m, Ask::Albums(0), (0..12).map(album).collect(), 0, None);
                None
            }
            // Something stands in the field.
            "filter" | "nothing" | "link" | "other" => {
                let text = match word {
                    "filter" => "RAIN",
                    "nothing" => "zzz",
                    "link" => "https://open.spotify.com/playlist/37i9dQZEVXcMade?si=1",
                    _ => "https://open.spotify.com/album/made",
                };
                st.drafts.insert(Field::Lists, TextBox::new(text));
                None
            }
            "added" => {
                for (i, n) in [(3, "Daylist"), (5, "Discover Weekly")] {
                    st.cfg.music.add(&Playlist { uri: format!("{p}:playlist:own{i}"), name: n.into(), cover: tracks[i].cover.clone() });
                }
                m.word = Some(Word::Added);
                None
            }
            "nolink" => {
                m.word = Some(Word::NoLink);
                None
            }
            "nosongs" => {
                m.word = Some(Word::NoSongs);
                None
            }
            "stranger" => {
                m.place = Some(format!("{p}:playlist:elsewhere"));
                None
            }
            "shared" => {
                m.shared = Some(false);
                None
            }
            "keys" => {
                m.lists.go(smooth_core::browse::Go::By(1), 9, false);
                m.lists.go(smooth_core::browse::Go::By(4), 9, false);
                None
            }
            "mine" => {
                page = Some(Card { name: tr("Liked Songs").into(), ..Card::of(if p == "tube" { smooth_core::tube::LIKED } else { smooth_core::spotify::LIKED }, "", None)? });
                None
            }
            "search" => {
                m.tab = Tab::Search;
                st.drafts.insert(Field::Song, TextBox::new("nine"));
                st.field = Some(Field::Song);
                None
            }
            // The best match is a song, or there is none.
            "song" => {
                m.browse.found = Load::Here(Found { best: Some(Thing::Song(tracks[2].clone())), ..found.clone() });
                None
            }
            "songs" | "albums" | "artists" | "lists" => {
                m.browse.show(match word {
                    "songs" => Only::Songs,
                    "albums" => Only::Albums,
                    "artists" => Only::Artists,
                    _ => Only::Playlists,
                });
                None
            }
            "recent" => {
                m.browse.recent = ["nine rooms", "harbour lights", "songs for a long drive through the mountains and back"].map(String::from).to_vec();
                None
            }
            // Pages, and what can be on them.
            "album" | "artist" | "list" => {
                page = Some(match word {
                    "album" => album(4),
                    "artist" => artist(4),
                    _ => list(0),
                });
                None
            }
            "discs" | "closed" | "half" | "cut" => {
                part = word;
                None
            }
            "blank" => {
                st.drafts.insert(Field::Song, TextBox::default());
                m.browse.found = Load::No;
                None
            }
            "loading" => {
                (m.queue, m.browse.found, m.liked) = (Load::Coming, Load::Coming, None);
                m.lists = Library::of(m.lists.shelf);
                m.lists.due(0);
                part = word;
                None
            }
            "empty" => {
                if let Load::Here(q) = &mut m.queue {
                    q.next.clear();
                }
                m.browse.found = Load::Here(Found::default());
                m.lists = Library::of(m.lists.shelf);
                shelf(m, if m.lists.shelf == Default::default() { Ask::Playlists(0) } else { Ask::Albums(0) }, vec![], 0, None);
                part = word;
                None
            }
            "going" => {
                m.going = Some(if m.tab == Tab::Playlists { format!("{p}:playlist:made1") } else { format!("{p}:track:made2") });
                None
            }
            "queued" => {
                m.word = Some(Word::Queued);
                None
            }
            "moved" => {
                m.word = Some(Word::Moved);
                None
            }
            // It goes wrong when something is clicked, not when it is looked at.
            "click" => {
                let f = match &m.queue {
                    Load::Failed(f) => *f,
                    _ => return None,
                };
                m.word = Some(Word::Fault(f));
                m.queue = Load::Here(Queue { now: None, next: tracks.clone() });
                None
            }
            "out" => {
                m.link = Link::Out;
                None
            }
            "waiting" => {
                m.link = Link::Waiting;
                None
            }
            "expired" => {
                m.link = Link::Stopped(Trouble::Expired);
                st.cfg.music.spotify = "0123456789abcdef".repeat(2);
                None
            }
            "elsewhere" => {
                st.track = None;
                if let Load::Here(q) = &mut m.queue {
                    q.now = Some(tracks[4].clone());
                }
                None
            }
            "offline" => Some(Fault::Offline),
            "premium" => Some(Fault::Premium),
            "refused" => Some(Fault::Refused),
            "nodevice" => Some(Fault::NoDevice),
            "busy" => Some(Fault::Busy(40)),
            "quota" => Some(Fault::Quota(Some(7 * 3600))),
            "server" => Some(Fault::Server),
            "signin" => Some(Fault::SignIn),
            "odd" => Some(Fault::Odd),
            "saved" | "chosen" | "playing" | "mixed" => None,
            // Somebody plays a very long list.
            "crowd" => {
                if let Load::Here(q) = &mut m.queue {
                    q.next = (0..200).map(|i| Track { uri: format!("{p}:track:crowd{i}"), ..tracks[i % 9].clone() }).collect();
                }
                None
            }
            _ => return None,
        };
        if let Some(f) = fault {
            failed = Some(f);
            (m.queue, m.browse.found, m.liked) = (Load::Failed(f), Load::Failed(f), None);
            let ask = if name.contains("some") {
                m.lists.more();
                Ask::Playlists(50)
            } else {
                m.lists = Library::of(m.lists.shelf);
                m.lists.due(0).unwrap()
            };
            m.lists.failed(&ask, f);
        }
    }
    // What was found belongs to what stands in the field.
    if m.tab == Tab::Search && m.browse.found.here().is_some() {
        let found = std::mem::take(&mut m.browse.found);
        m.typed("nine");
        m.browse.found = found;
    }
    if let Some(mut c) = page {
        if name.contains("long") {
            (c.name, c.by) = (names_of(&tracks[2]), tracks[2].by.clone());
        }
        // Something was opened before, so the numbers need not begin at the top.
        let ask = m.show(c.clone(), 0.0, 0).into_iter().find(|a| !matches!(a, Ask::Liked(_))).unwrap();
        m.came(&Ask::Liked(c.uri.clone()), Ok(Answer::Liked(name.contains("saved"))), None);
        let n = if c.kind == Sort::Playlist { 9 } else { 12 };
        let own = c.kind == Sort::Liked;
        let song = |i: usize| {
            let mut t = Track { number: i as u32 + 1, uri: format!("{p}:track:page{i}"), ..tracks[i % 9].clone() };
            if c.kind == Sort::Playlist {
                t.off = [None, None, None, Some(Off::Local), None, Some(Off::Unavailable), None, None, None][i];
                t.lasts += if i == 6 { 3600 } else { 0 };
            } else if !name.contains("long") && !own {
                (t.artist, t.by) = (c.makers(), c.by.clone());
                if part == "discs" {
                    (t.disc, t.number) = (i as u32 / 6 + 1, i as u32 % 6 + 1);
                }
            }
            t
        };
        let mut all = Content { songs: (0..n).map(song).collect(), total: n as u32, ..Default::default() };
        match part {
            "loading" => return Some(What::Player),
            "closed" => all = Content { closed: true, ..Default::default() },
            "empty" => all = Content::default(),
            "half" => (all.total, all.next) = (140, Some(100)),
            _ if own => (all.total, all.next) = (1284, Some(50)),
            "cut" => (all.total, all.next) = (900, Some(smooth_core::browse::SONGS)),
            _ => {}
        }
        if c.kind == Sort::Artist {
            all = Content { albums: [0, 1, 2, 4, 3, 8].map(|i| Card { by: c.by.clone(), ..album(i) }).to_vec(), total: 6, ..Default::default() };
            all.albums.iter_mut().skip(4).for_each(|a| a.kind = Sort::Single);
        }
        let answer = if c.kind == Sort::Artist { Answer::More(all) } else { Answer::Page(c, Some(all)) };
        let answer = failed.filter(|_| part != "half").map_or(Ok(answer), Err);
        m.came(&ask, answer, None);
        if let (Some(f), "half") = (failed, part) {
            let more = m.more().remove(0);
            m.came(&more, Err(f), None);
        }
        st.field = None;
        if name.contains("chosen") {
            m.browse.go(smooth_core::browse::Go::By(1));
        }
        if name.contains("playing") {
            if let Load::Here(q) = &mut m.queue {
                q.now = q.now.take().map(|t| Track { uri: format!("{p}:track:page3"), ..t });
            }
        }
    }
    if name.contains("menu") {
        // Of a song, or of a playlist that was found: `menu-list`.
        let of = if name.contains("list") { Thing::Card(list(5)) } else { Thing::Song(tracks[2].clone()) };
        return Some(What::Menu(Menu::Music(of)));
    }
    Some(What::Player)
}

/// The same panel for YouTube Music with our extension, `web-search`; the settings about it, `web-off`, `web-on`, `web-old`,
/// `web-left` or `web-lost`; the row that offers it, `web-offer` and `web-no`, with `-colour`, `-wave` or `-plain`; and the guide: `web-paste`, `web-drop`, `web-met`,
/// `web-shut`, `web-deaf`, with `-edge`, `-other`, `-help`, `-missed`, `-off`, `-held`, `-copied` or the number of a moment behind it.
pub fn web(st: &mut State, name: &str) -> Option<What> {
    use smooth_core::browsers::Browser;
    use smooth_core::config::Player;
    use smooth_core::music::Link;
    use smooth_core::tube::Now;
    let word = name.strip_prefix("web-").unwrap_or_default();
    let has = |w: &str| word.split('-').any(|p| p == w);
    let step = match word.split('-').next()? {
        "paste" => Some(Step::Paste),
        "drop" => Some(Step::Drop),
        "met" => Some(Step::Met(Met::Yes)),
        "shut" => Some(Step::Met(Met::Shut)),
        "deaf" => Some(Step::Met(Met::Deaf)),
        _ => None,
    };
    if step.is_some() || has("offer") || has("no") {
        let what = tube(st, "tube")?;
        let edge = has("edge");
        let exe = if edge { r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" } else { r"C:\Program Files\Google\Chrome\Application\chrome.exe" };
        let app = if edge { "MSEdge" } else { "Chrome" };
        if let Some(t) = &mut st.track {
            t.app = app.into();
            st.sites.insert((t.app.clone(), t.title.clone()), smooth_core::sites::TUBE);
            let title = format!("{} | YouTube Music - {app}", t.title);
            st.wins.insert(0, smooth_platform::wins::Win { hwnd: 9_000_001, title, aumid: app.into(), exe: exe.into(), pid: 1, minimized: false, monitor: 1, size: (800.0, 600.0) });
        }
        (st.at_web, st.mini, st.large, st.web_no) = (false, false, true, has("no"));
        let face = [("colour", Player::Colour), ("wave", Player::Wave), ("plain", Player::Plain)].into_iter().find(|p| has(p.0));
        (st.cfg.look.player, st.face) = (face.map_or(Player::Cover, |p| p.1), true);
        let help = [("help", Stuck::Asked), ("slow", Stuck::Slow), ("missed", Stuck::Missed), ("off", Stuck::Off)].into_iter().find(|h| has(h.0)).map(|h| h.1);
        let browser = if has("other") {
            Browser::Other
        } else if edge {
            Browser::Edge
        } else {
            Browser::Chrome
        };
        let copied = has("copied").then_some(if step == Some(Step::Drop) { Copied::Folder } else { Copied::Address });
        let beat = word.split('-').find_map(|p| p.parse().ok()).unwrap_or(99);
        st.web_guide = step.map(|step| WebGuide { step, browser, exe: exe.into(), help, copied, held: has("held"), beat, ..Default::default() });
        return Some(what);
    }
    match word {
        "on" | "lost" | "old" => {
            st.cfg.music.tube = true;
            st.web_old = word == "old";
            st.web.link = if word == "lost" { Link::Waiting } else { Link::On };
        }
        "off" => {}
        "left" => st.web_left = true,
        _ => {
            let what = spotify(st, name)?;
            (st.at_web, st.mini, st.large, st.cfg.music.tube) = (true, true, false, true);
            if let Some(t) = &mut st.track {
                t.app = "Chrome".into();
                st.sites.insert((t.app.clone(), t.title.clone()), smooth_core::sites::TUBE);
            }
            let mixed = name.contains("mixed");
            st.web_now = Some(Box::new(Now {
                queue: st.web.queue.here().cloned().unwrap_or_default(),
                heard: Default::default(),
                playing: true,
                liked: st.web.liked.as_ref().map(|l| l.1),
                signed: true,
                shuffle: Some(mixed),
                again: Some(mixed as u8),
            }));
            if let Some(mut t) = st.track.take() {
                st.web_ways(&mut t);
                st.track = Some(t);
            }
            if let Some(p) = crate::icons::load(crate::icons::TUBE, None) {
                st.icons.borrow_mut().insert(crate::icons::TUBE.into(), Some(Bitmap::new(p.w, p.h, p.bgra)));
            }
            return Some(what);
        }
    }
    Some(What::Settings(Page::Music))
}

/// What the album of a made-up song is called.
fn names_of(t: &smooth_core::spotify::Track) -> String {
    t.on.clone()
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
}

/// Weeks of copying: one of every kind first, as it comes in life, then long and short texts, links, colours, files and
/// pictures, some of them kept. All of it made up.
pub fn messy(st: &mut State) {
    let utc = os::util::now();
    let picture = |n: &str| format!("C:\\Windows\\Web\\{n}.jpg");
    let pictures = ["Wallpaper\\ThemeB\\img25", "Screen\\img105", "Wallpaper\\ThemeC\\img30", "Screen\\img104", "Wallpaper\\ThemeA\\img21", "Screen\\img101"].map(picture);
    const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let from = |name: &str, program: &str| Some(Source { name: name.into(), program: program.into() });
    let text = |t: &str| StashKind::Text(t.into());
    let documents = |names: &[&str]| StashKind::Files(names.iter().map(|n| format!(r"C:\Users\Camille\Documents\{n}")).collect());
    let many: Vec<String> =
        ["rapport final (v3).docx", "plan du rez-de-chaussée.pdf", "budget 2025.xlsx"].into_iter().map(String::from).chain((4..24).map(|n| format!("photo du chantier {n:02}.jpg"))).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let texts = [
        "Le port de plaisance ferme à 19 h, passez avant avec les deux jeux de clés.",
        "Réunion déplacée à jeudi 14 h, salle du fond",
        "FR76 3000 4000 0500 0012 3456 789",
        "https://www.rust-lang.org/learn",
        "14, rue des Tanneurs, 2e étage à droite",
        "#e8604c",
        "cargo test --workspace -- --nocapture",
        "Passeport, billets, chargeur, adaptateur",
        "SELECT name, total\nFROM orders\nWHERE total > 100\nORDER BY total DESC;",
    ];
    st.stash = Default::default();
    for n in (0..66).rev() {
        let at = utc - 9000 - n * n * 90;
        let shown = |p: &String| os::image::load(p, 4096).ok().map(|x| Picture { w: x.w, h: x.h, bytes: 800_000, shot: n % 2 == 0 });
        match n % 9 {
            4 if n / 9 + 1 < pictures.len() as i64 => {
                let p = &pictures[(n / 9) as usize + 1];
                st.stash.push_from(StashKind::Image(p.clone()), at, shown(p), from("Microsoft Edge", EDGE));
            }
            7 => {
                let name = ["budget 2025.xlsx", "photos du port.zip", "rapport final (v3).docx", "plan.pdf"][(n / 9) as usize % 4];
                st.stash.push_from(documents(&[name]), at, None, from("Explorateur", r"C:\Windows\explorer.exe"));
            }
            _ => {
                let t = texts[(n as usize * 7) % texts.len()];
                // Each one is its own.
                let t = if n < 9 { t.to_string() } else { format!("{t} · {n}") };
                st.stash.push_from(StashKind::Text(t), at, None, from("Bloc-notes", r"C:\Windows\notepad.exe"));
            }
        }
    }
    let letter = "Bonjour,\n\nVous trouverez ci-joint le devis pour la réfection de la toiture, avec le détail des matériaux et la main-d’œuvre. N’hésitez pas à me rappeler si un point n’est pas clair : je reste joignable jusqu’à vendredi.\n\nPour l’échafaudage, il faudra prévenir la mairie au moins quinze jours avant. Je m’occupe de la demande si vous me donnez votre accord d’ici la fin de la semaine.\n\nBien à vous,\nCamille Verdier";
    let code = "    fn settle(&mut self, now: Instant) -> bool {\n        let left = self.until.saturating_duration_since(now);\n        if left.is_zero() {\n            self.rest();\n            return true;\n        }\n        self.later(Tick::Settle, left)\n    }";
    let long = "https://www.boutique-du-port.example/catalogue/voiles-et-greement/grand-voile-lattee-32m2?couleur=bleu%20nuit&taille=32&utm_source=lettre&utm_medium=courriel&utm_campaign=printemps-2025&panier=8f14e45fceea167a5a36dedd4bea2543";
    let big = os::image::load(&pictures[0], 4096).ok().map(|x| Picture { w: x.w, h: x.h, bytes: 4_300_000, shot: true });
    let notes = r"C:\Windows\notepad.exe";
    let first = [
        (5400, documents(&["contrat de location signé.pdf"]), None, from("Explorateur", r"C:\Windows\explorer.exe")),
        (3900, text("rgb(232, 96, 76)"), None, from("Bloc-notes", notes)),
        (3000, text("https://www.rust-lang.org/learn"), None, from("Microsoft Edge", EDGE)),
        (2100, text("Parfait 👍🎉 à jeudi !"), None, from("Microsoft Edge", EDGE)),
        (1500, text(code), None, from("Bloc-notes", notes)),
        (1140, text("#2F7CF6"), None, from("Bloc-notes", notes)),
        (840, documents(&many), None, from("Explorateur", r"C:\Windows\explorer.exe")),
        (560, text(long), None, from("Microsoft Edge", EDGE)),
        (380, StashKind::Image(pictures[0].clone()), big, from("Outil Capture d’écran", "")),
        (190, text("482 913"), None, from("Microsoft Edge", EDGE)),
        (20, text(letter), None, from("Bloc-notes", notes)),
    ];
    for (ago, k, p, s) in first {
        st.stash.push_from(k, utc - ago, p, s);
    }
    for i in [3, 21, 40] {
        if let Some(x) = st.stash.items.get_mut(i) {
            x.pinned = true;
        }
    }
}

/// What people copy together with a password. All of it made up.
fn secrets(st: &mut State) {
    const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let from = |name: &str, program: &str| Some(Source { name: name.into(), program: program.into() });
    let (edge, notes) = (from("Microsoft Edge", EDGE), from("Bloc-notes", r"C:\Windows\notepad.exe"));
    st.stash = Default::default();
    st.stash.judge(true);
    let all = [
        (9000, "#2F7CF6", &notes),
        (5200, "sk-demo-4f8Kq2mVt7Rw4Ln9Bs3Hd6Yf", &notes),
        (3400, "https://www.rust-lang.org/learn", &edge),
        (1900, "postgres://camille:voilier-du-port@db.example.org/regates", &notes),
        (1100, "Réunion déplacée à jeudi 14 h, salle du fond", &edge),
        (240, "Voilier2024!", &edge),
        (90, "camille@example.org", &edge),
        (15, "kT7#wZ4&nBq9$Lx2", &edge),
    ];
    for (ago, t, s) in all {
        st.stash.push_from(StashKind::Text(t.into()), os::util::now() - ago, None, s.clone());
    }
}

/// A copied picture is selected, `picture=shot.png` for one of one's own, and its words are on their way.
fn words(st: &mut State, name: &str, picture: Option<&str>) {
    let why = match name {
        "clips-reading" => Some(None),
        "clips-notext" => Some(Some(NoWords::None)),
        "clips-nolanguage" => Some(Some(NoWords::NoLanguage)),
        "clips-text" => None,
        _ => return,
    };
    let path = picture.unwrap_or(r"C:\Windows\Web\Screen\img101.jpg");
    if let Ok(Pixels { w, h, .. }) = os::image::load(path, 4096) {
        let bytes = std::fs::metadata(path).map_or(0, |m| m.len());
        st.stash.push(StashKind::Image(path.into()), os::util::now() - 2, Some(Picture { w, h, bytes, shot: true }));
    }
    st.clips = st.stash.find("", st.sort);
    st.selected = 0;
    st.reading = why.zip(st.clips.get(st.selected)).map(|(why, &id)| Reading { id, why });
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `clock-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Rc<Gfx>, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("clock-volume", Some(v)) => st.sound.volume = v,
            ("clock-timer", Some(v)) => st.timer = Some(Timer::new(600, Duration::from_secs_f32(v), false, st.now)),
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                st.icons.borrow_mut().extend(icons.clone());
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                        if let Some(m) = &out.morph {
                            m.draw(p, st.controls_on(ctx.monitor).map_or(0.0, |c| c.at), out.wave.map(|w| w.0), None);
                        }
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| views::body(&mut Ui::new(p, &st, ctx), &what));
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, s, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&st.pal, &what, r.h), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r, _)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let body = "### New\n- ButterSmooth updates itself: a small packet at the end of the bar says so, one click brings it.\n- Windows can be moved to another screen by dragging their preview.\n### Better\n- Alt+Tab lays windows out wider than tall.\n- Notifications show the picture of whoever wrote.\n";
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, day: Some(Date::new(2026, 5, 14)), body: body.into(), url: String::new(), api: String::new(), size: 8_400_000, sum: String::new(), page: String::new() };
    let papers = vec![release.paper()];
    Update { release: Some(release), looked: Some(Date::new(2026, 5, 14).at(16 * 60)), papers, ..Default::default() }
}

/// Notes with a scene for each word in `scenes`, as they would stand in `CHANGELOG.md`.
pub fn told(scenes: &[&str], rest: bool) -> String {
    let all = [
        (
            "clock",
            "L’heure prend toute la place.",
            "Un clic sur l’horloge ouvre un grand cadran, le mois entier et ce qui vient ensuite. La trotteuse glisse sans jamais sauter. Clic droit pour choisir un autre cadran.",
        ),
        ("screens", "Un écran, une barre", "Chaque écran choisit ses widgets. Un clic sur « Alléger », et ceux de côté ne gardent que vos applis et l’heure."),
        ("themes", "Neuf thèmes", "Du noir de Graphite au papier clair. La barre et tous les panneaux changent de couleur ensemble."),
        ("clips", "Triez le presse-papiers", "Cochez plusieurs éléments, puis supprimez-les ou gardez-les d’un coup. « Annuler » rattrape une erreur."),
        ("call", "Votre appel Discord dans la barre", "Qui parle, depuis combien de temps, et de quoi couper le micro sans quitter votre jeu."),
        ("calendar", "Un calendrier en grand", "Le mois ou la semaine d’un côté, la journée de l’autre. Écrivez « dentiste demain 16 h », c’est noté."),
        ("spaces", "Vos espaces de travail", "Gardez ce qui est ouvert sous un nom, et retrouvez chaque fenêtre à sa place en un clic."),
    ];
    let mut md: String = all.iter().filter(|a| scenes.contains(&a.0)).map(|(s, t, x)| format!("- **{t}** {x} <!-- scene: {s} -->\n")).collect();
    if rest {
        md += "### Mieux\n- Le minuteur consomme moins quand il tourne.\n- Une séance de concentration se lit d’un coup d’œil à côté de l’heure.\n- Le grand calendrier s’ouvre sans rien superposer.\n- Les raccourcis s’écrivent comme sur votre clavier : Entrée, Maj, Échap.\n### Corrigé\n- Chaque clic sur une icône en arrière-plan arrive à son programme.\n- La barre retrouve sa place quand un écran se rallume.\n- Les listes suivent la vitesse de molette réglée dans Windows.\n- Après une veille, aucune partie de la barre ne reste vide.\n";
    }
    md
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

/// What the compositor lays under it: the wallpaper, blurred, and with what would hide the words taken back.
fn behind(p: &Painter, st: &State, r: Rect, radius: f32) {
    let Some(b) = st.wallpaper.as_ref() else { return };
    let (w, h) = (320, 320 * p.area().h as u32 / p.area().w as u32);
    let mut px = Pixels { w: b.w, h: b.h, bgra: b.bgra.to_vec() }.shrink(w, h.max(1));
    px.blur(4);
    let k = w as f32 / p.area().w;
    let (x, y) = ((r.x * k).max(0.0) as u32, (r.y * k).max(0.0) as u32);
    let (cw, ch) = (((r.w * k) as u32).clamp(1, px.w - x), ((r.h * k) as u32).clamp(1, px.h - y));
    let mut cut = Vec::with_capacity((cw * ch * 4) as usize);
    for row in y..y + ch {
        for c in px.bgra[((row * px.w + x) * 4) as usize..][..(cw * 4) as usize].as_chunks::<4>().0 {
            let v = [c[0], c[1], c[2]].map(|c| st.pal.veil.at(c as f32 / 255.0));
            let grey = 0.0722 * v[0] + 0.7152 * v[1] + 0.2126 * v[2];
            let more = if st.pal.dark { 1.55 } else { 1.35 };
            cut.extend(v.map(|v| ((grey + (v - grey) * more).clamp(0.0, 1.0) * 255.0).round() as u8));
            cut.push(255);
        }
    }
    p.image(&Bitmap::new(cw, ch, cut), r, radius, 1.0);
}
/// The solid bar.
fn slab(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    glass(p, st, r, radius);
    if !st.bar_shines() {
        p.fill(r, radius, st.pal.solid);
        p.stroke(r, radius, 1.0, st.pal.rim);
    }
}
fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32) {
    for i in (1..=14).rev() {
        let g = i as f32 * 1.6;
        p.fill(
            rect(r.x - g, r.y - g + 5.0, r.w + 2.0 * g, r.h + 2.0 * g),
            radius + g,
            Color::BLACK.alpha(if st.pal.dark { 0.018 } else { 0.007 } * crate::overlay::Overlay::shadow(st) / st.pal.shade),
        );
    }
    if st.cfg.look.glass == Glass::Solid {
        p.fill(r, radius, st.pal.solid);
    } else {
        behind(p, st, r, radius);
        p.fill_gradient(r, radius, &[(0.0, st.pal.tint.0), (1.0, st.pal.tint.1)], false);
    }
    p.stroke(r, radius, 1.0, st.pal.rim);
}

/// The gallery of the themes at rest.
fn gallery(p: &mut Painter, st: &State, ctx: Ctx, stage: crate::gallery::Stage) {
    use crate::gallery;
    let mut s = views::small::centre(st, ctx);
    p.clip(stage.r);
    for i in 0..smooth_core::theme::ALL.len() {
        let far = i as f32 - stage.now as f32;
        if far.abs() > 2.0 {
            continue;
        }
        let look = gallery::worn(&st.cfg.look, i);
        (s.pal, s.cfg.look) = (st.colours(&look), look);
        let (w, h) = views::small::SLIDE;
        let q = rect(stage.r.cx() - w / 2.0 + far * gallery::STEP, stage.r.y + (gallery::PASS - h) / 2.0, w, h);
        if far == 0.0 {
            p.inner(q, |p| views::small::theme(p, &s, ctx));
            continue;
        }
        let k = p.scale;
        let (pw, ph) = ((w * k) as u32, (h * k) as u32);
        if let Ok(px) = p.gfx().offscreen(pw, ph, k, |p| views::small::theme(p, &s, ctx)) {
            p.image(&Bitmap::new(pw, ph, px), q, 0.0, gallery::DIMMED);
        }
    }
    gallery::draw_name(p, &st.pal, gallery::name(stage.r), stage.now);
    p.fill(gallery::pill(stage.r, stage.now), 3.0, st.pal.text);
    for right in [false, true] {
        if if right { stage.now + 1 < smooth_core::theme::ALL.len() } else { stage.now > 0 } {
            gallery::draw_arrow(p, &st.pal, gallery::arrow(stage.r, right), right);
        }
    }
    p.unclip();
}

/// The people in a call, the first on top, and the ring around whoever speaks.
fn lights(p: &Painter, st: &State, out: &Out) {
    for l in &out.lights {
        p.fill(rect(l.r.x, l.r.y, l.reach(&st.peaks), l.r.h), l.r.h / 2.0, l.color);
    }
}
fn faces(p: &Painter, st: &State, out: &Out) {
    for f in out.faces.iter().rev() {
        if f.loose {
            crate::faces::loose(p, &st.pal, f, f.r);
        }
        if f.quiet.is_none() && st.company.speaking.contains(&f.id) {
            crate::faces::ring(p, &st.pal, f, f.r);
        }
    }
}
/// One view the way the compositor would show it.
pub fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect) -> Out {
    let mut out = Out::default();
    // It takes the place of all else.
    if let Some(l) = views::level::of(st, ctx, w, (r.w, r.h)) {
        p.inner(r, |p| crate::level::draw(p, st, &l));
        return out;
    }
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.chosen);
        }
        if HOVER.get() == Some(ALL) {
            out.spots.iter().filter_map(Spot::lit).for_each(|(r, q)| p.fill(r, q, st.pal.glow));
        }
        if let Some(l) = &out.timeline {
            l.draw(p);
        }
        if let Some(d) = &out.gauge {
            p.ring(d.r.cx(), d.r.cy(), d.r.h / 2.0 - d.line / 2.0, d.line, d.value, d.fill, d.track);
        }
        for s in &out.sprites {
            let up = matches!((&s.draw, &st.over), (Drawn::Cover(c), Some(Over::Offer(_, i))) if c.place == i + 1);
            draw_sprite(p, &st.pal, s, if up { s.r.inset(-1.0, -1.0) } else { s.r });
        }
        faces(p, st, &out);
        if let Some(f) = out.peek {
            crate::peek::still(&mut Ui::new(p, st, ctx), f);
        }
        if let Some(f) = out.fan {
            crate::fan::still(&mut Ui::new(p, st, ctx), f);
        }
        if let Some(l) = &out.level {
            crate::level::draw(p, st, l);
        }
        lights(p, st, &out);
        if let Some(l) = &out.swing {
            l.draw(p, st.levels);
        }
        let at = st.controls_on(ctx.monitor).map_or(0.0, |c| c.at);
        let (wave, lit) = (out.wave.map(|w| w.0), HOVER.get().and_then(|i| out.spots.get(i)).and_then(|s| s.pic.as_deref()));
        if let Some(m) = &out.morph {
            m.draw(p, at, wave, lit);
        }
        let shown = |r| out.morph.as_ref().map_or((r, 1.0), |m| m.wave(r, at));
        if let Some((r, c)) = out.wave {
            let ((r, much), k) = (shown(r), shown(r).0.w / r.w);
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6 * k, r.cy() - h / 2.0, 3.4 * k, h), 1.7 * k, c.alpha(c.a * much));
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            let (end, much) = shown(wave.unwrap_or(rect(r.right(), r.y, 1.0, r.h)));
            let r = if much < 1.0 { r.offset(ASIDE * (1.0 - much), 0.0) } else { rect(r.x, r.y, r.w.min(end.x - 8.0 - r.x), r.h) };
            p.text_fading(t, r, TextStyle { color: s.color.alpha(s.color.a * much), ..*s }, 24.0);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        if let (Some(i), None) = (HOVER.get(), out.body) {
            if let Some((r, q)) = out.spots.get(owner(&out, i)).filter(|s| !s.bare).and_then(Spot::lit) {
                p.fill(r, q, st.pal.glow);
            }
        }
        if out.body.is_none() {
            hidden(p, st, &out);
        }
        for (_, r, q) in &out.thumbs {
            p.fill_gradient(*r, *q, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some(s) = &out.scene {
            let e = crate::showcase::Exposed::new(st, p.shared(), ctx, s, 1.0, None);
            // The second time with its pictures.
            for _ in 0..2 {
                p.small(e.at, e.k, |p| {
                    let r = rect(0.0, 0.0, e.size.0, e.size.1);
                    glass(p, &e.st, r, views::radius(&e.st.pal, &e.what, r.h));
                    p.fill(r, views::radius(&e.st.pal, &e.what, r.h), e.st.pal.solid);
                    view(p, &e.st, e.ctx, &e.what, r);
                });
                let wanted: Vec<String> = e.st.wanted.borrow_mut().drain().collect();
                for k in wanted {
                    let i = crate::icons::load(&k, None).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                    e.st.icons.borrow_mut().insert(k, i);
                }
            }
            p.text(e.name(), s.name, Ui::style(14.0, 600, st.pal.text, smooth_compose::Align::Left));
        }
        if let Some(b) = &out.perch {
            b.draw(p, st.pal.text, st.pal.dark);
        }
        if let Some(l) = &out.rail {
            p.fill(l.r, 1.0, st.pal.text);
        }
        if let Some((r, h)) = out.body {
            p.clip(r);
            let begin = if st.lyrics.open { out.begin } else { 0.0 };
            p.inner(rect(r.x, r.y - (SCROLLED.load(Relaxed) as f32 + begin).min((h - r.h).max(0.0)), r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                let o = ui.out;
                if let Some((r, q)) = HOVER.get().and_then(|i| o.spots.get(owner(&o, i))).filter(|s| !s.bare).and_then(Spot::lit) {
                    p.fill(r, q, st.pal.glow);
                }
                hidden(p, st, &o);
                faces(p, st, &o);
                lights(p, st, &o);
                if let Some(s) = o.gallery {
                    gallery(p, st, ctx, s);
                }
                for t in &o.tiles {
                    crate::logo::portrait(p, &st.pal, t.r, t.way);
                }
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.chosen);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
        }
    });
    out
}
/// What the widgets that are joined lie on, and whether one is about to join them there.
pub fn grounds(st: &State, ctx: Ctx, all: &[(Island, Rect)], slots: &[(Island, Rect)]) -> Vec<(Rect, bool)> {
    let row: Vec<_> = slots.iter().map(|a| a.0).collect();
    let runs = layout::runs(st, ctx, &row, None, false);
    let of = |r: &layout::Run| {
        let at = if r.room.is_empty() { all } else { slots };
        let to = r.place(|i| at.iter().find(|a| a.0 == i).map(|a| a.1))?;
        Some((if st.cfg.bar.dock() { to.inset(2.0, 1.0) } else { to }, !r.room.is_empty()))
    };
    runs.iter().filter_map(of).collect()
}
/// The widgets, and with each those it lies on one ground with.
fn pieces(st: &State, ctx: Ctx, all: &[(Island, Rect)]) -> Vec<(Vec<Island>, Rect)> {
    let runs = layout::runs(st, ctx, &all.iter().map(|a| a.0).collect::<Vec<_>>(), None, false);
    let mut out: Vec<(Vec<Island>, Rect)> = vec![];
    for (i, r) in all.iter().filter(|a| a.1.w > 0.0) {
        match out.last_mut().filter(|o| runs.iter().any(|x| x.who.contains(&o.0[0]) && x.who.contains(i))) {
            Some((who, o)) => {
                who.push(*i);
                o.w = r.right() - o.x;
            }
            None => out.push((vec![*i], *r)),
        }
    }
    out
}
fn paint(gfx: &Rc<Gfx>, st: &State, list: &[What], scale: f32, name: &str, live: &[(isize, Rc<Bitmap>)]) -> Result<(u32, u32, Vec<u8>)> {
    let name = name.strip_prefix("tip-take-").unwrap_or(name);
    if name.starts_with("arrivals") && !matches!(name, "arrivals-menu" | "arrivals-all") {
        return corner(gfx, st, scale);
    }
    let sh = &gfx.shared;
    let word = |w: &str| name.split('-').find_map(|x| x.strip_prefix(w));
    let wide = name.split('-').find_map(|x| x.strip_prefix('w')?.parse().ok()).unwrap_or(1920.0);
    let high = name.split('-').find_map(|x| x.strip_prefix('h')?.parse().ok()).unwrap_or(1080.0);
    let mut ctx = Ctx { docked: word("joined").is_some(), apps: 10, monitor: 1, w: wide, h: high, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    for i in [Island::Music, Island::Status] {
        ctx.widths[i as usize] = st.cfg.width(i);
    }
    // The windows of Alt+Tab are in the bar.
    let switch = list == [What::Switch];
    let list = if switch { &[] } else { list };
    let (w, h) = match list.first() {
        None => (wide, 130.0),
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    // `rest`: with what is still there of the bar beside the windows of Alt+Tab.
    let mut scene = |rest: bool| {
        gfx.offscreen(pw, ph, scale, |p| {
            match &st.wallpaper {
                Some(b) => p.image(b, p.area(), 0.0, 1.0),
                None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
            }
            match list.first() {
                None => {
                    let mut all = layout::islands(st, sh, &mut ctx, None);
                    let dock = layout::dock(st, ctx, &all);
                    let hidden = switch && word("hidden").is_some();
                    let row = pieces(st, ctx, &all);
                    let windows = switch.then(|| views::switcher::place(st, sh, ctx, if hidden { &[] } else { &row }, !hidden, 0.0));
                    if windows.as_ref().is_some_and(|w| w.whole) {
                        all.clear();
                    }
                    let dock = dock.filter(|_| windows.as_ref().is_none_or(|w| !w.whole));
                    if let Some(w) = &windows {
                        all.retain(|a| rest && !w.covers.contains(&a.0));
                    }
                    let down = if st.cfg.bar.edge == smooth_core::config::Edge::Top { 0.0 } else { h - ctx.h };
                    let slots = all.clone();
                    if let Some((who, x)) = word("held.").and_then(|h| h.split_once('.')) {
                        // On top of the others, like the real one, with all it is joined with.
                        if let Some(k) = all.iter().position(|a| format!("{:?}", a.0).to_lowercase() == who) {
                            let by = x.parse().unwrap_or(0.0) - all[k].1.cx();
                            let hand = st.cfg.bar.mates(all[k].0);
                            let (mut held, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|a| hand.contains(&a.0));
                            held.iter_mut().for_each(|a| a.1.x += by);
                            all = rest;
                            all.extend(held);
                        }
                    }
                    let wings = dock.filter(|_| !ctx.docked).map(|d| layout::wings(st, ctx, &slots).into_iter().map(move |w| (w.1, d.1)));
                    for (r, q) in dock.into_iter().chain(wings.into_iter().flatten()) {
                        let r = r.offset(0.0, down);
                        slab(p, st, r, q);
                    }
                    for (r, offered) in grounds(st, ctx, &all, &slots) {
                        let r = r.offset(0.0, down);
                        let round = (r.h / 2.0).min(24.0);
                        if dock.is_none() {
                            glass(p, st, r, round);
                        } else {
                            p.fill(r, round, st.pal.solid);
                            p.fill(r, round, st.pal.card);
                            p.stroke(r, round, 1.0, st.pal.rim);
                        }
                        if offered {
                            p.stroke(r, round, 1.5, st.pal.accent.alpha(0.8));
                        }
                    }
                    for (i, r) in all {
                        let r = r.offset(0.0, down);
                        let what = What::Island(i);
                        if (dock.is_none() || i == Island::Tools) && !ctx.in_run(i) {
                            glass(p, st, r, views::radius(&st.pal, &what, r.h));
                        }
                        if ctx.line(i) {
                            let l = views::bar::line(r.h);
                            p.fill(l.offset(r.x, r.y), 0.0, st.pal.line);
                        }
                        view(p, st, ctx, &what, r);
                    }
                    if let Some(w) = windows {
                        let r = w.r.offset(0.0, down);
                        if w.own {
                            glass(p, st, r, views::radius(&st.pal, &What::Switch, r.h));
                        }
                        if let Some((m, q)) = views::switcher::mark(st, sh, r) {
                            p.fill(m, q, st.pal.chosen);
                        }
                        view(p, st, ctx, &What::Switch, r);
                    }
                }
                Some(x) => {
                    let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                    glass(p, st, r, views::radius(&st.pal, x, r.h));
                    view(p, st, ctx, x, r);
                    if *x == What::Overview {
                        shop::wall(p, st, ctx, r, scale, live);
                    }
                    // What lies on it.
                    if let Some(who) = st.trumpet.routing.as_deref().filter(|_| *x == crate::trumpet::PANEL) {
                        let who = Some(who).filter(|w| !w.is_empty());
                        let list = What::Menu(Menu::Places(who.map(String::from)));
                        if let Some(from) = views::trumpet::leads_from(st, r, who) {
                            let s = views::size(st, sh, ctx, &list);
                            let to = layout::beside(st, ctx, from, s, who.is_none(), r);
                            glass(p, st, to, views::radius(&st.pal, &list, to.h));
                            view(p, st, ctx, &list, to);
                        }
                    }
                }
            }
        })
    };
    let mut px = scene(true)?;
    if switch {
        let part = views::switcher::DIM;
        px.iter_mut().zip(scene(false)?).for_each(|(a, b)| *a = (*a as f32 * part + b as f32 * (1.0 - part)).round() as u8);
    }
    Ok((pw, ph, px))
}

/// Some downloads that have just come. None of these files exists.
pub fn arrived(st: &mut State, name: &str) {
    use smooth_core::arrivals::Face;
    let all = [
        ("ButterSmooth-Setup.exe", 14_800_000, Some("github.com"), Face::Risky),
        ("Billets de train Lyon - Annecy (aller et retour).pdf", 248_000, Some("sncf-connect.com"), Face::Kind),
        ("lac-d-annecy.jpg", 3_420_000, Some("commons.wikimedia.org"), Face::Picture),
    ];
    let now = Instant::now();
    for (n, bytes, site, face) in all.into_iter().skip(if name == "arrivals-one" { 2 } else { 0 }) {
        let path = if face == Face::Picture { r"C:\Windows\Web\Screen\img104.jpg".into() } else { format!(r"C:\Users\Ada\Downloads\{n}") };
        let id = st.arrivals.shelf.put(path, bytes, site.map(String::from), face, None, now);
        st.arrivals.shelf.items.iter_mut().filter(|a| a.id == id).for_each(|a| a.name = n.into());
    }
    (st.arrivals.on, st.arrivals.open) = (Some(1), name.ends_with("-list"));
    st.cfg.alerts.do_not_disturb |= name.ends_with("-quiet");
    if name.contains("-coming") {
        use smooth_core::progress::Kind;
        let several = name.ends_with("-several");
        let kind = if name.ends_with("-paused") {
            Kind::Paused
        } else if name.ends_with("-failed") {
            Kind::Failed
        } else {
            Kind::Running
        };
        let part = (!name.ends_with("-unknown")).then_some(0.42);
        let one = (!several).then(|| "Vacances 2026.zip".into());
        // Any other part of the way: `arrivals-coming-15`.
        let part = name.rsplit('-').next().and_then(|n| n.parse::<f32>().ok()).map(|n| n / 100.0).or(part);
        let far = smooth_core::coming::Far { name: one, files: if several { 3 } else { 1 }, kind, part, bytes: Some(48_000_000) };
        let mut way = crate::arrivals::Way::new(1, far, true);
        way.glide.tell(now, part.unwrap_or(0.0));
        way.said = way.glide.percent(now);
        st.arrivals.way = Some(way);
    }
    // As much in the bar as most have.
    st.cfg.bar.order = vec![Island::Apps, Island::Music, Island::System, Island::Status];
}
/// The end of the bar with the parcel of downloads in it, and the list over it if that is open.
fn corner(gfx: &Rc<Gfx>, st: &State, scale: f32) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = (640.0, 340.0);
    let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
    let (pw, ph) = ((w * scale) as u32, (h * scale) as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None => p.fill_gradient(p.area(), 0.0, &[(0.0, rgb(0x3a4a7a)), (1.0, rgb(0xb0688c))], true),
        }
        let all = layout::islands(st, &gfx.shared, &mut ctx, None);
        let end = all.iter().map(|a| a.1.right()).fold(0.0, f32::max);
        let by = (w - 90.0 - end, h - ctx.h);
        let dock = layout::dock(st, ctx, &all);
        if let Some((r, q)) = dock {
            let r = r.offset(by.0, by.1);
            glass(p, st, r, q);
            p.fill(r, q, st.pal.solid);
            p.stroke(r, q, 1.0, st.pal.rim);
        }
        for (i, r) in &all {
            let (r, what) = (r.offset(by.0, by.1), What::Island(*i));
            if dock.is_none() && !ctx.in_run(*i) {
                glass(p, st, r, views::radius(&st.pal, &what, r.h));
            }
            if ctx.line(*i) {
                p.fill(views::bar::line(r.h).offset(r.x, r.y), 0.0, st.pal.line);
            }
            view(p, st, ctx, &what, r);
        }
        let take = st.tip == Some(smooth_core::tips::Tip::Take);
        let Some((_, parcel)) = all.iter().find(|a| a.0 == Island::Parcel).filter(|_| st.arrivals.open || take) else { return };
        // The end of the bar grows. What moves it there is not here, but what it is in the end.
        let ids = if take { vec![0] } else { st.arrivals.above() };
        let base = dock.map_or(*parcel, |d| d.0);
        let (_, seen) = smooth_core::arrivals::lines(ids.len(), base.y);
        let s = smooth_core::arrivals::sheet(base, *parcel, seen, false);
        let r = s.at.offset(by.0, by.1);
        let q = dock.map_or(views::radius(&st.pal, &What::Island(Island::Parcel), parcel.h), |d| d.1);
        p.fill(r, q, st.pal.solid);
        p.stroke(r, q, 1.0, st.pal.rim);
        view(p, st, ctx, &What::Island(Island::Parcel), parcel.offset(by.0, by.1));
        for (i, id) in ids.into_iter().enumerate() {
            view(p, st, ctx, &What::Arrival(id), smooth_core::arrivals::line(i, base.y, s.lines, 0.0, false).offset(by.0, by.1));
        }
    })?;
    Ok((pw, ph, px))
}

/// In this theme, on the side that was asked for.
pub fn dress(st: &mut State, theme: Option<&str>, dark: bool) {
    let Some(id) = theme else { return };
    let look = &mut st.cfg.look;
    look.wear(id);
    look.theme = if dark { Theme::Dark } else { Theme::Light };
    st.pal = st.colours(&st.cfg.look);
}

/// A made-up day, so that every view has something to show.
pub fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    cfg.bar.order = vec![Island::Wallpaper, Island::Github, Island::Cpu, Island::Memory, Island::System, Island::Status, Island::Music, Island::Apps, Island::Ai, Island::Disk];
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook { dark, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 });
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.place = (48.86, 2.35);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    let strip = wall.and_then(|f| os::wallpaper::strip(&os::wallpaper::Picture::File(f.into()), 1080, 264));
    st.scene = strip.and_then(|p| Some(Scene { ends: smooth_core::cover::ends(&p.bgra, p.w as usize, p.h as usize)?, map: Bitmap::new(p.w, p.h, p.bgra), monitor: 1, sharp: true, own: None }));
    // As in the program: butter, unless another one is asked for.
    st.pal = Palette::new(dark, accent.unwrap_or(smooth_core::color::BUTTER), st.cfg.look.tint);
    let fr = smooth_core::i18n::language_code() == "fr";
    let say = |f: &'static str, e: &'static str| if fr { f } else { e };
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", say("Explorateur", "Explorer"), ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", say("Bloc-notes", "Notepad"), ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", say("Calculatrice", "Calculator"), ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", say("Paramètres", "Settings"), ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win {
                hwnd: *w,
                title: title.into(),
                aumid: t.id.clone(),
                exe: String::new(),
                pid: 1,
                minimized: w % 4 == 3,
                monitor: 1,
                size: if w % 3 == 0 { (900.0, 1000.0) } else { (1600.0, 960.0) },
            });
        }
    }
    st.active = 21;
    st.attention.insert(61);
    // A red dot, the plainest badge there is.
    let round = (0..1024i32).flat_map(|i| if (i % 32 * 2 - 31).pow(2) + (i / 32 * 2 - 31).pow(2) < 900 { [60, 60, 230, 255] } else { [0; 4] }).collect();
    st.badges.insert(61, Bitmap::new(32, 32, round));
    st.switch = st.wins.iter().map(|w| w.hwnd).collect();
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        key: 1,
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        album: "Harbour".into(),
        cover: Some(cover),
        square: None,
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        rate: 1.0,
        can_next: true,
        can_prev: true,
        can_seek: true,
        repeat: Some(os::media::Repeat::All),
        shuffle: None,
        live: false,
        chosen: false,
        others: vec![],
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true, on: vec![] };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", "Headphones", true), dev("b", "Desk speakers", false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
        input: "m".into(),
        inputs: vec![dev("m", "Microphone (USB Audio Device)", false), dev("n", "Headset (WH-1000XM4)", true)],
    };
    let wifi = |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, auto: known.then_some(true), ..Default::default() };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        scanning: false,
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        refused: None,
    };
    st.wifi_ask = Some("Library".into());
    st.devices = vec![demo_device("Headphones", os::devices::Kind::Headset, true, Some(80)), demo_device("Keyboard", os::devices::Kind::Keyboard, false, None)];
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy };
    st.stats = os::stats::Stats { cpu: 0.41, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.memory = (0..60).map(|i| 0.7 + 0.1 * (i as f32 * 0.12).sin() + if i > 40 { 0.06 } else { 0.0 }).collect();
    st.disk = (0..60).map(|i| if i % 17 < 4 { 0.6 } else { 0.06 + 0.05 * (i as f32 * 0.9).sin().abs() }).collect();
    st.top.list = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| Program { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20, ids: vec![Default::default()], ..Default::default() })
        .map(|program| Row { program, ..Default::default() })
        .collect();
    st.top.list[0].program.no = Some(Why::Windows);
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
        launch: None,
        tray: None,
    };
    st.notes = vec![
        note(1, say("Mails", "Mail"), "MSEdge", "Olek Kowal", say("C’est toujours bon pour demain ? J’apporte les tirages.", "Are we still on for tomorrow? I can bring the prints."), 240),
        note(
            2,
            say("Calendrier", "Calendar"),
            "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
            say("Revue de conception", "Design review"),
            say("Dans 15 minutes, dans la petite salle", "Starts in 15 minutes in the small room"),
            3000,
        ),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, by_itself: false, until: Instant::now() + Duration::from_secs(60), mail: false, way: None });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text(say("Rendez-vous à l’entrée nord, 13:00", "Meet at the north entrance, 13:00").into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [(say("Envoyer la facture", "Send the invoice"), false), (say("Arroser les plantes", "Water the plants"), false), (say("Réserver le train", "Book train tickets"), true)]
        .iter()
        .map(|t| Todo { text: t.0.into(), done: t.1, day, ..Default::default() })
        .collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event {
        title: t.into(),
        place: place.into(),
        start: day.add(d).at(m),
        end: day.add(d).at(m + len),
        link: None,
        all_day: false,
        feed: 0,
        unknown_zone: None,
    };
    st.events = vec![
        ev(say("Revue de conception", "Design review"), say("Petite salle", "Small room"), 0, 990, 45),
        ev(say("Dîner avec Ola", "Dinner with Ola"), "", 0, 1140, 90),
        ev(say("Dentiste", "Dentist"), "", 2, 600, 30),
        ev(say("Jour de sortie", "Release day"), "", 4, 540, 60),
    ];
    st.own = vec![OwnEvent { title: say("Appeler la banque", "Call the bank").into(), start: day.at(17 * 60 + 30), ..Default::default() }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, ..Default::default() };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), claude: true, read: true, ..Default::default() };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    st.can = os::session::Can { sleep: true, hibernate: true, ..Default::default() };
    crate::keyboard::sample(&mut st, &["fr", "bepo", "en", "ja"], 0);
    st
}

pub fn demo_device(name: &str, kind: os::devices::Kind, connected: bool, percent: Option<u8>) -> os::devices::Device {
    let battery = percent.map(os::devices::Level::Percent);
    os::devices::Device { id: name.into(), name: name.into(), kind, bluetooth: true, connected, battery, ..Default::default() }
}
/// The messy sort of desk: long names, something nearly empty, something away, and things on their own receivers.
pub fn demo_batteries() -> Vec<os::devices::Device> {
    use os::devices::{Device, Kind, Level, Rough};
    let other = |d: Device| Device { bluetooth: false, ..d };
    vec![
        demo_device("Logitech MX Master 3S for Business (Graphite)", Kind::Mouse, true, Some(3)),
        demo_device("WH-1000XM5 de Camille", Kind::Headset, true, Some(70)),
        other(demo_device("G502 X LIGHTSPEED", Kind::Mouse, true, Some(60))),
        // Switched off: only remembered.
        other(demo_device("Arctis Nova 7", Kind::Headset, false, Some(45))),
        Device { id: "xinput:0".into(), name: String::new(), battery: Some(Level::Rough(Rough::Medium)), ..other(demo_device("", Kind::Gamepad, true, None)) },
    ]
}

/// Headphones that can be connected and let go, a controller that can only be let go, and what comes by itself.
pub fn demo_paired() -> Vec<os::devices::Device> {
    use os::devices::{Device, Kind};
    use smooth_core::links::Way;
    let way = |way, d: Device| Device { way, ..d };
    vec![
        way(Way::Sound, demo_device("Casque WH-1000XM5 de Camille (bureau du fond)", Kind::Headset, true, Some(70))),
        way(Way::Cut, demo_device("DualSense Wireless Controller", Kind::Gamepad, true, Some(100))),
        demo_device("Logitech MX Master 3S for Business (Graphite)", Kind::Mouse, true, Some(3)),
        way(Way::Sound, demo_device("Enceinte de la cuisine", Kind::Speaker, false, None)),
        way(Way::Cut, demo_device("Manette Xbox de Théo", Kind::Gamepad, false, None)),
        demo_device("Pixel 9", Kind::Phone, false, None),
    ]
}
/// VPNs with names as companies give them, one of them on, and a connection that three others share.
pub fn demo_links() -> smooth_core::links::Links {
    use smooth_core::links::*;
    let vpn = |name: &str, phase| Vpn { name: name.into(), phase, trouble: None };
    Links {
        vpns: vec![vpn("Bureau", Phase::On), vpn("Société Dupont & Associés, accès des collaborateurs à distance", Phase::Off), vpn("Maison", Phase::Off)],
        share: Some(Share { phase: Phase::On, name: "PC-DE-CAMILLE-ATELIER 6452".into(), guests: 3, trouble: None }),
        air: Some(Air::default()),
    }
}
/// The same with everything that can go wrong.
fn link_trouble(st: &mut State) {
    use smooth_core::links::*;
    let all = [Trouble::Ask, Trouble::NoAnswer, Trouble::Offline];
    st.links.vpns.iter_mut().zip(all).for_each(|(v, t)| (v.phase, v.trouble) = (Phase::Off, Some(t)));
    st.links.share.iter_mut().for_each(|s| (s.phase, s.trouble) = (Phase::Off, Some(Refusal::WifiOff)));
    st.links.air.iter_mut().for_each(|a| a.refused = true);
    st.devices.iter_mut().filter(|d| d.way != Way::None).for_each(|d| d.failed = Some(!d.connected));
}

#[cfg(test)]
mod odd;
mod shop;
pub mod sorted;
#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::spotify::Ask;
    #[test]
    fn a_song_leads_to_its_album_and_artists() {
        use crate::views::spotify::choices;
        use smooth_core::spotify::{Kind as Sort, Thing};
        let acts = |st: &State, t: &Thing| choices(st, t).into_iter().flatten().map(|c| c.2).collect::<Vec<_>>();
        let opens = |all: &[Act], k: Sort| all.iter().filter(|a| matches!(a, Act::Walk(Walk::Open(c)) if c.kind == k)).count();
        let mut st = demo(true, None, None);
        let Some(What::Menu(Menu::Music(song))) = spotify(&mut st, "spotify-menu") else { panic!() };
        let all = acts(&st, &song);
        assert!(matches!(all[0], Act::Song(Ask::Enqueue(_))) && matches!(all.last(), Some(Act::SongShow(_))));
        assert_eq!((opens(&all, Sort::Album), opens(&all, Sort::Artist)), (1, 3));
        // On the page of an album there is no way to where one is.
        let mut st = demo(true, None, None);
        spotify(&mut st, "spotify-album-saved").unwrap();
        let card = st.music.browse.page().unwrap().card.clone();
        let all = acts(&st, &Thing::Card(card));
        assert!(matches!(&all[1], Act::Song(Ask::Like(u, false)) if u.starts_with("spotify:album:")));
        assert_eq!((opens(&all, Sort::Compilation), opens(&all, Sort::Artist)), (0, 1));
    }
    /// One ground for all of the bar: whatever lights up there is the same tile, inside its widget and away from the next one.
    #[test]
    fn every_ground_in_the_bar_is_the_same_tile() {
        use smooth_core::config::{BarStyle, Edge, Width};
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let mut count = 0;
        for size in Width::ALL {
            for (style, edge) in [(BarStyle::Dock, Edge::Bottom), (BarStyle::Dock, Edge::Top), (BarStyle::Islands, Edge::Bottom)] {
                for (joined, now) in [(false, "rest"), (true, "rest"), (true, "timer-code-count"), (false, "message-shot-count"), (true, "volume-event")] {
                    let mut st = demo(true, None, None);
                    pick(&mut st, &format!("dock-{now}")).unwrap();
                    (st.cfg.bar.style, st.cfg.bar.edge) = (style, edge);
                    for i in Island::ALL {
                        st.cfg.bar.add(*i);
                        st.cfg.bar.resize(*i, *size);
                    }
                    if joined {
                        for p in [[Island::Start, Island::Status], [Island::Memory, Island::Cpu], [Island::Ai, Island::System]] {
                            st.cfg.bar.join(p[1], p[0], true);
                        }
                    }
                    st.cfg.repair();
                    let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 3840.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
                    let row = layout::islands(&st, &gfx.shared, &mut ctx, None);
                    let dock = st.cfg.bar.dock();
                    let mut all: Vec<(Rect, String)> = vec![];
                    for (i, a) in &row {
                        let mut out = Out::default();
                        gfx.rehearse(a.w, a.h, 1.0, rect(0.0, 0.0, a.w, a.h), |p| {
                            let mut ui = Ui::new(p, &st, ctx);
                            views::draw(&mut ui, &What::Island(*i));
                            out = ui.done();
                        })
                        .unwrap();
                        for (n, (s, (r, q))) in out.spots.iter().enumerate().filter_map(|(n, s)| Some((n, (s, s.lit()?)))) {
                            if let Some(of) = out.reveals.iter().find(|r| r.at == n).map(|r| out.spots[r.of].r) {
                                // A button that shows only under the pointer lies in the tile it belongs to, 3 from its edge.
                                let within = r.x >= of.x + 3.0 && r.right() <= of.right() - 3.0 && r.y == of.y + 3.0 && r.bottom() == of.bottom() - 3.0;
                                assert!(within, "{} at {r:?} in {of:?}", s.label);
                                continue;
                            }
                            let what = format!("{} in {i:?}, {size:?} {style:?} {joined} {now}: {r:?} of {a:?}, corners {q}", s.label);
                            if *i == Island::Music {
                                // Its buttons are signs. Nothing else lights up in it.
                                assert!(matches!(s.act, Act::Media(_)), "{what}");
                                continue;
                            }
                            count += 1;
                            assert!((r.cy() - a.h / 2.0).abs() <= 1.0, "{what}");
                            if dock || !matches!(i, Island::Apps | Island::Start | Island::Tray) {
                                assert_eq!((r.h, q), (34.0, if dock { 10.0 } else { 17.0 }), "{what}");
                            }
                            assert!(r.x >= 3.0 && r.right() <= a.w - 3.0, "{what}");
                            all.push((r.offset(a.x, a.y), what));
                        }
                    }
                    for p in all.windows(2) {
                        assert!(p[1].0.x - p[0].0.right() >= 2.0, "{}\n{}", p[0].1, p[1].1);
                    }
                    if let Some((d, round)) = layout::dock(&st, ctx, &row) {
                        // At both ends it is as far from the end as from above and below.
                        for (r, gap) in [(all[0].0, all[0].0.x - d.x), (all[all.len() - 1].0, d.right() - all[all.len() - 1].0.right())] {
                            assert!(gap >= 4.0 && (r.y - d.y, d.bottom() - r.bottom()) == (4.0, 4.0), "{gap} {r:?} {d:?}");
                            assert_eq!(round - 4.0, 10.0);
                        }
                    }
                }
            }
        }
        assert!(count > 600, "{count}");
    }
    /// One of nearly every kind of page.
    #[rustfmt::skip]
    const PAGES: [&str; 53] = [
        "controls-tiles-links-wifi", "controls-tiles-links-trouble-vpn", "controls-tiles-links-hotspot", "controls-tiles-paired-bluetooth",
        "start", "search", "home", "month", "quick", "wifi", "sound", "controls-tiles-networks-wifi", "controls-gauges",
        "controls-gauges-desk-many-sound", "controls-meters", "controls-meters-sound", "controls-ruler", "controls-ruler-devices-bluetooth",
        "controls-big", "controls-big-desk-power", "trumpet-sound", "trumpet-panel", "trumpet-panel-outputs-route-many",
        "trumpet-panel-back-first-taken", "trumpet-panel-fifteen-quiet", "trumpet-panel-long-same-outputs", "trumpet-panel-one",
        "trumpet-panel-ask", "trumpet-panel-presets", "trumpet-panel-away-silent", "trumpet-mixer", "trumpet-output", "clips", "player",
        "spotify-queue", "spotify-playlists", "spotify-search-albums", "closing", "widget-ai", "widget-disk", "windows-three", "update",
        "settings-look", "settings-bar", "settings-install", "settings-bar-main", "settings-bar-own", "connect-3", "chat-first", "chat-long-list",
        "chat-choosing", "chat-limit", "chat-settings",
    ];
    /// Where nothing is painted there is no piece while a page changes (`flow::plan`). So nothing reaches beyond its part unless
    /// what it lies on is painted as well.
    #[test]
    fn nothing_is_painted_where_a_page_says_so() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        for (n, name) in PAGES.into_iter().chain(["settings-ai", "showcase", "spaces"]).enumerate() {
            let mut st = demo(true, None, None);
            let what = pick(&mut st, name).unwrap().remove(0);
            let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
            let k = [1.0, 1.25, 1.5][n % 3];
            let look = |w: f32, h: f32, body: bool| {
                let mut out = Out::default();
                let mut draw = |p: &mut Painter| {
                    let mut ui = Ui::staged(p, &st, ctx);
                    if body {
                        views::body(&mut ui, &what)
                    } else {
                        views::draw(&mut ui, &what)
                    }
                    out = ui.done();
                };
                let (pw, ph) = ((w * k).ceil() as u32, (h * k).ceil() as u32);
                let px = gfx.offscreen(pw, ph, k, &mut draw).unwrap();
                gfx.rehearse(w, h, k, rect(0.0, 0.0, w, h), draw).unwrap();
                let inked: Vec<Rect> = out.parts.iter().filter(|p| p.ink != 0 || p.unsure).map(|p| crate::flow::whole(p.r, k)).collect();
                let blank = smooth_core::flow::around(rect(0.0, 0.0, pw as f32, ph as f32), &inked);
                for r in blank {
                    for (x, y) in (r.y as u32..r.bottom() as u32).flat_map(|y| (r.x as u32..r.right() as u32).map(move |x| (x, y))) {
                        let a = px[((y * pw + x) * 4 + 3) as usize];
                        // An edge between two pixels may be off by a hair, which nobody sees.
                        assert!(a <= 32, "{name}, {}, at {k}: {a} at {x} {y}", if body { "the list" } else { "the page" });
                    }
                }
                out.body
            };
            let (w, h) = views::size(&st, &gfx.shared, ctx, &what);
            if let Some((a, h)) = look(w, h, false) {
                look(a.w, h, true);
            }
        }
    }
    /// A radius beyond half of a place makes a disc of it, whatever was meant: a number that is no radius at all once did.
    #[test]
    fn what_is_lit_under_the_pointer_is_no_blob() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let mut n = 0;
        for name in PAGES {
            let mut st = demo(true, None, None);
            let what = pick(&mut st, name).unwrap().remove(0);
            let ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
            let mut look = |w: f32, h: f32, body: bool| {
                let mut out = Out::default();
                gfx.rehearse(w, h, 1.0, rect(0.0, 0.0, w, h), |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    if body {
                        views::body(&mut ui, &what)
                    } else {
                        views::draw(&mut ui, &what)
                    }
                    out = ui.done();
                })
                .unwrap();
                for (s, (r, q)) in out.spots.iter().filter_map(|s| Some((s, s.lit()?))) {
                    n += 1;
                    // Whoever hears the conversation instead of seeing it hears what every button is.
                    assert!(!name.starts_with("chat") || !s.label.is_empty(), "{name}: something without a name at {r:?}");
                    let least = r.w.min(r.h);
                    assert!(q <= least / 2.0 + 2.0, "{name}: {} is {}x{} with corners of {q}", s.label, r.w, r.h);
                    // A tile, that is something larger than a button, has corners and no round ends.
                    assert!(least < 40.0 || q <= CARD + 4.0, "{name}: {} has corners of {q}", s.label);
                    assert!(r.x >= s.r.x && r.y >= s.r.y && r.right() <= s.r.right() && r.bottom() <= s.r.bottom(), "{name}: {} is lit beyond its place", s.label);
                }
                out.body
            };
            let (w, h) = views::size(&st, &gfx.shared, ctx, &what);
            if let Some((a, h)) = look(w, h, false) {
                look(a.w, h, true);
            }
        }
        assert!(n > 200, "{n}");
        // In the bar: nothing behind an app that is only pointed at, and what is lit keeps away from the edge.
        for name in ["dock", "widgets-apps-memory-cpu-islands"] {
            let mut st = demo(true, None, None);
            pick(&mut st, name).unwrap();
            for size in [16.0, 22.0, 32.0] {
                st.cfg.bar.icon_size = size;
                let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
                for (i, a) in layout::islands(&st, &gfx.shared, &mut ctx, None) {
                    if !matches!(i, Island::Apps | Island::Memory | Island::Cpu) {
                        continue;
                    }
                    let mut out = Out::default();
                    gfx.rehearse(a.w, a.h, 1.0, rect(0.0, 0.0, a.w, a.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &What::Island(i));
                        out = ui.done();
                    })
                    .unwrap();
                    for s in &out.spots {
                        let (r, q) = s.lit().unwrap();
                        assert!(!s.pic.is_some() || s.bare, "{}", s.label);
                        // In an island the corners are those of its round ends.
                        if st.cfg.bar.dock() || i == Island::Apps {
                            assert!(r.y >= 1.0 && r.bottom() <= a.h - 1.0 && r.x >= 1.0 && r.right() <= a.w - 1.0, "{name} {size}: {} {r:?} in {a:?}", s.label);
                            assert!(q <= CARD && q < r.w.min(r.h) * 0.4, "{name} {size}: {} {r:?} {q}", s.label);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_cover_in_the_bar_leads_to_its_song() {
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        // What can be clicked in the wide music widget.
        let spots = |name: &str, going: bool| {
            let mut st = demo(true, None, None);
            widgets(&mut st, name).unwrap();
            st.music.going = going.then(|| st.up_next[1].as_ref().unwrap().uri.clone());
            let mut ctx = Ctx { docked: false, apps: 10, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
            // The controls keep the size the widget had before.
            for i in [Island::Music, Island::Status] {
                ctx.widths[i as usize] = st.cfg.width(i);
            }
            let r = layout::islands(&st, &gfx.shared, &mut ctx, None).iter().find(|i| i.0 == Island::Music).unwrap().1;
            let mut out = Out::default();
            gfx.offscreen(r.w as u32, r.h as u32, 1.0, |p| out = view(p, &st, ctx, &What::Island(Island::Music), rect(0.0, 0.0, r.w, r.h))).unwrap();
            out.spots
        };
        let covers = |all: &[Spot]| all.iter().filter(|s| matches!(s.act, Act::Song(_))).cloned().collect::<Vec<_>>();
        for name in
            ["widgets-music.wide-next", "widgets-music.wide-next-hover", "widgets-music.wide-pins.3", "widgets-music.wide-pins.1", "widgets-music.wide-pins.3-hover", "widgets-music.wide-next-islands"]
        {
            let all = spots(name, false);
            let c = covers(&all);
            let lists = name.contains("pins");
            assert_eq!(c.len(), if name.contains("pins.1") { 1 } else { 3 }, "{name}");
            for (n, s) in c.iter().enumerate() {
                assert!(s.glow.is_none() && !s.off && s.zone == Zone::Offers, "nothing on a cover");
                let uri = match &s.act {
                    Act::Song(Ask::Jump(u, at)) if !lists && *at == n => u,
                    Act::Song(Ask::Play { context, from: None }) if lists => context,
                    _ => panic!("{name}"),
                };
                assert!(matches!(&s.alt, Act::Open(What::Menu(Menu::Offer(u, _))) if u == uri));
            }
            // Every point of the widget: which zone it is in decides what can happen there.
            let left = all[0].r;
            assert_eq!((left.x, left.y, all[0].origin.is_some()), (0.0, 0.0, true));
            let end = all.iter().map(|s| s.r.right()).fold(0.0, f32::max);
            let mut opens = 0;
            for x in 0..end as i32 {
                for y in 0..left.h as i32 {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    let s = all.iter().rfind(|s| s.r.contains(x, y)).unwrap();
                    let panel = matches!(s.act, Act::Toggle(What::Player));
                    if x < left.right() {
                        opens += panel as u32;
                        assert!(s.zone == Zone::Playing && !matches!(s.act, Act::Song(_)), "{name}: {x} {y} starts something else");
                    } else {
                        assert!(s.zone == Zone::Offers && !panel && matches!(s.act, Act::Song(_) | Act::None), "{name}: {x} {y} opens the panel");
                    }
                }
            }
            // Nothing in it has a ground that lights up. With the buttons out they are there for a screen reader too.
            assert!(all.iter().all(|s| s.glow.is_none()), "{name}: a ground");
            let keys: Vec<_> = all.iter().filter(|s| matches!(s.act, Act::Media(_))).collect();
            assert_eq!(keys.len(), if name.contains("hover") { 3 } else { 0 }, "{name}");
            assert!(keys.iter().all(|s| s.zone == Zone::Playing && !s.label.is_empty() && s.pic.is_some()));
            // With the buttons out a good part of the left still leads to the panel.
            let share = opens as f32 / (left.w * left.h);
            assert!(if name.contains("hover") { share > 0.3 } else { share == 1.0 }, "{name}: {share}");
        }
        // One is on its way, and so nothing else can be chosen.
        let c = covers(&spots("widgets-music.wide-next-going", true));
        assert!(c.len() == 3 && c.iter().all(|s| s.off));
        // In the hand of whoever arranges the widgets nothing plays, and nothing opens.
        for name in ["widgets-music.wide-next-arrange", "widgets-music.wide-pins.3-arrange"] {
            assert!(spots(name, false).iter().all(|s| !matches!(s.act, Act::Song(_) | Act::Toggle(_) | Act::Media(_))), "{name}");
        }
    }
}
