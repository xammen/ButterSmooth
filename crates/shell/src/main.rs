#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod adding;
mod app;
mod arrows;
mod backs;
#[cfg(test)]
mod bench;
mod block;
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
mod drop;
mod faces;
mod fan;
#[cfg(test)]
mod film;
mod first;
mod flow;
mod fold;
mod gallery;
mod guard;
mod heir;
mod hold;
mod hungry;
mod icons;
mod input;
mod install;
mod jobs;
mod kept;
mod layout;
mod level;
mod lighter;
mod lights;
mod logo;
mod loud;
mod lyrics;
mod marks;
mod music;
mod newer;
mod overlay;
mod packet;
mod peek;
mod pick;
mod post;
#[cfg(test)]
mod race;
#[cfg(test)]
mod reading;
#[cfg(test)]
mod reel;
mod render;
mod report;
mod resume;
mod sample;
mod says;
mod search;
mod services;
#[cfg(test)]
mod several;
mod sheet;
mod showcase;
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
mod tour;
mod trumpet;
mod tube;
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
use smooth_platform::{room, taskbar, trace, util};
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_USER_DIRS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "smooth [option]
  (nothing)     start, or open the settings of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit        end the running copy
  --take-over   start and take the place of the running copy, without a moment in between
  --make-way    end it because another one follows at once: the taskbar stays hidden until then
  --restore     bring the Windows taskbar back
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    // What is loaded later comes from Windows too, never from the folder this lies in (`build.rs` says the same for the start).
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    // A browser starts this for our extension: only a carrier of messages, without a window.
    if first.starts_with("chrome-extension://") {
        std::process::exit(if smooth_core::tube::origin(first) { smooth_platform::tube::carry() } else { 1 });
    }
    if matches!(first, "--render" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    smooth_core::i18n::set_language(util::system_look().language);
    match first {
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
        room::PLACE => std::process::exit(room::place(&args[1..])),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => taskbar::restore(),
        hold::HOLD => hold::run(),
        "--quit" | "--make-way" => {
            if first == "--make-way" && win::there() {
                hold::begin();
            }
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(if first == "--quit" { win::Call::Quit } else { win::Call::MakeWay }) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall()),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", smooth_core::APP, env!("CARGO_PKG_VERSION")),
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
    let elder = if first == heir::TAKE_OVER { heir::follow(trial) } else { None };
    if elder.is_some() {
        guard::beside();
    }
    while elder.is_none() && !guard::alone() {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    trace::mark("the only copy");
    if !trial {
        // Before anything is hidden there is somebody to bring it back, and to keep the strips.
        guard::start();
    }
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("SMOOTH_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let show = if elder.is_some() || hold::there() {
        Show::Over
    } else if first == guard::AGAIN || taskbar::is_gone() {
        Show::Quiet
    } else {
        Show::Full
    };
    let hands_off = var("SMOOTH_TEST").is_some() || smooth_platform::stage::on();
    // On a stage only when it is asked for: there is nobody who would see it.
    let first = !trial && first::untouched() && (!hands_off || var("SMOOTH_FIRST").is_some());
    let how = app::Run { trial, show, hands_off, screens, elder, first };
    smooth_core::report::begin();
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if let Some(l) = p.location() {
            smooth_core::report::slip_at(l.file(), l.line());
        }
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(report::crash_file(), text);
        before(p);
    }));
    match std::panic::catch_unwind(|| app::start(how)) {
        // Its guard waits for the other copy.
        Ok(Ok(app::End::Relieved)) => std::process::exit(guard::RELIEVED as i32),
        Ok(Ok(app::End::Closed)) => {}
        Ok(Err(e)) => {
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            report::panicked();
            // The next copy is there in a moment, and the taskbar would only come and go.
            if trial || !guard::sees_to_it(since.elapsed()) {
                taskbar::give_back(PATIENCE);
            }
            std::process::exit(guard::PANIC as i32);
        }
    }
}
