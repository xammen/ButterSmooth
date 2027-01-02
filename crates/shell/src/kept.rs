// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The bar of the last time, see `smooth_core::kept`: read before the first picture is painted, looked up again when it is
//! there, and written down whenever it has become another one.
use crate::app::{file, App, Tick};
use crate::icons::SIZE;
use crate::state::{State, What};
use crate::views::topic;
use smooth_compose::Bitmap;
use smooth_core::config::{lasting_tray_key, Island};
use smooth_core::kept::{Kept, Picture};
use smooth_core::store::write_atomic;
use smooth_core::writer::DISK;
use smooth_platform::apps;
use smooth_platform::image::Pixels;
use smooth_platform::tray::{redrawn, Icon};
use std::collections::HashSet;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

/// For how long the icons of the notification area may be those of the last time. Their programs send them again at once,
/// one after the other.
const STRAYS: Duration = Duration::from_secs(8);

/// For how many seconds the weather may be that of the last time, until there is news.
const FRESH: i64 = 3 * 3600;

pub type Bar = (Kept, Vec<Pixels>);

fn path() -> std::path::PathBuf {
    file("bar.bin")
}
/// There has been a bar here before.
pub fn is_there() -> bool {
    path().exists()
}
pub fn read() -> Bar {
    let Ok(all) = std::fs::read(path()) else { return Bar::default() };
    let Some((k, px)) = Kept::unpack(&all) else { return Bar::default() };
    let px = k.icons.iter().chain(&k.tray).zip(px).map(|(p, b)| Pixels { w: p.w, h: p.h, bgra: b.to_vec() }).collect();
    (k, px)
}

/// Take it over, as if all of it had been looked up already.
pub fn put(st: &mut State, (k, px): Bar) {
    st.taskbar_pins = k.pins.iter().map(|p| p.id.clone()).collect();
    st.shortcuts = k.pins;
    st.order = k.order;
    st.apps = k.apps.into_iter().map(|[id, name, target]| apps::App { id, name, target, ..Default::default() }).collect();
    st.accounts = k.plans;
    // The town may have been taken away by hand, and tomorrow it is another sky.
    if let Some((at, w)) = k.weather.filter(|w| st.cfg.weather.town.is_some() && (0..FRESH).contains(&(smooth_platform::util::now() - w.0))) {
        (st.weather, st.weather_at) = (Some(w), at);
    }
    let mut px = px.into_iter();
    if k.size > 0 {
        SIZE.store(k.size, Relaxed);
    }
    let mut icons = st.icons.borrow_mut();
    for (p, b) in k.icons.into_iter().zip(&mut px) {
        icons.insert(p.key, Some(Bitmap::new(b.w, b.h, b.bgra)));
    }
    drop(icons);
    st.tray = k.tray.into_iter().zip(px).map(|(p, b)| Icon::kept(lasting_tray_key(p.key), b)).collect();
    show_tray(st);
}
/// The pictures of the notification area go by their place in the list.
pub fn show_tray(st: &State) {
    let mut icons = st.icons.borrow_mut();
    icons.retain(|k, _| !k.starts_with("tray:"));
    for (i, t) in st.tray.iter().enumerate() {
        icons.insert(format!("tray:{i}"), t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone())));
    }
}
/// `now` and, of those before, the ones that nobody has sent again.
pub fn with_strays(now: Vec<Icon>, before: &[Icon]) -> Vec<Icon> {
    let strays: Vec<Icon> = before.iter().filter(|b| b.is_kept() && !now.iter().any(|n| n.pin_key == b.pin_key)).cloned().collect();
    now.into_iter().chain(strays).collect()
}

/// What is in the file, and since when.
#[derive(Default)]
pub struct Written {
    /// What the bar looks like, and the numbers on it.
    bar: Option<u64>,
    numbers: Option<u64>,
    at: Option<Instant>,
}
/// The use of the plans and the weather are other ones every minute, and at the start they are asked for again anyway. They
/// alone are written this often, and before the end.
const NUMBERS: Duration = Duration::from_secs(15 * 60);

fn sum(all: &[u8]) -> u64 {
    all.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}
/// The bar and the numbers: apart, and together as they are written.
fn take(st: &State) -> (u64, u64, Vec<u8>) {
    let icons = st.icons.borrow();
    let mut seen = HashSet::new();
    let on_bar = st.tasks.iter().map(|t| &t.id).chain(st.pins()).map(|id| st.cfg.bar.icons.get(id).unwrap_or(id));
    let icons: Vec<(&String, &Bitmap)> = on_bar.filter(|k| seen.insert(*k)).filter_map(|k| Some((k, &**icons.get(k)?.as_ref()?))).filter(|(_, b)| b.w.max(b.h) <= 256).collect();
    let tray: Vec<(&String, &Pixels)> = st
        .cfg
        .bar
        .tray_pins
        .iter()
        .filter_map(|key| st.tray.iter().find(|t| t.available() && t.pin_key == *key))
        .filter_map(|t| Some((&t.pin_key, &**t.image.as_ref()?)))
        .filter(|(_, p)| p.w.max(p.h) <= 256)
        .collect();
    let mut k = Kept {
        size: SIZE.load(Relaxed),
        pins: st.shortcuts.clone(),
        order: st.order.clone(),
        apps: st.apps.iter().map(|a| [a.id.clone(), a.name.clone(), a.target.clone()]).collect(),
        plans: vec![],
        weather: None,
        icons: icons.iter().map(|(k, b)| Picture { key: k.to_string(), w: b.w, h: b.h }).collect(),
        tray: tray.iter().map(|(k, p)| Picture { key: k.to_string(), w: p.w, h: p.h }).collect(),
    };
    let px: Vec<&[u8]> = icons.iter().map(|i| &i.1.bgra[..]).chain(tray.iter().map(|t| &t.1.bgra[..])).collect();
    // An icon of the notification area may be a clock or a meter, so its picture is one of the numbers.
    let bar = sum(&k.pack(&px[..icons.len()]));
    (k.plans, k.weather) = (st.accounts.clone(), st.weather.clone().map(|w| (st.weather_at, w)));
    let all = k.pack(&px);
    (bar, sum(&all), all)
}

