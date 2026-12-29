// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The tools of Windows in the search of Start: Device Manager, the console, the old pages of the Control Panel. By the name in
//! the language in use, in English, by what else people call them, and by their file. Only those this computer has.
use crate::state::{Act, Hit, IconRef, State};
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::search::{Name, Query, SURE};
use smooth_platform::apps::App;
use smooth_platform::util;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};

pub struct Tool {
    pub name: &'static str,
    called: &'static str,
    /// Its file in the folder of Windows. It has to be there, and it has the icon.
    file: &'static str,
    /// What is really run, where that is not the file itself: the program or place, and what it is told.
    run: Option<(&'static str, &'static str)>,
    /// As an administrator it can do more, and does not ask for that by itself.
    admin: bool,
    /// Home has some of the files, but the tools in them only say that they are not meant for it.
    pro: bool,
}
const fn t(name: &'static str, file: &'static str, called: &'static str) -> Tool {
    Tool { name, called, file, run: None, admin: false, pro: false }
}
impl Tool {
    const fn runs(self, program: &'static str, args: &'static str) -> Tool {
        Tool { run: Some((program, args)), ..self }
    }
    const fn admin(self) -> Tool {
        Tool { admin: true, ..self }
    }
    const fn pro(self) -> Tool {
        Tool { pro: true, ..self }
    }
}
const RUNDLL: &str = "rundll32.exe";
const CONTROL: &str = "control.exe";
/// No more than 64, see `There`.
pub static TOOLS: [Tool; 45] = [
    t("Device Manager", "devmgmt.msc", "drivers;pilotes;hardware;matériel;périphériques;treiber;controladores;drivery;sterowniki;драйверы;驱动"),
    t("Disk Management", "diskmgmt.msc", "partition;partitions;volumes;drive letter;lettre de lecteur;formater;gestionnaire de disques"),
    t("Services", "services.msc", ""),
    t("Event Viewer", "eventvwr.msc", "logs;event log;journaux;journal des événements;observateur d'évènements"),
    t("Task Scheduler", "taskschd.msc", "scheduled tasks;cron;tâches planifiées"),
    t("Registry Editor", "regedit.exe", "registry;registre;base de registre;regedt32"),
    t("Computer Management", "compmgmt.msc", "gestion ordinateur"),
    t("Control Panel", "control.exe", "ancien panneau;classic settings"),
    t("System Information", "msinfo32.exe", "specs;bios;motherboard;carte mère;configuration du pc"),
    t("Resource Monitor", "resmon.exe", ""),
    t("Performance Monitor", "perfmon.msc", "perfmon.exe;compteurs"),
    t("Reliability Monitor", "perfmon.exe", "crash history;historique de fiabilité;plantages").runs("perfmon.exe", "/rel"),
    t("Environment variables", "sysdm.cpl", "env;path;variables d'environnement").runs(RUNDLL, "sysdm.cpl,EditEnvironmentVariables").admin(),
    t("Windows features", "OptionalFeatures.exe", "turn windows features on or off;activer ou désactiver des fonctionnalités;hyper-v;wsl;net framework"),
    t("BitLocker", "BitLockerWizard.exe", "encryption;chiffrement;verschlüsselung;cifrado;crittografia;szyfrowanie;criptografia;шифрование;加密;manage-bde")
        .runs(CONTROL, "/name Microsoft.BitLockerDriveEncryption")
        .pro(),
    t("Windows Firewall", "Firewall.cpl", "pare-feu;allow an app;ports").runs(CONTROL, "/name Microsoft.WindowsFirewall"),
    t("Advanced firewall", "WF.msc", "firewall rules;règles de pare-feu;ports;inbound;entrant"),
    t("Network connections", "ncpa.cpl", "network adapters;cartes réseau;adapter settings;ipv4;dns"),
    t("Power options", "powercfg.cpl", "power plan;mode de gestion de l'alimentation;performances élevées;lid;capot"),
    t("Command Prompt", "cmd.exe", "console;dos;command line;ligne de commande").admin(),
    t("PowerShell", "powershell.exe", "console;shell").admin(),
    t("Terminal", TERMINAL, "wt;wt.exe;console;shell").admin(),
    t("Run", "", "win+r;run dialog;boîte de dialogue exécuter").runs("shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}", ""),
    t("Recycle Bin", "", "trash;bin;poubelle").runs("shell:RecycleBinFolder", ""),
    t("System Configuration", "msconfig.exe", "boot;safe mode;mode sans échec;démarrage"),
    t("System properties", "sysdm.cpl", "computer name;nom de l'ordinateur;advanced system settings;paramètres système avancés;domain;domaine;virtual memory;mémoire virtuelle"),
    t("Group Policy Editor", "gpedit.msc", "gpo;group policy;stratégies de groupe").pro(),
    t("Local Security Policy", "secpol.msc", "").pro(),
    t("Local Users and Groups", "lusrmgr.msc", "users;utilisateurs").pro(),
    t("Certificates", "certmgr.msc", "certificate manager;gestionnaire de certificats"),
    t("Shared folders", "fsmgmt.msc", "shares;partages"),
    t("Print Management", "printmanagement.msc", "print server;serveur d'impression").pro(),
    t("Hyper-V Manager", "virtmgmt.msc", "virtual machines;machines virtuelles").pro(),
    t("Disk Cleanup", "cleanmgr.exe", "free up space;libérer de l'espace;fichiers temporaires;temporary files").admin(),
    t("Optimise drives", "dfrgui.exe", "defrag;defragment;défragmenter;trim"),
    t("System Restore", "rstrui.exe", "restore point;point de restauration"),
    t("Mouse properties", "main.cpl", "pointer speed;vitesse du pointeur;pointer precision;précision du pointeur"),
    t("Sound devices", "mmsys.cpl", "recording devices;playback devices;périphériques de lecture;périphériques d'enregistrement;sound control panel"),
    t("Programs and features", "appwiz.cpl", "uninstall;désinstaller un programme;add or remove programs;ajout suppression de programmes"),
    t("Internet options", "inetcpl.cpl", "internet explorer"),
    t("Remote Desktop Connection", "mstsc.exe", "rdp"),
    t("DirectX Diagnostic Tool", "dxdiag.exe", "graphics card;carte graphique"),
    t("Memory Diagnostic", "MdSched.exe", "ram test;test mémoire;barrettes"),
    t("Colour calibration", "dccw.exe", "color calibration;gamma;étalonner"),
    t("Startup folder", "", "autostart;lancement automatique").runs("shell:startup", ""),
];
/// It lies with the apps from the Store, where nobody else can see its file.
const TERMINAL: &str = "wt.exe";

