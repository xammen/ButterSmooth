//! The program had another name before. It is left only where changing it would cost somebody something, and this is the list.
use std::path::Path;
use std::process::Command;

/// The file, and what stands there.
const STAYS: [(&str, &str); 7] = [
    // The browser finds us by it, and the extension somebody has already added asks for it.
    ("crates/core/src/tube.rs", "app.bettersmooth.music"),
    ("extension/worker.js", "app.bettersmooth.music"),
    ("docs/youtube-music-extension/README.md", "app.bettersmooth.music"),
    // Two versions have to meet at it.
    ("crates/platform/src/tube.rs", r"pipe\BetterSmooth.YouTubeMusic"),
    // Conversations are locked with it.
    ("crates/platform/src/chat.rs", "b\"BetterSmooth/chat\""),
    // The shortcut of an older version, to rename it.
    ("crates/shell/src/install.rs", "\"BetterSmooth.lnk\""),
    // Said once, to those who know it by the old name.
    ("CHANGELOG.md", "was called BetterSmooth before"),
];

#[test]
fn the_name_before_is_only_where_it_has_to_be() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // What git knows, and nothing that was built. Without git there is nothing to go by.
    let Ok(out) = Command::new("git").args(["ls-files", "-z"]).current_dir(&root).output() else { return };
    let old = |s: &str| ["bettersmooth", "better smooth", "better-smooth", "better_smooth"].iter().any(|n| s.to_lowercase().contains(n));
    let (mut seen, mut wrong) = (0, vec![]);
    for name in String::from_utf8_lossy(&out.stdout).split('\0').filter(|n| !n.is_empty() && *n != "crates/core/tests/name.rs") {
        if old(name) {
            wrong.push(name.to_string());
        }
        let Ok(text) = std::fs::read_to_string(root.join(name)) else { continue };
        seen += 1;
        for (i, line) in text.lines().enumerate().filter(|(_, l)| old(l)) {
            let rest = STAYS.iter().filter(|s| s.0 == name).fold(line.to_string(), |l, s| l.replace(s.1, ""));
            if old(&rest) {
                wrong.push(format!("{name}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "the old name is still in\n{}", wrong.join("\n"));
    if seen > 0 {
        for (name, what) in STAYS {
            assert!(std::fs::read_to_string(root.join(name)).unwrap().contains(what), "{name} no longer has {what}: somebody who comes from an older version loses something");
        }
    }
}