impl App {
    /// The bar has changed. That is written down once it has been quiet for a while.
    pub fn keep_soon(&mut self) {
        self.after(Tick::Keep, 20_000);
    }
    /// The disk is only bothered if it is another one than what is there.
    pub fn keep_bar(&mut self) {
        if let Some(all) = self.news_of_bar(false) {
            DISK.put(path(), move || write_atomic(&path(), &all));
        }
    }
    /// Before the program ends, if something was still waiting to be written.
    pub fn keep_bar_now(&mut self) {
        if !self.waiting(Tick::Keep) {
            return;
        }
        if let Some(all) = self.news_of_bar(true) {
            DISK.put(path(), move || write_atomic(&path(), &all));
        }
    }
    fn news_of_bar(&mut self, last: bool) -> Option<Vec<u8>> {
        let (bar, numbers, all) = take(&self.st);
        if self.kept.numbers == Some(numbers) {
            return None;
        }
        let rest = self.kept.at.map_or(Duration::ZERO, |t| NUMBERS.saturating_sub(t.elapsed()));
        if !last && self.kept.bar == Some(bar) && !rest.is_zero() {
            self.after(Tick::Keep, rest.as_millis() as u64 + 1);
            return None;
        }
        self.kept = Written { bar: Some(bar), numbers: Some(numbers), at: Some(Instant::now()) };
        Some(all)
    }
    /// Look up everything again that was there from the last time.
    pub fn check_kept(&mut self) {
        let keys: Vec<String> = self.st.icons.borrow().keys().filter(|k| !k.starts_with("tray:")).cloned().collect();
        for k in keys {
            let window = self.st.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
            self.to.loader.load(k, window);
        }
        if self.st.tray.iter().any(Icon::is_kept) {
            self.after(Tick::Strays, STRAYS.as_millis() as u64);
        }
    }
    /// The programs in the notification area have sent something new.
    pub fn take_tray(&mut self, mut icons: Vec<Icon>) {
        // Without words of its own, an icon goes by the name of its program. Looked up here, so that no program waits for it.
        for i in icons.iter_mut().filter(|i| i.available() && i.tip.trim().is_empty()) {
            let id = self.st.app_of(smooth_platform::util::process_path(smooth_platform::tray::owner_pid(i)).unwrap_or_default());
            i.tip = self.st.app_name(&id);
        }
        let now = with_strays(icons, &self.st.tray);
        let Some(all) = redrawn(&self.st.tray, &now) else {
            self.st.tray = now;
            show_tray(&self.st);
            self.dirty |= topic::TRAY;
            return;
        };
        let (bar, there) = (&self.st.cfg.bar, self.in_sight(Island::Tray));
        let pinned = |t: &Icon| there && bar.tray_pins.contains(&t.pin_key);
        let seen = matches!(self.panel(), Some(What::Quick(_))) || all.iter().any(|i| pinned(&now[*i]));
        // Where only the words are others, the picture is still the same.
        for i in all.into_iter().filter(|i| now[*i].image != self.st.tray[*i].image) {
            let picture = now[i].image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
            self.st.icons.borrow_mut().insert(format!("tray:{i}"), picture);
        }
        self.st.tray = now;
        if seen {
            self.again |= topic::TRAY;
        }
    }
    /// Those that can be seen are kept up to date more often than the others.
    pub fn watch_tray(&mut self) {
        let (on, bar) = (self.visible && !self.game, &self.st.cfg.bar);
        let all = on && matches!(self.panel(), Some(What::Quick(_)));
        let pins: &[String] = if self.in_sight(Island::Tray) { &bar.tray_pins } else { &[] };
        if self.tray_sight.as_ref().is_none_or(|s| s.0 != all || s.1 != pins) {
            smooth_platform::tray::in_sight(all, pins);
            self.tray_sight = Some((all, pins.to_vec()));
        }
    }
    /// Whoever has not sent its icon by now is not running.
    pub fn drop_strays(&mut self) {
        if self.st.tray.iter().any(Icon::is_kept) {
            self.st.tray.retain(|t| !t.is_kept());
            show_tray(&self.st);
            self.dirty |= topic::TRAY;
        }
    }
}

/// Whether this picture says anything new.
pub fn same(was: Option<&Bitmap>, now: &Option<Pixels>) -> bool {
    match (was, now) {
        (Some(a), Some(b)) => (a.w, a.h) == (b.w, b.h) && a.bgra == b.bgra,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_icon_stays_until_its_program_has_sent_it_again() {
        let p = |v| Pixels { w: 1, h: 1, bgra: vec![v; 4] };
        let old = [Icon::kept("a".into(), p(1)), Icon::kept("b".into(), p(2))];
        let mut a = Icon::kept("a".into(), p(3));
        a.hwnd = 5;
        let all = with_strays(vec![a.clone()], &old);
        assert_eq!(all.iter().map(|i| (i.pin_key.as_str(), i.is_kept())).collect::<Vec<_>>(), [("a", false), ("b", true)]);
        // One that was sent and is gone now does not come back.
        assert_eq!(with_strays(vec![], &[a]), []);
        assert!(all.iter().all(Icon::available));
    }
}
