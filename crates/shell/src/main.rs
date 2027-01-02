#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The file is called like the program, and the crate like the file.
#![allow(non_snake_case)]
mod acts;
mod adding;
mod app;
mod arrivals;
#[cfg(test)]
mod arrivals_live;
mod arrows;
mod asking;
mod awake;
mod backs;
#[cfg(test)]
mod bench;
mod block;
mod by_keys;
#[cfg(test)]
mod by_keys_live;
mod calendar;
mod calendar_demo;
mod canvas;
mod cards;
mod chat;
mod clips;
#[cfg(test)]
mod clips_bench;
#[cfg(test)]
mod clips_film;
#[cfg(test)]
mod clips_live;
mod clock;
mod codes;
mod company;
mod covers;
mod dial;
mod dictation;
mod disk;
mod drop;
mod emoji;
#[cfg(test)]
mod emoji_live;
mod faces;
mod fan;
#[cfg(test)]
mod film;
mod first;
mod flow;
mod fold;
mod frames;
mod gallery;
mod guard;
mod guise;
mod heir;
mod hold;
mod hungry;
mod icons;
mod input;
mod install;
mod jobs;
mod jumps;
mod kept;
mod keyboard;
mod later;
mod layout;
mod level;
mod lifted;
mod lighter;
mod lights;
mod logo;
mod loud;
mod lyrics;
mod marks;
mod missed;
mod moving;
mod music;
mod newer;
mod notes;
#[cfg(test)]
mod notes_live;
mod overlay;
mod packet;
mod parting;
mod peek;
mod pick;
mod pictures;
mod pins;
#[cfg(test)]
mod pins_live;
mod post;
mod progress;
#[cfg(test)]
mod race;
mod reach;
#[cfg(test)]
mod reading;
#[cfg(test)]
mod reel;
mod render;
mod report;
mod resume;
mod sample;
mod says;
mod sealed;
mod search;
mod services;
#[cfg(test)]
mod several;
mod sheet;
mod shoot;
#[cfg(test)]
mod shoot_film;
mod showcase;
mod shuffle;
mod spaces;
mod speech;
mod stand;
mod state;
#[cfg(test)]
mod steps;
mod surface;
mod swing;
#[cfg(test)]
mod switching;
mod take;
mod theirs;
mod tips;
mod toolbox;
#[cfg(test)]
mod toolbox_film;
#[cfg(test)]
mod toolbox_live;
mod tools;
mod tour;
mod trumpet;
mod tube;
mod tune;
#[cfg(test)]
mod turning;
mod ui;
mod uia;
mod update;
mod verses;
mod views;
#[cfg(test)]
mod weight;
mod whirl;
mod win;
mod window;

