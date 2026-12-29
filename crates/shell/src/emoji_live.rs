// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The emojis in the whole program, on a desktop nobody sees: with the keys, the mouse and the wheel, and what they cost.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell --profile fast emoji_live -- --ignored --nocapture --test-threads 1`.
use crate::app::{file, App, Run, Tick};
use crate::emoji::Emojing;
use crate::overlay::Slot;
use crate::state::{Act, What};
use crate::surface::Place;
use crate::win::{self, Button, Ev};
use smooth_compose::tally;
use smooth_core::config::{Config, Glass, Island};
use smooth_core::emoji::Used;
use smooth_platform::util::Monitor;
use std::time::Instant;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows_core::{w, PCWSTR};

windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HANDLE);
windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: HANDLE) -> windows_core::BOOL);

/// Private memory of this process, in megabytes.
fn memory() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, n) }.map_or(0.0, |_| c.PrivateUsage as f64 / 1e6)
}
fn begin() -> (windows::System::DispatcherQueueController, App) {
    let queue = unsafe {
        let desk = CreateDesktopW(w!("SmoothEmojis"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
        assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
        RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
    };
    crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 2560, h: 1440, scale: 1.5, primary: true }]);
    let mut c = Config::default();
    (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard) = ("fr".into(), true, false, false);
    (c.ai.t3, c.ai.codex, c.look.glass) = (false, false, Glass::Solid);
    c.bar.order = vec![Island::Apps, Island::Clips, Island::Status];
    c.save(&file("config.toml")).unwrap();
    let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
    a.timers.retain(|t| matches!(t.0, Tick::Minute | Tick::Look));
    crate::render::messy(&mut a.st);
    a.run_for(1200);
    (queue, a)
}
fn key(a: &mut App, k: VIRTUAL_KEY) {
    win::push(Ev::Key(k.0));
    a.run_for(40);
}
fn write(a: &mut App, text: &str) {
    for c in text.chars() {
        win::push(Ev::Key(c.to_ascii_uppercase() as u16));
        win::push(Ev::Char(c));
    }
    a.run_for(120);
}
/// Where something with this act is, in pixels of the desktop.
fn find(a: &App, act: Emojing) -> (i32, i32) {
    let s = a.screens.iter().find(|s| s.surface(Slot::Pop).is_some()).expect("nothing is open");
    let page = &s.surface(Slot::Pop).unwrap().page;
    let is = |p: &Place| page.spot(*p).is_some_and(|x| matches!(x.act, Act::Emoji(e) if e == act));
    let place = (0..3000).flat_map(|i| [Place::Chrome(i), Place::Body(i)]).find(is).expect("it is not there");
    let (_, r) = s.spot(Slot::Pop, place).unwrap();
    (s.m.x + (r.cx() * s.scale) as i32, s.m.y + (r.cy() * s.scale) as i32)
}
fn click(a: &mut App, act: Emojing) {
    let (h, (x, y)) = (a.screens[0].input, find(a, act));
    for e in [Ev::Move(h, x, y), Ev::Press(h, Button::Left, x, y), Ev::Release(h, Button::Left, x, y)] {
        win::push(e);
        a.run_for(40);
    }
}
fn scrolled(a: &App) -> f32 {
    a.screens.iter().find_map(|s| Some(s.surface(Slot::Pop)?.page.scrolled())).unwrap_or(0.0)
}
#[track_caller]
fn chosen(a: &App) -> &str {
    assert!(!a.st.emoji.cells.is_empty(), "none, with {:?} written, ready: {}, missing: {}", a.st.draft(crate::state::Field::Clips), a.st.emoji.ready, a.st.emoji.missing());
    &a.st.emoji.cells[a.st.emoji.at].sign
}
/// Until they are all there, and how long that took.
#[track_caller]
fn drawn(a: &mut App) -> f64 {
    let t = Instant::now();
    while !(a.st.emoji.ready && a.st.emoji.missing() == 0) && t.elapsed().as_secs() < 20 {
        a.run_for(5);
    }
    assert!(t.elapsed().as_secs() < 20, "ready: {}, missing: {}", a.st.emoji.ready, a.st.emoji.missing());
    t.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore = "needs a desktop"]
