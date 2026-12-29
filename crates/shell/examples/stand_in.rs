//! Stands in for the program where updating is tried: a small one that does what the end of its own file tells it. After the
//! last `STAND-IN` in there comes the version it says it is, and what it does when it is started:
//! `well` it runs for a while, `badly` it ends with an error at once, `never` it hangs, `for 300` it runs for so many
//! milliseconds.
use std::time::Duration;

/// A program without this in it is none of ours, and is not installed. It is `release::REPO`; with that crate this would be a
/// hundred times as large, and the tests copy it often.
const REPO: &str = "xammen/ButterSmooth";

fn main() {
    std::hint::black_box(REPO);
    let me = std::env::current_exe().unwrap();
    let b = std::fs::read(&me).unwrap();
    // Written apart, or this very text would be found.
    let mark = format!("STAND{}IN", '-');
    let at = b.windows(mark.len()).rposition(|w| w == mark.as_bytes()).map_or(b.len(), |i| i + mark.len());
    let told = String::from_utf8_lossy(&b[at..]).into_owned();
    let mut told = told.split_whitespace();
    let (version, how) = (told.next().unwrap_or("0.0.0"), told.next().unwrap_or("well"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--version") {
        if how == "mute" {
            std::process::exit(3);
        }
        return println!("ButterSmooth {version}");
    }
    // Whoever tries it reads there who was started, and with what.
    use std::io::Write;
    let mut log = std::fs::OpenOptions::new().append(true).create(true).open(me.with_file_name("started.txt")).unwrap();
    let _ = writeln!(log, "{} {version} {}", me.file_name().unwrap().to_string_lossy(), args.join(" "));
    drop(log);
    if args.first().is_some_and(|a| a == "--handover") {
        return;
    }
    match how {
        "for" => std::thread::sleep(Duration::from_millis(told.next().and_then(|t| t.parse().ok()).unwrap_or(0))),
        "badly" => std::process::exit(1),
        "never" => std::thread::sleep(Duration::from_secs(60)),
        _ => std::thread::sleep(Duration::from_millis(1500)),
    }
}