use overlay::Show;
use smooth_core::i18n::tr;
use smooth_platform::{contract, package, room, taskbar, trace, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "ButterSmooth [option]
  (nothing)     start, or open the settings of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit        end the running copy
  --take-over   start and take the place of the running copy, without a moment in between
  --make-way    end it because another one follows at once: the taskbar stays hidden until then
  --restore     bring the Windows taskbar back
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy
  --quiet       with one of these two: ask and show nothing, and tell by the exit code. Settings and lists stay, --with-data deletes them
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    // What is loaded later comes from Windows too, never from the folder this lies in (`build.rs` says the same for the start).
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS) };
    // Another version of this program may have said that, see `contract.rs`.
    let (args, wording) = contract::read(std::env::args().skip(1));
    let args: Vec<String> = args.into_iter().filter(|a| a != smooth_platform::wins::STEPPED).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    // A package is installed, renewed and removed by Windows, and nothing of that is for it to do.
    if matches!(first, "--install" | "--uninstall" | "--handover") && package::inside() {
        std::process::exit(2);
    }
    if package::inside() {
        smooth_platform::leaving::at_removal(install::claude_goes);
    }
    // A browser starts this for our extension: only a carrier of messages, without a window.
    if first.starts_with("chrome-extension://") {
        std::process::exit(if smooth_core::tube::origin(first) { smooth_platform::tube::carry() } else { 1 });
    }
    let quiet = args.iter().any(|a| a == install::QUIET);
    if quiet || matches!(first, "--render" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e, quiet);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    smooth_core::i18n::set_language(util::system_look().language);
    match first {
        asking::GO_ON => {
            guard::ended(arg(1).parse().unwrap_or(0), Duration::from_secs(20));
            run("", false)
        }
        "" | "--try" | guard::AGAIN | heir::TAKE_OVER => run(first, args.iter().any(|a| a == "--try")),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        smooth_platform::projector::WORK => std::process::exit(smooth_platform::projector::work()),
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        // Rather no answer than strips in the wrong place: whoever asks asks again, and in the end does without.
        room::PLACE => std::process::exit(if wording > contract::NOW { 1 } else { room::place(&args[1..]) }),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => taskbar::restore(),
        hold::HOLD => hold::run(),
        "--quit" | "--make-way" => {
            if first == "--make-way" && win::other().is_some() {
                hold::begin();
            }
            // The program this one was made from is not ours to end.
            if first == "--quit" && win::original() {
                return;
            }
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(if first == "--quit" { win::Call::Quit } else { win::Call::MakeWay }) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => end(install::install(quiet)),
        "--uninstall" => end(install::uninstall(quiet, args.iter().any(|a| a == install::WITH_DATA))),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", smooth_core::NAME, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn run(first: &str, trial: bool) {
    trace::begin();
    if smooth_platform::wins::step_down() {
        return;
    }
    let since = Instant::now();
    let var = |k: &str| std::env::var(k).ok();
    let hands_off = var("SMOOTH_TEST").is_some() || smooth_platform::stage::on();
    // Nothing outside the data folder is for one that is only tried out.
    let settled = !trial && !hands_off && !install::borrowed() && !package::inside();
    if settled && first != guard::AGAIN && moving::house(first) {
        return;
    }
    // A version from before 0.1.0 runs: whoever starts this one wants it instead, and not its settings.
    let first = if first.is_empty() && !trial && !package::inside() && win::earlier() { heir::TAKE_OVER } else { first };
    let stop = |e: std::io::Error| -> ! {
        install::failed(&install::wrong(format!("{}\n\n{e}", tr("Your settings could not be brought over from the earlier version. Nothing has changed, and it can be tried again."))), false);
        std::process::exit(1);
    };
    // Most of it is copied while the copy before still has time. Once that has written the last of it down, it does not wait for long.
    let brings = smooth_platform::before::pending();
    if let Some(Err(e)) = brings.as_ref().filter(|_| first == heir::TAKE_OVER).map(|m| m.prepare()) {
        stop(e);
    }
    let elder = if first == heir::TAKE_OVER { heir::follow(trial) } else { None };
    if elder.is_some() {
        guard::beside();
    }
    // A package asks first, and has another version beside it. No other copy of it may run then.
    let mut asks = None;
    if package::inside() && !trial {
        while guard::taken() {
            match win::call(win::Call::Show) {
                Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
                _ if since.elapsed() > Duration::from_secs(5) => return,
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        asks = asking::begin().unwrap_or_else(|e| stop(e));
    }
    let which = asks == Some(smooth_core::asking::Question::Which);
    while elder.is_none() && !guard::alone(which || trial && package::inside()) {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    trace::mark("the only copy");
    if let Some(m) = brings {
        if let Err(e) = m.finish(!install::borrowed()) {
            stop(e);
        }
        trace::mark("all of the version before is here");
    }
    if settled {
        moving::entries();
    }
    if !trial && !which {
        // Before anything is hidden there is somebody to bring it back, and to keep the strips.
        guard::start();
    }
    let screens = var("SMOOTH_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let show = if elder.is_some() || hold::there() {
        Show::Over
    } else if first == guard::AGAIN || taskbar::is_gone() {
        Show::Quiet
    } else {
        Show::Full
    };
    // On a stage only when it is asked for: there is nobody who would see it.
    let first = !trial && first::untouched() && (!hands_off || first::played());
    let how = app::Run { trial, show, hands_off, screens, elder, first, asks: None };
    let how = asks.map_or(how, |q| asking::how(q, how));
    smooth_core::report::begin();
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if let Some(l) = p.location() {
            smooth_core::report::slip_at(l.file(), l.line());
        }
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::NAME, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(report::crash_file(), text);
        before(p);
    }));
    // What ends it without a panic says where as well.
    smooth_platform::fall::prepare(&report::crash_file(), &format!("{} {}", smooth_core::NAME, env!("CARGO_PKG_VERSION")));
    match std::panic::catch_unwind(|| app::start(how)) {
        // Its guard waits for the other copy.
        Ok(Ok(app::End::Relieved)) => std::process::exit(guard::RELIEVED as i32),
        Ok(Ok(app::End::Closed)) if asking::goes_on() => asking::go_on(),
        Ok(Ok(app::End::Closed)) => {}
        Ok(Err(e)) => {
            taskbar::give_back(PATIENCE);
            install::failed(&e, false);
            std::process::exit(1);
        }
        Err(_) => {
            report::panicked();
            disk::finish_for_shutdown();
            // The next copy is there in a moment, and the taskbar would only come and go.
            if trial || !guard::sees_to_it(since.elapsed()) {
                taskbar::give_back(PATIENCE);
            }
            std::process::exit(guard::PANIC as i32);
        }
    }
}