/// Which of them this computer has, one bit each.
pub type There = Arc<AtomicU64>;

fn folder() -> &'static PathBuf {
    static AT: OnceLock<PathBuf> = OnceLock::new();
    AT.get_or_init(|| util::of_windows("explorer.exe").and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_else(|| r"C:\Windows".into()))
}
fn path(file: &str) -> Option<PathBuf> {
    if file.ends_with(".exe") {
        return util::of_windows(file);
    }
    Some(folder().join("System32").join(file)).filter(|p| p.is_file())
}
fn home() -> bool {
    static HOME: OnceLock<bool> = OnceLock::new();
    // “Core”, and its siblings for one country or one language.
    *HOME.get_or_init(|| util::edition().starts_with("Core"))
}
/// See again which there are: some come and go with the features of Windows. Reads the disk, a few dozen times.
pub fn look(there: &There) {
    let has = |t: &Tool| !(t.pro && home()) && (t.file.is_empty() || t.file != TERMINAL && path(t.file).is_some());
    there.store(TOOLS.iter().enumerate().filter(|(_, t)| has(t)).fold(0, |m, (i, _)| m | 1 << i), Relaxed);
}
pub fn start(tool: usize, admin: bool) -> bool {
    let Some(t) = TOOLS.get(tool) else { return false };
    let whole = || path(t.file).map(|p| p.to_string_lossy().into_owned());
    match t.run {
        Some((program, args)) => util::run(program, args, admin),
        // Windows has no “open” for these, only a word of its own.
        None if t.file.ends_with(".cpl") => util::run(CONTROL, t.file, admin),
        None => whole().is_some_and(|p| util::run(&p, "", admin)),
    }
}

