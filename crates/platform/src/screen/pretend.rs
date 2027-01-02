// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! A desktop that does not exist, for tests and for the stage: a page about a weekend at a lake, and a chat that covers part of it.
use super::*;

const BLUE: u32 = 0x1a2a78;
const PAPER: u32 = 0xf7f6f2;
const DARK: u32 = 0x19191d;

fn colour(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xff) << 16 | rgb & 0xff00 | rgb >> 16)
}
/// The two windows on a screen of that size, in its pixels: the page, and what lies over it.
fn places(m: &Monitor) -> [Area; 2] {
    let of = |x: f32, y: f32, w: f32, h: f32| Area::new((x * m.w as f32) as i32, (y * m.h as f32) as i32, (w * m.w as f32) as i32, (h * m.h as f32) as i32);
    [of(0.04, 0.05, 0.58, 0.72), of(0.53, 0.18, 0.42, 0.63)]
}
/// Its number says which screen and which of the two, and how large that is.
fn number(m: &Monitor, n: usize) -> isize {
    0x5000_0000 + m.id * 2 + n as isize
}
/// What lies over everything else.
pub static OVER: std::sync::Mutex<Vec<Pane>> = std::sync::Mutex::new(vec![]);
static SEEN: std::sync::Mutex<Vec<Monitor>> = std::sync::Mutex::new(vec![]);

pub fn panes(m: &Monitor) -> Vec<Pane> {
    let mut seen = SEEN.lock().unwrap();
    seen.retain(|s| s.id != m.id);
    seen.push(m.clone());
    let [page, chat] = places(m).map(|a| a.offset(m.x, m.y));
    vec![Pane { win: number(m, 1), at: chat, small: false }, Pane { win: number(m, 0), at: page, small: false }]
}
pub fn alone(win: isize) -> Option<Pixels> {
    match HANGS.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {}
        // It answers late, or not at all.
        ms => std::thread::sleep(std::time::Duration::from_millis(ms.unsigned_abs())),
    }
    if HANGS.load(std::sync::atomic::Ordering::Relaxed) < 0 {
        return None;
    }
    let n = (win - 0x5000_0000) as usize;
    let m = SEEN.lock().unwrap().iter().find(|m| m.id == (n / 2) as isize)?.clone();
    let at = places(&m)[n % 2];
    let s = Sheet::new(at.w, at.h).ok()?;
    let own = Area::new(0, 0, at.w, at.h);
    if n.is_multiple_of(2) {
        page(&s, own, m.scale)
    } else {
        chat(&s, own, m.scale)
    }
    Some(s.pixels(own))
}
/// Painted before anybody asks.
static READY: std::sync::Mutex<Vec<(isize, std::sync::Arc<Painted>)>> = std::sync::Mutex::new(vec![]);
struct Painted(std::sync::Mutex<Sheet>);
// Only one thread at a time has it.
unsafe impl Send for Painted {}
unsafe impl Sync for Painted {}
pub fn ready(screens: &[Monitor]) {
    *READY.lock().unwrap() = screens.iter().map(|m| (m.id, std::sync::Arc::new(Painted(std::sync::Mutex::new(paint(m).unwrap()))))).collect();
}
pub fn copy(m: &Monitor, a: Area) -> Result<Pixels> {
    let slow = SLOW.load(Relaxed);
    std::thread::sleep(Duration::from_millis(slow.unsigned_abs()));
    if slow < 0 {
        return Err(Error::empty());
    }
    let from = READY.lock().unwrap().iter().find(|r| r.0 == m.id).map(|r| r.1.clone()).ok_or_else(Error::empty)?;
    let from = from.0.lock().unwrap();
    let s = Sheet::new(a.w, a.h)?;
    unsafe { BitBlt(s.dc, 0, 0, a.w, a.h, Some(from.dc), a.x, a.y, SRCCOPY)? };
    Ok(s.pixels(Area::new(0, 0, a.w, a.h)))
}
pub fn screen(m: &Monitor) -> Result<Pixels> {
    Ok(paint(m)?.pixels(Area::new(0, 0, m.w, m.h)))
}
fn paint(m: &Monitor) -> Result<Sheet> {
    let s = Sheet::new(m.w, m.h)?;
    let all = Area::new(0, 0, m.w, m.h);
    fill(&s, all, BLUE);
    fill(&s, Area::new(m.w / 2, 0, m.w / 2, m.h * 2 / 3), 0x2f55e6);
    let [a, b] = places(m);
    page(&s, a, m.scale);
    chat(&s, b, m.scale);
    for p in OVER.lock().unwrap().iter() {
        fill(&s, p.at.offset(-m.x, -m.y), BLUE);
    }
    Ok(s)
}

