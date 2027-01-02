//! Print what the modules see. `cargo run -p smooth-platform --example probe -- wins apps`
use smooth_platform::*;
use std::time::Instant;
fn show<T: std::fmt::Debug>(what: &'static str) -> Post<T> {
    std::sync::Arc::new(move |v| println!("{what}: {v:?}"))
}
fn wait(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}
fn main() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    for a in std::env::args().skip(1) {
        let t = Instant::now();
        println!("== {a}");
        match a.as_str() {
            "sys" => {
                println!("{:?}", util::system_look());
                for m in util::monitors() {
                    println!("{m:?}");
                }
                println!("local-utc {} idle {} name set: {}", util::local_now() - util::now(), util::idle_seconds(), !util::user_name().is_empty());
            }
            "wins" => {
                let l = wins::Lister::default();
                for w in l.list() {
                    println!("{} [{}] {} min={} full={:?}", w.title.chars().take(24).collect::<String>(), w.aumid, w.exe, w.minimized, wins::fullscreen(w.hwnd));
                }
                let t = Instant::now();
                l.list();
                println!("second listing {:?}", t.elapsed());
            }
            "apps" => {
                let v = apps::installed();
                println!("{} apps, {:?}", v.len(), t.elapsed());
                for a in v.iter().step_by((v.len() / 12).max(1)) {
                    println!("{a:?}");
                }
                for a in v.iter().filter(|a| std::env::args().skip(2).any(|n| a.name.to_lowercase().contains(&n.to_lowercase()) || a.target.to_lowercase().contains(&n.to_lowercase()))) {
                    println!("asked for {a:?}");
                }
                println!("games: {:?}", apps::steam().iter().map(|a| &a.name).collect::<Vec<_>>());
                println!("pins: {:#?}", apps::taskbar_pins());
                println!("recent: {}", apps::recent(8).len());
            }
            "icons" => {
                for id in
                    apps::taskbar_pins().into_iter().map(|p| p.id).chain(apps::installed().into_iter().rev().take(std::env::var("ICONS").ok().and_then(|n| n.parse().ok()).unwrap_or(24)).map(|a| a.id))
                {
                    let t = Instant::now();
                    println!("{id}: {:?} {:?}", apps::icon(&id, 64), t.elapsed());
                }
            }
            // Only how much and how long.
            "threads" => {
                let root = agents::root().unwrap();
                let mut open = agents::Reader::new(root.clone());
                for _ in 0..8 {
                    let t = Instant::now();
                    let n = open.read().map(|r| r.len());
                    println!("{n:?} threads in {:?}, stamp {:?}", t.elapsed(), agents::stamp(&root).map(|s| s.0));
                    wait(200);
                }
            }
            "audio" => {
                let tx = audio::start(show("sound"), show("heard"), show("peaks"));
                let _ = tx.send(audio::Cmd::Watch(true));
                audio::listen(String::new(), None, show("levels"));
                wait(700);
                audio::stop_listening();
            }
            "media" => {
                let _tx = media::start(show("track"), show("players"), false);
                wait(900);
            }
            "net" => {
                let tx = net::start(show("net"));
                let _ = tx.send(net::Cmd::Scan);
                wait(4000);
            }
            // Only reads. The names of what is there are printed, the password of the hotspot is not.
            "links" => {
                println!("{:#?} in {:?}", links::now(), t.elapsed());
                let t = Instant::now();
                println!("sounds {:?} in {:?}", headset::sounds().values(), t.elapsed());
            }
            // What is there once, and then what the service costs while nothing happens: `devices` watches for a while.
            "devices" => {
                println!("{:#?}", smooth_platform::devices::now());
                let _tx = smooth_platform::devices::start(show("devices"));
                wait(std::env::var("PROBE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(5000));
            }
            // What the receivers and dongles that are asked directly answer; with SMOOTH_HID_LOG set, every report sent and received.
            "receivers" => {
                let _tx = smooth_platform::devices::start(show("devices"));
                wait(std::env::var("PROBE_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(5000));
            }
            "power" => {
                println!("{:?} {:?}", power::battery(), power::mode());
                println!("{:?}", power::plans());
                let tx = power::brightness(show("screens"));
                let _ = tx.send(power::Cmd::Refresh);
                wait(2500);
            }
            "stats" => {
                let mut s = stats::Sampler::default();
                s.sample(true, true);
                s.top(5, false, &[]);
                wait(500);
                let t = Instant::now();
                println!("{:?} in {:?}", s.sample(true, true), t.elapsed());
                let t = Instant::now();
                println!("{:#?} in {:?}", s.top(4, false, &[]), t.elapsed());
            }
            // Which of the hungriest may be closed, and why not. Only looks.
            "closable" => {
                let mut s = stats::Sampler::default();
                let t = Instant::now();
                let v = s.top(60, true, &[]);
                println!("{:?}, then {:?}", t.elapsed(), {
                    let t = Instant::now();
                    s.top(6, true, &[]);
                    t.elapsed()
                });
                for p in v {
                    println!("{:<6} {:<4} {:<24} hosts={:<5} {}", p.memory >> 20, p.ids.len(), format!("{:?}", p.no), p.hosts, p.exe);
                }
            }
            "clip" => println!(
                "{}",
                match clipboard::read(0) {
                    Some(clipboard::Clip::Text(t)) => format!("text, {} characters", t.chars().count()),
                    Some(clipboard::Clip::Files(f)) => format!("{} files", f.len()),
                    Some(clipboard::Clip::Image(p)) => format!("{p:?}"),
                    Some(clipboard::Clip::Png(b)) => format!("PNG, {} bytes", b.len()),
                    None => "nothing".into(),
                }
            ),
            "notes" => {
                let _tx = notify::start(std::sync::Arc::new(|e| match e {
                    notify::Event::Denied => println!("denied"),
                    notify::Event::Windows(quiet) => println!("Windows keeps its own to itself: {quiet:?}"),
                    notify::Event::All(v, new) => println!("{} notes from {:?}, new {new:?}", v.len(), v.iter().map(|n| &n.app).collect::<Vec<_>>()),
                }));
                wait(2500);
            }
            "files" => {
                for q in ["smooth", "zdj", "pdf"] {
                    let t = Instant::now();
                    let r = files::search(q, 8);
                    println!("{q}: {:?} in {:?}", r.map(|v| v.0.len()), t.elapsed());
                    let t = Instant::now();
                    println!("  elsewhere: {} in {:?}", files::elsewhere(q, 8).0.len(), t.elapsed());
                }
            }
            "tidy" => util::give_back(),
            // Time to look at the process from outside.
            "pause" => wait(4000),
            "tray" => {
                let (tx, rx) = std::sync::mpsc::channel();
                tray::start(std::sync::Arc::new(move |e| {
                    let _ = tx.send(e);
                }));
                wait(3000);
                tray::stop();
                let last = rx.try_iter().filter_map(|e| if let tray::Event::Icons(v) = e { Some(v) } else { None }).last().unwrap_or_default();
                for i in last {
                    let exe = util::process_path(tray::owner_pid(&i)).unwrap_or_default();
                    println!("{} uid={} hidden={} of windows={} picture={}", exe.rsplit('\\').next().unwrap_or(""), i.uid, i.hidden, i.of_windows(), i.image.is_some());
                }
            }
            "wall" => {
                let p = wallpaper::current(100, 100);
                if let wallpaper::Picture::File(f) = &p {
                    println!("{f}");
                }
                let mut x = wallpaper::pixels(&p, 320, 180);
                println!("accent {:?}", smooth_core::color::accent(&x.rgba()).map(|c| c.hex()));
                x.blur(8);
                println!("{} choices", wallpaper::choices(60).len());
            }
            "web" => println!("{:?}", web::get("https://api.open-meteo.com/v1/forecast?latitude=52&longitude=21&current=temperature_2m").map(|t| t.len())),
            "privacy" => {
                privacy::watch(show("in use"));
                wait(200);
            }
            _ => println!("unknown"),
        }
        println!("   {:?}", t.elapsed());
    }
}