/// Windows lists some of them among the apps, under its own name for them. Then they are found as that, and only once.
fn same(t: &Tool, a: &App) -> bool {
    match t.name {
        "Terminal" => return a.id.starts_with("Microsoft.WindowsTerminal_"),
        "Control Panel" if a.id == "Microsoft.Windows.ControlPanel" => return true,
        "Run" if a.id == "Microsoft.Windows.Shell.RunDialog" => return true,
        "Remote Desktop Connection" if a.id == "Microsoft.Windows.RemoteDesktop" => return true,
        _ => {}
    }
    // Windows writes the name of its own folder sometimes so and sometimes so.
    let own = || {
        let target = a.target.to_lowercase();
        target.starts_with(&folder().to_string_lossy().to_lowercase()) && !target.contains("syswow64")
    };
    let file = || std::path::Path::new(&a.target).file_name().is_some_and(|f| f.eq_ignore_ascii_case(t.file));
    // What is run in another way is something else than its file.
    t.run.is_none() && !t.file.is_empty() && !a.shared && own() && file() || a.name.to_lowercase() == tr(t.name).to_lowercase() && (a.target.is_empty() || own())
}

/// A tool that fits what is typed.
pub enum Found<'a> {
    /// It is this app.
    App(&'a App, i32),
    Tool(Box<Hit>),
}
/// `named` compares with a name that is kept ready. `lift`: how often somebody has chosen it for this.
pub fn find<'a>(st: &'a State, q: &Query, typed: &str, mut named: impl FnMut(&'static str) -> Option<i32>, lift: impl Fn(&str) -> i32) -> Vec<Found<'a>> {
    /// So much less than an app that is as much alike: whoever types the beginning of any of its words gets the app first.
    const BEHIND: i32 = 100;
    let there = st.tools.load(Relaxed);
    let typed = typed.to_lowercase();
    let mut out = vec![];
    for (i, t) in TOOLS.iter().enumerate() {
        // The terminal is there if it is among the apps.
        if there >> i & 1 == 0 && t.file != TERMINAL {
            continue;
        }
        let by_name = named(tr(t.name)).max(named(t.name)).map(|s| s - BEHIND);
        let stem = t.file.split('.').next().unwrap_or("");
        let shares = t.run.is_some() && TOOLS.iter().any(|o| o.run.is_none() && o.file == t.file);
        let by_file = match () {
            _ if stem.is_empty() || shares => None,
            _ if t.file.eq_ignore_ascii_case(&typed) || stem.eq_ignore_ascii_case(&typed) => Some(980),
            _ => q.score(&Name::new(stem)).filter(|s| *s >= SURE).map(|s| s - 150),
        };
        let called = t.called.split(';').filter(|c| !c.is_empty()).filter_map(&mut named).filter(|s| *s >= SURE).max();
        let Some(score) = by_name.max(by_file).max(called.map(|s| s / 2 + 60)) else { continue };
        if let Some(a) = st.apps.iter().find(|a| same(t, a)) {
            out.push(Found::App(a, score));
            continue;
        }
        if t.file == TERMINAL {
            continue;
        }
        let icon = match t.name {
            "Run" => IconRef::Glyph(g::EDIT),
            "Recycle Bin" => IconRef::Glyph(g::DELETE),
            "Startup folder" => IconRef::Glyph(g::FOLDER),
            "Environment variables" => IconRef::Glyph(g::CODE),
            _ => path(t.file).map_or(IconRef::Glyph(g::SETTINGS), |p| IconRef::App(p.to_string_lossy().into_owned())),
        };
        let sub = if t.run.is_some() { "" } else { t.file };
        let mut h = Hit { title: tr(t.name).into(), sub: sub.into(), icon, act: Act::Tool(i, false), kind: tr("Tool of Windows"), more: vec![], score: score + lift(key(i)) };
        if t.admin {
            h.more = vec![(g::SHIELD, tr("Run as administrator"), Act::Tool(i, true))];
        }
        out.push(Found::Tool(Box::new(h)));
    }
    out
}
/// The few that are at hand on the Start button, in groups: what is on this computer, a console, and the way to the rest.
pub fn at_hand(st: &State) -> [Vec<(char, String, Act)>; 3] {
    let tool = |name: &str, admin| Act::Tool(TOOLS.iter().position(|t| t.name == name).unwrap_or(usize::MAX), admin);
    let row = |glyph, name: &'static str| (glyph, tr(name).to_string(), tool(name, false));
    // Not every Windows 10 has the terminal.
    let (name, plain, admin) = match st.apps.iter().find(|a| a.id.starts_with("Microsoft.WindowsTerminal_")) {
        Some(a) => (tr("Terminal"), Act::Launch(a.id.clone()), Act::Admin(a.id.clone())),
        None => ("PowerShell", tool("PowerShell", false), tool("PowerShell", true)),
    };
    [
        vec![(g::APPS, tr("Installed apps").into(), Act::Url("ms-settings:appsfeatures".into())), row(g::MOUSE, "Device Manager"), row(g::DISK, "Disk Management"), row(g::INFO, "Event Viewer")],
        vec![(g::CODE, name.into(), plain), (g::SHIELD, tr("{} (administrator)").replace("{}", name), admin), (g::SPEED, tr("Task Manager").into(), Act::Url("taskmgr.exe".into()))],
        vec![(g::SETTINGS, tr("Windows settings").into(), Act::Url("ms-settings:".into())), row(g::EDIT, "Run")],
    ]
}
/// What it is remembered by.
pub fn key(i: usize) -> &'static str {
    TOOLS[i].name
}