fn fill(s: &Sheet, a: Area, rgb: u32) {
    unsafe {
        let b = CreateSolidBrush(colour(rgb));
        FillRect(s.dc, &RECT { left: a.x, top: a.y, right: a.right(), bottom: a.bottom() }, b);
        let _ = DeleteObject(b.into());
    }
}
fn text(s: &Sheet, t: &str, (x, y): (i32, i32), size: f32, rgb: u32) {
    unsafe {
        let f = CreateFontW(-(size as i32), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let was = SelectObject(s.dc, f.into());
        SetBkMode(s.dc, TRANSPARENT);
        SetTextColor(s.dc, colour(rgb));
        let _ = TextOutW(s.dc, x, y, &t.encode_utf16().collect::<Vec<_>>());
        SelectObject(s.dc, was);
        let _ = DeleteObject(f.into());
    }
}
fn page(s: &Sheet, a: Area, k: f32) {
    let px = |v: f32| (v * k) as i32;
    fill(s, a, PAPER);
    fill(s, Area::new(a.x, a.y, a.w, px(30.0)), 0xe6e5e0);
    text(s, "Week-end à Annecy", (a.x + px(14.0), a.y + px(7.0)), 12.0 * k, 0x3c3c42);
    let lake = Area::new(a.x + px(24.0), a.y + px(48.0), a.w - px(48.0), px(146.0));
    for i in 0..lake.h {
        let v = i as f32 / lake.h as f32;
        let c = |from: f32, to: f32| (from + (to - from) * v) as u32;
        fill(s, Area::new(lake.x, lake.y + i, lake.w, 1), c(242.0, 43.0) << 16 | c(167.0, 74.0) << 8 | c(101.0, 120.0));
    }
    text(s, "Deux jours autour du lac", (a.x + px(24.0), a.y + px(208.0)), 22.0 * k, 0x17171a);
    let lines = [
        "Le premier matin, prenez le sentier du port avant",
        "neuf heures : vous aurez la rive pour vous.",
        "La boucle fait 9 km, avec 310 m de montée.",
        "Comptez trois heures avec les pauses.",
        "Le soir, le vieux marché reste ouvert jusqu’à 21 h.",
    ];
    for (n, l) in lines.iter().enumerate() {
        text(s, l, (a.x + px(24.0), a.y + px(246.0 + 25.0 * n as f32)), 14.5 * k, 0x3a3a40);
    }
}
fn chat(s: &Sheet, a: Area, k: f32) {
    let px = |v: f32| (v * k) as i32;
    fill(s, a, DARK);
    fill(s, Area::new(a.x, a.y, a.w, px(30.0)), 0x111114);
    text(s, "Le chalet", (a.x + px(14.0), a.y + px(7.0)), 12.0 * k, 0xc9c9d0);
    let lines =
        [("Camille", "J’ai réservé pour samedi, on arrive vers 16 h."), ("Malo", "Super. Tu as le code du portail ?"), ("Camille", "Oui : 48 21 B"), ("Malo", "Parfait, il vous faut quelque chose ?")];
    for (n, (who, what)) in lines.iter().enumerate() {
        let y = a.y + px(52.0 + 58.0 * n as f32);
        fill(s, Area::new(a.x + px(18.0), y, px(30.0), px(30.0)), if n % 2 == 0 { 0xe09a52 } else { 0x6fb7e8 });
        text(s, who, (a.x + px(60.0), y - px(3.0)), 13.0 * k, 0xf2f2f5);
        text(s, what, (a.x + px(60.0), y + px(15.0)), 14.0 * k, 0xd3d3da);
    }
}
