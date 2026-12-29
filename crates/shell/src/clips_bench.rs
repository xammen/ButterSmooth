// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the list of copied things costs with a full history: how long the thread is busy until it is on its way, when the
//! last of its pictures is there, and how much memory it takes while it is open and once it is closed.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast what_clips_cost -- --ignored --nocapture`.
use crate::app::{file, App, Run, Tick};
use crate::state::What;
use smooth_compose::tally;
use smooth_core::config::{Config, Glass, Island};
use smooth_core::stash::{Picture, StashKind};
use smooth_platform::image::{png, Pixels};
use smooth_platform::util::Monitor;
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::WinRT::*;

/// Private memory of this process, in megabytes.
fn memory() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, n) }.map_or(0.0, |_| c.PrivateUsage as f64 / 1e6)
}

/// Sixty screens of 4K as somebody might have copied them, and a hundred and fifty texts.
fn fill(a: &mut App) {
    let all = crate::pictures::ours();
    let dir = all.folder();
    crate::render::messy(&mut a.st);
    let texts: Vec<_> = a.st.stash.items.iter().map(|i| i.kind.clone()).filter(|k| matches!(k, StashKind::Text(_))).collect();
    let utc = smooth_platform::util::now();
    a.st.stash = Default::default();
    for n in 0..150u32 {
        let StashKind::Text(t) = &texts[n as usize % texts.len()] else { continue };
        a.st.stash.push(StashKind::Text(format!("{t} · {n}")), utc - 90_000 + n as i64 * 400, None);
        if n % 5 > 1 {
            continue;
        }
        let n = n / 5 * 2 + n % 5;
        let path = dir.join(format!("{n}.png"));
        if !all.exists(&path) {
            let (w, h) = (3840u32, 2160u32);
            let mut bgra = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    // Rows of something like text on a ground of its own.
                    let ink = (y / 14) % 2 == 0 && (x / 9).wrapping_mul(2_654_435_761).wrapping_add((y / 14) * 97 + n) % 5 < 2;
                    let v = if ink { 210 } else { 24 + (n * 3) as u8 };
                    bgra.extend_from_slice(&[v, v.saturating_sub((y / 40) as u8), v.saturating_add((x / 90) as u8), 255]);
                }
            }
            all.write(&path, &png(&Pixels { w, h, bgra }).unwrap()).unwrap();
        }
        a.st.stash.push(StashKind::Image(path.to_string_lossy().into_owned()), utc - 89_900 + n as i64 * 1000, Some(Picture { w: 3840, h: 2160, bytes: 3_000_000, shot: true }));
    }
}

#[test]
#[ignore = "needs a desktop; measures"]
fn what_clips_cost() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _queue = unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 2560, h: 1440, scale: 1.5, primary: true }]);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.bar.order = vec![Island::Apps, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    fill(&mut a);
    a.run_for(2500);
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let pictures = |a: &App| a.st.icons.borrow().values().flatten().map(|b| b.bgra.len()).sum::<usize>() as f64 / 1e6;
    println!("before: {:.0} MB private, pictures {:.1} MB", memory(), pictures(&a));
    let mut opens = vec![];
    for round in 0..8 {
        let t = Instant::now();
        a.open(What::Clips, None, None);
        a.settle();
        opens.push(ms(t));
        if round == 0 {
            println!("the first time: {:.2} ms", opens[0]);
        }
        a.run_for(if round == 0 { 6000 } else { 900 });
        if round == 0 {
            println!("open: {:.0} MB private, pictures {:.1} MB, {} waited for", memory(), pictures(&a), a.st.wanted.borrow().len());
        }
        if round == 0 {
            let i = a.st.icons.borrow();
            println!("asked for {}, there {}, clips {}", i.len(), i.values().flatten().count(), a.st.clips.len());
        }
        a.close(false);
        a.run_for(700);
        if round == 0 {
            println!("closed: {:.0} MB private, pictures {:.1} MB", memory(), pictures(&a));
        }
    }
    let mut later = opens[1..].to_vec();
    later.sort_by(f64::total_cmp);
    println!("again: median {:.2} ms, worst {:.2} ms", later[later.len() / 2], later[later.len() - 1]);
    // Through all of it with the keys, as a held arrow does.
    a.open(What::Clips, None, None);
    a.run_for(900);
    let mut keys = vec![];
    for _ in 0..80 {
        crate::win::push(crate::win::Ev::Key(windows::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT.0));
        let t = Instant::now();
        a.turn();
        a.settle();
        keys.push(ms(t));
        a.run_for(30);
    }
    keys.sort_by(f64::total_cmp);
    println!("a step: median {:.2} ms, worst {:.2} ms; {:.0} MB private, pictures {:.1} MB", keys[40], keys[79], memory(), pictures(&a));
    a.run_for(1500);
    let sums = tally::sums();
    a.run_for(2000);
    println!("open and left alone for 2 s: {} pieces painted", tally::sums()[0] - sums[0]);
    a.close(false);
    a.run_for(1500);
    println!("closed at last: {:.0} MB private, pictures {:.1} MB", memory(), pictures(&a));
    // What is tidied up once nobody has opened anything for a while.
    a.run_for(4500);
    println!("and 6 s later: {:.0} MB private, pictures {:.1} MB", memory(), pictures(&a));
}

/// One screen with a photo in it, as large as such files are: from the open file as it was, and from the locked ones.
#[test]
#[ignore = "measures"]
fn what_a_picture_costs() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let all = crate::pictures::ours();
    let (w, h) = (3840u32, 2160u32);
    let mut n = 7u32;
    let mut noise = || {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (n >> 29) as u8
    };
    let bgra = (0..w * h).flat_map(|i| if i % w < w / 3 { [noise(), 80 + noise(), (i / w / 9) as u8, 255] } else { [30, 30, 30, 255] }).collect();
    let png = png(&Pixels { w, h, bgra }).unwrap();
    let path = all.folder().join("0a").join("Picture.png");
    let open = file("Picture.png");
    std::fs::write(&open, &png).unwrap();
    let name = path.to_string_lossy();
    let time = |what: &str, f: &dyn Fn()| {
        let mut t: Vec<f64> = (0..9)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.sort_by(f64::total_cmp);
        println!("{what}: median {:.1} ms, worst {:.1} ms", t[4], t[8]);
    };
    println!("{:.1} MB", png.len() as f64 / 1e6);
    time("kept", &|| all.write(&path, &png).unwrap());
    for max in [256, 640, 720, 1280] {
        time(&format!("{max} from the open one"), &|| drop(smooth_platform::image::load(&open.to_string_lossy(), max).unwrap()));
        time(&format!("{max} from the locked one"), &|| drop(all.show(&name, max).unwrap()));
    }
    time("read from the open one", &|| drop(std::fs::read(&open).unwrap()));
    time("read from the locked one", &|| drop(all.read(&name).unwrap()));
    time("lent again", &|| drop(all.lend(&name).unwrap()));
    time("lent", &|| {
        let _ = std::fs::remove_dir_all(file("lent"));
        all.lend(&name).unwrap();
    });
}