/// Those that are said in every language. PowerShell is called that everywhere.
#[cfg(test)]
pub fn names() -> impl Iterator<Item = String> {
    TOOLS.iter().map(|t| t.name.to_string()).filter(|n| n != "PowerShell")
}

/// More pages of the settings of Windows, as in `search::PAGES`.
pub const PAGES: &[(&str, &str, &str, &str, char)] = &[
    ("Themes", "desktop icons;icônes du bureau", "ms-settings:themes", "Themes", g::BRUSH),
    ("Fonts", "typeface;police d'écriture;polices de caractères", "ms-settings:fonts", "Fonts", g::TEXT),
    ("Optional features", "add a feature;openssh;ajouter une fonctionnalité", "ms-settings:optionalfeatures", "OptionalFeatures", g::APPS),
    ("Notifications of Windows", "do not disturb;ne pas déranger", "ms-settings:notifications", "AppsNotifications", g::BELL),
    ("Multitasking", "snap;ancrage;virtual desktops;bureaux virtuels", "ms-settings:multitasking", "MultiTasking", g::SPACES),
    ("Lock screen", "écran de veille;screen saver", "ms-settings:lockscreen", "LockScreen", g::LOCK),
    ("VPN", "", "ms-settings:network-vpn", "NetworkVPN", g::SHIELD),
    ("Proxy", "", "ms-settings:network-proxy", "NetworkProxy", g::NETWORK),
    ("Mobile hotspot", "hotspot;tethering;point d'accès", "ms-settings:network-mobilehotspot", "NetworkMobileHotspot", g::WIFI[4]),
    ("Airplane mode", "flight mode", "ms-settings:network-airplanemode", "NetworkAirplaneMode", g::WIFI[4]),
    ("Camera access", "webcam;caméra", "ms-settings:privacy-webcam", "PrivacyWebcam", g::PICTURE),
    ("Microphone access", "mic;micro", "ms-settings:privacy-microphone", "PrivacyMicrophone", g::MIC),
    ("Location access", "gps;localisation", "ms-settings:privacy-location", "PrivacyLocation", g::GLOBE),
    ("Game Mode of Windows", "gaming;jeu;jeux", "ms-settings:gaming-gamemode", "GameMode", g::SETTINGS),
    ("Graphics settings", "gpu;graphics card;carte graphique;hdr", "ms-settings:display-advancedgraphics", "DefaultGraphicsSettingsOverview", g::SCREEN),
    ("Remote Desktop", "rdp", "ms-settings:remotedesktop", "RemoteDesktop", g::SCREEN),
    ("Troubleshoot", "dépannage;troubleshooter;réparer", "ms-settings:troubleshoot", "Troubleshoot", g::INFO),
    ("Recovery", "reset this pc;réinitialiser ce pc;factory reset;advanced startup", "ms-settings:recovery", "RestoreRestore", g::RESTART),
    ("Activation", "product key;licence;clé de produit;license", "ms-settings:activation", "Activate", g::INFO),
    ("Text size", "bigger text;agrandir le texte;police plus grande", "ms-settings:easeofaccess-display", "EaseOfAccessTextSize", g::TEXT),
    ("Mouse pointer", "cursor size;taille du curseur", "ms-settings:easeofaccess-mousepointer", "EaseOfAccessMousePointer", g::SETTINGS),
    ("Magnifier", "zoom", "ms-settings:easeofaccess-magnifier", "EaseOfAccessMagnifier", g::SEARCH),
    ("AutoPlay", "usb;autorun", "ms-settings:autoplay", "PCSystemAutoPlay", g::PLAY),
    ("Projecting to this PC", "miracast;cast", "ms-settings:project", "PCSystemDisplayRemote", g::SCREEN),
    ("Classic printers", "devices and printers;périphériques et imprimantes;print queue;file d'impression", "shell:PrintersFolder", "", g::FILE),
];
/// Whether one of them is of use here.
pub fn page_there(st: &State, name: &str) -> bool {
    match name {
        "Airplane mode" | "Mobile hotspot" => st.net.wifi.is_some(),
        // From Home nobody lets others in.
        "Remote Desktop" => !home(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::results;
    fn state(lang: &'static str, apps: &[(&str, &str, &str)]) -> State {
        let look = util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: lang, accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        st.apps = apps.iter().map(|a| App { id: a.0.into(), name: a.1.into(), target: a.2.into(), ..Default::default() }).collect();
        st.tools.store(u64::MAX, Relaxed);
        st
    }
    /// The language is the same for all of the program, and other tests run beside this one: so it has a process to itself.
    #[test]
    fn tools_are_found_in_every_language() {
        let us = std::env::current_exe().unwrap();
        let out = std::process::Command::new(us).args(["--exact", "tools::tests::in_every_language_with_slips_and_by_their_file", "--ignored"]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }
    #[test]
    #[ignore = "changes the language of the whole program; the one above starts it"]
    fn in_every_language_with_slips_and_by_their_file() {
        for (lang, all) in [
            ("en", &[("device manager", "Device Manager"), ("devcie manager", "Device Manager"), ("control panel", "Control Panel"), ("enviroment variables", "Environment variables")][..]),
            (
                "fr",
                &[
                    ("gestionnaire de périph", "Device Manager"),
                    ("gestionaire de peripheriques", "Device Manager"),
                    ("panneau de config", "Control Panel"),
                    ("variables d'env", "Environment variables"),
                    ("corbeile", "Recycle Bin"),
                    ("polices", "Fonts"),
                    ("pare-feu avancé", "Advanced firewall"),
                ][..],
            ),
            ("de", &[("geräte-manager", "Device Manager"), ("geratemanager", "Device Manager"), ("systemsteurung", "Control Panel"), ("papierkorb", "Recycle Bin")][..]),
            ("es", &[("administrador de dispositivos", "Device Manager"), ("papelera", "Recycle Bin")][..]),
            ("it", &[("gestione dispositivi", "Device Manager"), ("pannello di contollo", "Control Panel")][..]),
            ("pl", &[("menedzer urzadzen", "Device Manager"), ("panel sterowania", "Control Panel")][..]),
            ("pt", &[("gerenciador de dispositivos", "Device Manager"), ("painel de controle", "Control Panel")][..]),
            ("ru", &[("диспетчер устройств", "Device Manager"), ("панель управления", "Control Panel")][..]),
            ("zh-cn", &[("设备管理器", "Device Manager"), ("控制面板", "Control Panel")][..]),
        ] {
            smooth_core::i18n::set_language(lang);
            let st = state(lang, &[]);
            for (typed, name) in all {
                assert_eq!(results(&st, typed)[0].title, tr(name), "{lang}: {typed}");
            }
            // The files are called the same everywhere.
            for (typed, name) in [
                ("devmgmt.msc", "Device Manager"),
                ("devmgmt", "Device Manager"),
                ("regedit", "Registry Editor"),
                ("ncpa.cpl", "Network connections"),
                ("msinfo32", "System Information"),
                ("cmd", "Command Prompt"),
            ] {
                assert_eq!(results(&st, typed)[0].title, tr(name), "{lang}: {typed}");
            }
        }
    }
    #[test]
    fn an_app_is_not_pushed_down_and_nothing_is_there_twice() {
        let services = folder().join(r"System32\services.msc").to_string_lossy().to_uppercase();
        let st = state(
            "en",
            &[("s", "Services", &services), ("c", "Contacts", r"C:\C\c.exe"), ("v", "Visual Studio Code", r"C:\V\code.exe"), ("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", "")],
        );
        for (typed, id) in [("con", "c"), ("co", "c"), ("cod", "v"), ("wt", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), ("services.msc", "s"), ("services", "s")] {
            assert!(matches!(&results(&st, typed)[0].act, Act::Launch(x) if x == id), "{typed}: {}", results(&st, typed)[0].title);
        }
        assert_eq!(results(&st, "services").iter().filter(|h| h.title == "Services").count(), 1);
        // What is not on this computer is not offered.
        st.tools.store(0, Relaxed);
        assert!(results(&st, "regedit").iter().all(|h| !matches!(h.act, Act::Tool(..))));
        st.tools.store(u64::MAX, Relaxed);
        let more = |q: &str| results(&st, q)[0].more.iter().any(|m| matches!(m.2, Act::Tool(_, true)));
        assert!(more("cmd") && !more("devmgmt.msc"));
    }
    /// With the apps as they really are here, in the language of this Windows.
    #[test]
    #[ignore = "reads the apps of this computer; run it alone"]
    fn nothing_is_there_twice_on_this_computer() {
        let lang = util::system_look().language;
        smooth_core::i18n::set_language(lang);
        crate::reel::on_stage();
        let mut st = state(lang, &[]);
        st.apps = smooth_platform::apps::installed();
        look(&st.tools);
        for (i, t) in TOOLS.iter().enumerate().filter(|(i, _)| st.tools.load(Relaxed) >> i & 1 == 1) {
            let v = results(&st, tr(t.name));
            let ours = v.iter().any(|h| matches!(h.act, Act::Tool(x, _) if x == i));
            let app = st.apps.iter().find(|a| same(t, a));
            println!("{:28} first: {:40} {}", t.name, v[0].title, if ours { "as a tool" } else { "as the app" });
            assert!(ours != app.is_some(), "{}", t.name);
            assert!(v.iter().filter(|h| h.title == tr(t.name) && matches!(h.act, Act::Tool(..) | Act::Launch(_))).count() < 2, "{} is there twice", t.name);
        }
    }
    #[test]
    fn this_computer_has_the_usual_ones() {
        let t = std::time::Instant::now();
        let has: Vec<_> = TOOLS.iter().filter(|t| !t.file.is_empty() && path(t.file).is_some()).map(|t| t.file).collect();
        println!("{} of {} in {:?}, home: {}", has.len(), TOOLS.len(), t.elapsed(), home());
        for f in ["devmgmt.msc", "diskmgmt.msc", "services.msc", "eventvwr.msc", "regedit.exe", "control.exe", "cmd.exe", "powershell.exe", "ncpa.cpl", "powercfg.cpl", "OptionalFeatures.exe"] {
            assert!(has.contains(&f), "{f}");
        }
        let mut names: Vec<_> = TOOLS.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len());
        const { assert!(TOOLS.len() <= 64) };
    }
}