fn emoji_live_with_hand_and_keys() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _ = std::fs::remove_file(file("emoji.json"));
    let (_queue, mut a) = begin();
    a.open(What::Clips, None, None);
    a.run_for(400);
    assert!(!a.st.emoji.on, "what was copied comes first");
    click(&mut a, Emojing::Place(true));
    win::push(Ev::Leave(a.screens[0].input));
    drawn(&mut a);
    a.run_for(400);
    assert!(a.st.emoji.on && a.st.emoji.cells.len() > 1300);
    assert_eq!((chosen(&a), scrolled(&a)), ("😀", 0.0), "none was used yet");
    // The keys.
    for (k, want) in [(VK_RIGHT, 1), (VK_LEFT, 0), (VK_LEFT, 0), (VK_DOWN, 28), (VK_RIGHT, 29), (VK_UP, 1), (VK_UP, 1), (VK_HOME, 0)] {
        key(&mut a, k);
        assert_eq!(a.st.emoji.at, want, "{k:?}");
    }
    key(&mut a, VK_END);
    a.run_for(700);
    assert!(scrolled(&a) > 1500.0 && a.st.emoji.at == a.st.emoji.cells.len() - 1);
    key(&mut a, VK_HOME);
    a.run_for(700);
    assert_eq!(scrolled(&a), 0.0);
    key(&mut a, VK_TAB);
    a.run_for(500);
    let far = scrolled(&a);
    assert!(a.st.emoji.cells[a.st.emoji.at].kind == 2 && far > 60.0, "the next kind comes to the top");
    let grid = crate::views::emoji::grid(&a.st, 1280.0);
    assert!(grid.lines.iter().any(|l| l.0 == far && l.1 == smooth_core::emoji::Line::Head(2)), "with its name");
    click(&mut a, Emojing::Kind(8));
    a.run_for(500);
    assert!(a.st.emoji.cells[a.st.emoji.at].kind == 8 && scrolled(&a) > far);
    // What is looked for.
    write(&mut a, "coeur");
    assert!(a.st.emoji.cells.iter().any(|c| c.sign == "❤️") && a.st.emoji.cells.len() < 100);
    key(&mut a, VK_ESCAPE);
    assert!(a.st.emoji.on && a.st.emoji.cells.len() > 1300, "Esc only takes the words away");
    write(&mut a, "pizza");
    assert_eq!(chosen(&a), "🍕");
    let clips = a.st.stash.items.len();
    key(&mut a, VK_RETURN);
    a.run_for(500);
    assert!(a.panel().is_none() && !a.st.emoji.on && a.st.emoji.weight() == (0, 0), "nothing of them stays");
    assert_eq!(a.st.stash.items.len(), clips, "it is not in the list");
    // Opened anew: at what was copied, and there it was used lately.
    a.act(Act::Emoji(Emojing::Open), a.keyboard());
    drawn(&mut a);
    a.run_for(300);
    assert_eq!((chosen(&a), a.st.emoji.cells[0].kind), ("🍕", 0));
    // Another tone, which is remembered.
    click(&mut a, Emojing::Tone(4));
    assert!(a.st.emoji.cells.iter().any(|c| c.sign == "👋🏾"));
    // The wheel, and what is under the pointer then.
    let (h, (x, y)) = (a.screens[0].input, find(&a, Emojing::Put(3)));
    win::push(Ev::Move(h, x, y));
    for _ in 0..4 {
        win::push(Ev::Wheel(h, -120, x, y));
        a.run_for(30);
    }
    a.run_for(500);
    assert!(scrolled(&a) > 200.0 && a.st.pointing && a.st.emoji.at > 28, "{} {}", scrolled(&a), a.st.emoji.at);
    let on = a.st.emoji.at;
    let sign = chosen(&a).to_string();
    click(&mut a, Emojing::Put(on));
    a.run_for(900);
    assert!(a.panel().is_none());
    crate::disk::finish();
    let used: Used = smooth_core::store::load(&file("emoji.json"));
    assert_eq!((used.lately, used.tone), (vec![sign, "🍕".to_string()], 4), "it is written down");
    // To the other place and back with the keys, over and over: the threads end, and what they still had to say is not heard.
    a.open(What::Clips, None, None);
    for n in 0..8 {
        assert!(a.clips_key(VK_TAB, true));
        a.run_for(15);
        assert_eq!(a.st.emoji.on, n % 2 == 0);
    }
    a.close(false);
    a.run_for(300);
}

#[test]
#[ignore = "needs a desktop; measures"]
fn emoji_live_what_they_cost() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let _ = std::fs::remove_dir_all(file("emoji"));
    let (_queue, mut a) = begin();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    // Twice without them, so that what the panel itself takes is not counted.
    for _ in 0..2 {
        a.open(What::Clips, None, None);
        a.run_for(1500);
        println!("only what was copied: {:.1} MB private", memory());
        a.close(false);
        a.run_for(11000);
        println!("before: {:.1} MB private", memory());
    }
    for round in 0..2 {
        a.open(What::Clips, None, None);
        a.run_for(500);
        let t = Instant::now();
        a.emoji_place(true);
        a.settle();
        let there = ms(t);
        let all = drawn(&mut a);
        println!("round {round}: the place there after {there:.1} ms, the first {} pictures after {all:.0} ms", a.st.emoji.weight().0);
        a.run_for(300);
        println!("  {:.1} MB private then", memory());
        if round == 0 {
            // Until the file is full.
            a.run_for(7000);
        }
        let mut steps = vec![];
        let (h, (x, y)) = (a.screens[0].input, find(&a, Emojing::Put(3)));
        for _ in 0..70 {
            win::push(Ev::Wheel(h, -120, x, y));
            let t = Instant::now();
            a.turn();
            a.settle();
            steps.push(ms(t));
            a.run_for(25);
        }
        steps.sort_by(f64::total_cmp);
        println!("  a notch of the wheel: median {:.2} ms, worst {:.2} ms, {} still missing; {:.1} MB", steps[35], steps[69], a.st.emoji.missing(), memory());
        let mut keys = vec![];
        for _ in 0..60 {
            win::push(Ev::Key(VK_UP.0));
            let t = Instant::now();
            a.turn();
            a.settle();
            keys.push(ms(t));
            a.run_for(20);
        }
        keys.sort_by(f64::total_cmp);
        let (n, bytes) = a.st.emoji.weight();
        println!("  a key: median {:.2} ms, worst {:.2} ms; open {:.1} MB private, {n} pictures of {:.1} MB", keys[30], keys[59], memory(), bytes as f64 / 1e6);
        a.run_for(800);
        let sums = tally::sums();
        a.run_for(1500);
        println!("  left alone for 1.5 s: {} pieces painted", tally::sums()[0] - sums[0]);
        a.close(false);
        a.run_for(11000);
        println!("  closed: {:.1} MB private", memory());
    }
    println!("the file: {} KB", file("emoji").join("54.bin").metadata().map_or(0, |m| m.len() / 1024));
}
