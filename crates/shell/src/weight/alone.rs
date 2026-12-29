// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The thread of the interface asks no other process anything, whatever is opened: `smooth_platform::asks` says who does.
//! `SMOOTH_HOME=<new folder> cargo test -p smooth-shell asks_nobody -- --ignored --nocapture`.
use super::*;
use smooth_platform::asks;

#[test]
#[ignore = "needs a desktop; takes a minute"]
fn the_interface_asks_nobody() {
    let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
    let (_queue, mut a) = begin();
    let only = std::env::var("SMOOTH_ONLY").ok();
    for name in PLACES.iter().filter(|p| only.as_ref().is_none_or(|o| o.split(',').any(|o| o == **p))) {
        show(&mut a, name, 0, 250);
    }
    let all = asks::found();
    for f in &all {
        println!("{:>7.1} ms {:>4} times {:<10} {:<8} {}", f.longest, f.times, f.whom, f.door, f.way);
    }
    // What Windows asks its own services for while it draws text or makes a window cannot be left out, and the one it asks about what
    // is typed belongs to that. The pictures to choose from are asked for only by what this test shows.
    let theirs: Vec<_> = all.iter().filter(|f| ![asks::SERVICE, "ctfmon", "svchost", "csrss"].contains(&f.whom.as_str()) && !f.way.contains("wallpaper::choices")).collect();
    assert!(theirs.is_empty(), "the interface waits for other programs: {theirs:#?}");
}
