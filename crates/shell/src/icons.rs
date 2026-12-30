//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_core::stash::is_far;
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image, wins};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// For pictures that are shown to others: icons and wallpapers of Windows and of other programs are not ours to give away, so things of
/// our own stand in for them (`stand.rs`).
pub static MADE_UP: AtomicBool = AtomicBool::new(false);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// The icon for files with this ending. No file is touched for it.
pub const KIND: &str = "kind:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";
/// The same picture as large as a card of what was copied needs it, and as large as the panel shows it from close by. Only
/// those of the cards that are near stay.
pub const CARD_PICTURE: &str = "card:";
pub const LARGE: &str = "large:";

/// Pictures of albums and playlists, by their address at Spotify.
pub const COVER: &str = "cover:";
/// The cover of the song in the tab with YouTube Music: how many pixels it should have, a line, and its address there.
pub const ART: &str = "art:";
/// Pictures of people in a call, by their address at Discord. They stay in memory, and only while somebody can see them.
pub const PERSON: &str = "person:";
/// The picture of a pinned playlist: the address of the playlist, a line, and that of the picture. These are kept on the
/// disk, so the bar has them at once and without asking anybody.
pub const PIN: &str = "pin:";
/// The logo of Spotify and its sign for liking, as Spotify hands them out.
pub const MARK: &str = "mark:";
/// The cover of the liked songs. It is ours: Spotify's own is not for other programs, and a heart is not either.
pub const MINE: &str = "mark:mine";
/// The mark of YouTube Music, for where a picture is needed. It has the shape of `res/marks/youtube-music.svg`.
pub const TUBE: &str = "mark:youtube-music";

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
/// Something somebody has put over Start.
pub const BACK: &str = "back:";
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    // Of a file on another computer there is only the icon of its kind: that needs no question over there.
    let file = ["preview:", BIG, CARD_PICTURE, LARGE, FACE].iter().find_map(|p| key.strip_prefix(p));
    if file.is_some_and(is_far) {
        return None;
    }
    if window.is_none() && is_far(key) {
        return apps::kind_icon(key);
    }
    if let Some(p) = MADE_UP.load(Relaxed).then(|| crate::stand::of(key)).flatten() {
        return Some(p);
    }
    let ours = crate::pictures::ours();
    if let Some(p) = file.filter(|p| ours.has(p)) {
        let size = [("preview:", 256), (BIG, crate::jobs::BIG), (CARD_PICTURE, 640), (LARGE, 1280), (FACE, 128)];
        return ours.show(p, size.iter().find(|s| key.starts_with(s.0))?.1);
    }
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(CARD_PICTURE) {
        return image::load(p, 640).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(LARGE) {
        return image::load(p, 1280).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(BACK) {
        return image::load(p, 480).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(k) = key.strip_prefix(KIND) {
        return smooth_platform::downloads::icon(k, SIZE.load(Relaxed).max(48));
    }
    if let Some(url) = key.strip_prefix(COVER) {
        if smooth_core::tube::picture(url) {
            return smooth_platform::tube::cover(url, 300);
        }
        return smooth_platform::spotify::cover(url, 300);
    }
    if let Some((side, url)) = key.strip_prefix(ART).and_then(|k| k.split_once('|')) {
        return smooth_platform::tube::art(url, side.parse().ok()?);
    }
    if let Some(url) = key.strip_prefix(PERSON) {
        return smooth_platform::company::picture(url);
    }
    if let Some((uri, url)) = key.strip_prefix(PIN).and_then(|k| k.split_once('|')) {
        return pinned(&covers(), uri, url, smooth_platform::spotify::picture);
    }
    if key == MINE {
        return Some(mine());
    }
    if key == TUBE {
        return Some(tube());
    }
    if let Some(name) = key.strip_prefix(MARK) {
        let png: &[u8] = match name {
            "logo-white" => include_bytes!("../res/spotify/logo-white.png"),
            "logo-black" => include_bytes!("../res/spotify/logo-black.png"),
            "like-white" => include_bytes!("../res/spotify/like-white.png"),
            "like-black" => include_bytes!("../res/spotify/like-black.png"),
            _ => include_bytes!("../res/spotify/liked.png"),
        };
        return image::decode(png, 320).ok();
    }
    if key == crate::state::SETTINGS {
        return apps::icon(&std::env::current_exe().ok()?.to_string_lossy(), SIZE.load(Relaxed));
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe" && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| apps::icon(key, SIZE.load(Relaxed))).or_else(|| apps::sender_icon(key)).or_else(|| window.and_then(wins::icon))
}

/// A star at dusk, in big pixels.
fn mine() -> Pixels {
    const CELL: u32 = 16;
    const SKY: [[u8; 3]; 5] = [[0x24, 0x2b, 0x52], [0x4a, 0x3f, 0x74], [0x8a, 0x52, 0x80], [0xcf, 0x6d, 0x6c], [0xf0, 0x9c, 0x62]];
    const STAR: [&[u8; 14]; 13] = [
        b"......##......",
        b"......#+......",
        b".....##++.....",
        b".....###+.....",
        b"############++",
        b".##########++.",
        b"..########++..",
        b"...######++...",
        b"...######++...",
        b"..#######+++..",
        b"..####..+++#..",
        b".###......+++.",
        b".#..........+.",
    ];
    let side = 20 * CELL;
    let mut bgra = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side / CELL {
        let row: Vec<u8> = (0..side / CELL)
            .flat_map(|x| {
                let star = y.checked_sub(3).zip(x.checked_sub(3)).and_then(|(y, x)| STAR.get(y as usize)?.get(x as usize));
                let [r, g, b] = match star {
                    Some(b'#') => [0xff, 0xf4, 0xd9],
                    Some(b'+') => [0xf6, 0xd0, 0x92],
                    _ => SKY[(y * 5 / 20) as usize],
                };
                [b, g, r, 255].repeat(CELL as usize)
            })
            .collect();
        (0..CELL).for_each(|_| bgra.extend_from_slice(&row));
    }
    Pixels { w: side, h: side, bgra }
}

/// A red disc, and in white a ring and a triangle.
fn tube() -> Pixels {
    const SIDE: u32 = 96;
    let unit = SIDE as f32 / 24.0;
    // How much of a point lies within a shape, by how far its middle is from the edge.
    let part = |inside: f32| (inside * unit + 0.5).clamp(0.0, 1.0);
    let mut bgra = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for i in 0..SIDE * SIDE {
        let (x, y) = (((i % SIDE) as f32 + 0.5) / unit - 12.0, ((i / SIDE) as f32 + 0.5) / unit - 12.0);
        let r = x.hypot(y);
        let ring = part(7.104 - r).min(part(r - 6.228));
        // Upright on the left, and two sides that meet on the right.
        let slope = (3.816 - x) * 0.5 - y.abs() * 0.866;
        let white = ring.max(part((x + 2.316).min(slope)));
        let (all, red) = (part(12.0 - r), 1.0 - white);
        bgra.extend([255.0 * white * all, 255.0 * white * all, 255.0 * (white + red) * all, 255.0 * all].map(|v| v.round() as u8));
    }
    Pixels { w: SIDE, h: SIDE, bgra }
}

fn covers() -> PathBuf {
    smooth_platform::util::data_dir().join("covers")
}
/// Of a playlist only the picture it has now is kept. If there is no getting at that one, the last one has to do.
fn pinned(dir: &Path, uri: &str, url: &str, get: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Pixels> {
    const SIDE: u32 = 160;
    let id = uri.rsplit(':').next().filter(|_| smooth_core::spotify::uri(uri))?;
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let file = dir.join(format!("{id}-{hash:x}"));
    let read = |p: &Path| image::decode(&std::fs::read(p).ok()?, SIDE).ok();
    if let Some(p) = read(&file) {
        return Some(p);
    }
    let old: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| belongs(p) == Some(id.into())).collect();
    match get(url).and_then(|b| Some((image::decode(&b, SIDE).ok()?, b))) {
        Some((p, bytes)) => {
            let _ = std::fs::create_dir_all(dir);
            if std::fs::write(&file, bytes).is_ok() {
                old.iter().filter(|o| **o != file).for_each(|o| _ = std::fs::remove_file(o));
            }
            Some(p)
        }
        None => old.iter().find_map(|p| read(p)),
    }
}
/// The playlist a file is about.
fn belongs(p: &Path) -> Option<String> {
    Some(p.file_name()?.to_str()?.split_once('-')?.0.to_string())
}
/// Pictures of playlists that are not pinned any more go.
pub fn tidy(pins: &[smooth_core::config::Pin]) {
    for p in std::fs::read_dir(covers()).into_iter().flatten().flatten().map(|e| e.path()) {
        if belongs(&p).is_some_and(|id| !pins.iter().any(|p| p.uri.rsplit(':').next() == Some(&id))) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Nobody answers at that address, and Windows would try for many seconds.
    #[test]
    fn no_question_goes_to_another_computer() {
        let far = r"\\192.0.2.1\share\holiday.png";
        let begun = std::time::Instant::now();
        for of in ["preview:", BIG, CARD_PICTURE, LARGE, FACE] {
            assert!(load(&format!("{of}{far}"), None).is_none());
        }
        assert!(load(far, None).is_some(), "the icon of pictures");
        assert!(begun.elapsed() < std::time::Duration::from_secs(2), "{:?}", begun.elapsed());
    }
    #[test]
    fn the_picture_of_a_pinned_playlist_is_fetched_once() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED).unwrap() };
        let dir = std::env::temp_dir().join(format!("buttersmooth-covers-{}", std::process::id()));
        let asked = std::cell::Cell::new(0);
        let png = |_: &str| {
            asked.set(asked.get() + 1);
            Some(include_bytes!("../res/spotify/liked.png").to_vec())
        };
        let list = "spotify:playlist:abc";
        assert!(pinned(&dir, list, "a", |_| None).is_none());
        assert!(pinned(&dir, list, "a", png).is_some() && pinned(&dir, list, "a", png).is_some());
        assert_eq!(asked.get(), 1, "the second time it is on the disk");
        // A new picture that cannot be had: the old one does.
        assert!(pinned(&dir, list, "b", |_| None).is_some());
        assert!(pinned(&dir, list, "b", png).is_some());
        assert_eq!((asked.get(), std::fs::read_dir(&dir).unwrap().count()), (2, 1), "only one is kept");
        assert!(pinned(&dir, "spotify:playlist:../x", "a", png).is_none(), "no way out of the folder");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
