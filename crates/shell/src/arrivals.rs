// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Finished downloads as a parcel at the end of the bar: which bar, when it waits and when its time runs, and what can be done with it.
//! `core::arrivals` knows which files count, `overlay/arrivals.rs` how the list over the parcel moves, and `views/arrivals.rs` what
//! they look like. In the bar the parcel is `Island::Parcel`.
use crate::app::{App, Tick};
use crate::clips::Taking;
use crate::icons::FACE;
use crate::overlay::Slot;
use crate::state::*;
use crate::take::{self, Load};
use crate::ui::{Ctx, Ui};
use crate::views::{self, topic};
use crate::win;
use smooth_compose::Bitmap;
use smooth_core::arrivals::{picture, plain, Face, Shelf, ROW};
use smooth_core::browsers::fetches;
use smooth_core::coming::{far, Coming, Far, Whole};
use smooth_core::config::{Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::progress::{of, Load as Says};
use smooth_core::stash::StashKind;
use smooth_core::tips::Tip;
use smooth_platform::downloads::{self, News};
use smooth_platform::util;
use std::time::{Duration, Instant};

/// In `Spot::take`, what is a download and not something copied.
pub const TAKE: u64 = 1 << 62;
/// Whoever only passes by does not want the list. And it stays that long without the pointer.
const OPENS: u64 = 90;
const CLOSES: u64 = 220;

mod way;
pub use way::Way;

#[derive(Default)]
pub struct Arrivals {
    pub shelf: Shelf,
    /// The screen whose bar has the parcel.
    pub on: Option<isize>,
    /// The list over it is open.
    pub open: bool,
    /// How far its lines are turned.
    pub turned: f32,
    /// Where the middle of the parcel stays while it is.
    pub still: Option<f32>,
    /// The one on its way into another program.
    pub held: Option<u64>,
    /// The one that nobody took, and where it was let go of.
    pub back: Option<(u64, (i32, i32))>,
    /// A bar that hides itself looks out for so long.
    pub sign: Option<Instant>,
    /// Something has come that nobody was told of yet.
    fresh: bool,
    /// Those that are still on their way, as the folder tells, and how far all of them are.
    pub coming: Vec<Coming>,
    pub far: Option<Far>,
    whole: Whole,
    /// What the parcel shows of them, which is always a little behind, and how many there have been.
    pub way: Option<Way>,
    ways: u32,
    /// The one that came last was seen on its way.
    melts: bool,
}
impl Arrivals {
    /// Those that lie there, the newest first.
    pub fn shown(&self) -> Vec<u64> {
        self.shelf.items.iter().map(|a| a.id).filter(|id| self.held != Some(*id)).collect()
    }
    /// Is there anything for the parcel to show?
    pub fn any(&self) -> bool {
        !self.shelf.items.is_empty() || self.way.is_some()
    }
    /// Those over the parcel, the nearest first: what it shows itself is not there twice.
    pub fn above(&self) -> Vec<u64> {
        self.shown().into_iter().skip(self.way.as_ref().is_none_or(|w| w.ends.is_some()) as usize).collect()
    }
    /// The one the parcel shows. If the last of them is on the pointer, its place is kept.
    pub fn newest(&self) -> Option<u64> {
        self.shown().first().copied().or(self.held)
    }
}

/// What somebody does with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arriving {
    Open(u64),
    Copy(u64),
    /// Away from here. The file stays where it is.
    Hide(u64),
    Bin(u64),
    Clear,
    Folder,
}

/// What is dragged, if it is a download.
fn download(take: u64) -> Option<u64> {
    (take != crate::adding::BLOCK && take & TAKE != 0).then_some(take & !TAKE)
}
fn stay(st: &State) -> Option<Duration> {
    Some(st.cfg.alerts.downloads_seconds).filter(|s| *s > 0).map(|s| Duration::from_secs(s as u64))
}

impl App {
    /// Listen to the folder, or no longer. An automatic check only does with a folder of its own.
    pub fn watch_downloads(&mut self) {
        let on = self.st.cfg.alerts.downloads && (!self.run.hands_off || std::env::var_os("SMOOTH_DOWNLOADS").is_some());
        if !on || !self.st.cfg.alerts.downloads_coming {
            self.st.arrivals.coming.clear();
            self.further();
        }
        if !on {
            self.downloads = None;
            if !self.st.arrivals.shelf.items.is_empty() {
                self.arrival(Arriving::Clear);
            }
        } else if self.downloads.is_none() {
            self.downloads = downloads::watch(self.link.post(crate::jobs::Msg::Download), self.st.cfg.alerts.downloads_coming);
        }
    }
    /// Another time was chosen.
    pub fn downloads_stay(&mut self) {
        let t = stay(&self.st);
        self.st.arrivals.shelf.stay(t, Instant::now());
        self.dirty |= topic::PLACES;
    }
    pub fn downloaded(&mut self, n: News) {
        if self.downloads.is_none() && !self.run.hands_off {
            return;
        }
        match n {
            News::Found { path, bytes, site, near } => {
                let name = path.rsplit('\\').next().unwrap_or_default().to_string();
                let face = match () {
                    _ if downloads::risky(&name) => Face::Risky,
                    _ if near && picture(&name, bytes) => Face::Picture,
                    _ => Face::Kind,
                };
                let t = stay(&self.st);
                let id = self.st.arrivals.shelf.put(path, bytes, site, face, t, Instant::now());
                self.st.arrivals.fresh = true;
                // It takes the place of the one that was on its way.
                self.st.arrivals.melts = false;
                self.st.arrivals.coming.retain(|c| c.name.as_deref() != Some(&*plain(&name)));
                if self.st.arrivals.coming.is_empty() {
                    self.arrives(id);
                }
                self.further();
                self.tip_arrives();
                if !self.quiet() && !self.locked && !self.game {
                    crate::uia::announce(self, &tr("Downloaded: {}").replace("{}", &plain(&name)));
                }
            }
            News::Coming(all) => {
                if all.len() != self.st.arrivals.coming.len() {
                    self.st.arrivals.whole.again();
                }
                self.st.arrivals.coming = all;
                return self.further();
            }
            News::Moved(folder, m) => {
                if !self.st.arrivals.shelf.moved(&folder, &m) {
                    return;
                }
            }
        }
        self.arrivals_changed();
    }
    /// What the only browser that fetches something says of it. With two of them nobody knows which one this is about.
    fn fetching(&self) -> Option<Says> {
        let mut all: Vec<(&str, Says)> = vec![];
        for w in self.st.wins.iter().filter(|w| fetches(&w.exe)) {
            all.extend(self.st.loads.get(&w.hwnd).map(|l| (&*w.exe, *l)));
        }
        let one = all.iter().all(|a| a.0 == all[0].0);
        of(all.iter().map(|a| a.1)).filter(|_| one)
    }
    /// The folder or the browser has said something new about what is on its way.
    pub fn further(&mut self) {
        let load = self.fetching();
        let a = &mut self.st.arrivals;
        if a.far.is_none() && a.coming.is_empty() {
            return;
        }
        let far = far(&a.coming, load, &mut a.whole);
        if a.far == far {
            return;
        }
        a.far.clone_from(&far);
        let closes = !a.coming.is_empty() && a.coming.iter().all(|c| c.ends);
        self.on_the_way(far, closes);
    }
    fn arrivals_changed(&mut self) {
        let faces: Vec<String> = self.st.arrivals.shelf.items.iter().map(|a| format!("{FACE}{}", a.path)).collect();
        let was = std::mem::replace(&mut self.arrival_faces, faces);
        let now = &self.arrival_faces;
        self.st.icons.borrow_mut().retain(|k, _| !was.contains(k) || now.contains(k));
        self.dirty |= topic::PLACES | topic::ICONS;
    }
    pub fn arrival(&mut self, a: Arriving) {
        let path = |a: &App, id| a.st.arrivals.shelf.get(id).map(|a| a.path.clone());
        match a {
            Arriving::Open(id) => {
                let Some(p) = path(self, id) else { return };
                self.expect();
                self.close(false);
                if !self.run.hands_off {
                    util::thread("open", move || _ = util::open(&p));
                }
            }
            Arriving::Copy(id) => {
                if let Some(p) = path(self, id) {
                    self.copy_kind(StashKind::Files(vec![p]), false);
                }
            }
            Arriving::Hide(id) => {
                self.st.arrivals.shelf.take(id);
                self.arrivals_changed();
            }
            // It goes from here once the folder says that it has gone from there: Windows may ask first.
            Arriving::Bin(id) => {
                if let Some(p) = path(self, id).filter(|_| !self.run.hands_off) {
                    util::thread("bin", move || _ = downloads::throw_away(&p));
                }
            }
            Arriving::Clear => {
                self.st.arrivals.shelf.items.clear();
                self.arrivals_changed();
            }
            Arriving::Folder => {
                let Some(p) = downloads::folder().filter(|_| !self.run.hands_off) else { return };
                self.expect();
                util::thread("open", move || _ = util::open(&p.to_string_lossy()));
            }
        }
    }

    // Where and when.

    /// The menu of one of them is open. The list stays for it.
    fn arrival_menu(&self) -> bool {
        matches!(self.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::Arrival(_))))
    }
    fn at_arrivals(&self) -> bool {
        matches!(self.hover, Some((_, Slot::Arrival(_) | Slot::Bar(Island::Parcel), _)))
    }
    /// Is the pointer in the bar of this screen? Then nothing in it may move away from under it.
    pub fn in_the_bar(&self, id: isize) -> bool {
        let Some(s) = self.screen(id) else { return false };
        matches!(self.hover, Some((w, Slot::Bar(_), _)) if w == s.input)
    }
    /// Which bar has the parcel.
    pub fn place_arrivals(&mut self) {
        let free = |id: isize| !self.covered.contains(&id);
        let busy = self.locked || self.game || !self.visible || self.coming.is_some() || self.first.is_some() || self.on_tour() || !self.st.arrivals.any();
        let on = (!busy)
            .then(|| {
                let there = |id: &isize| self.screens.iter().any(|s| s.m.id == *id);
                // It does not follow the pointer about.
                if let Some(id) = self.st.arrivals.on.filter(there) {
                    return Some(id).filter(|id| free(*id));
                }
                let (x, y) = self.pointer();
                let here = util::monitor_at(x, y);
                // Whoever watches a film sees it afterwards.
                let id = if there(&here) || !free(here) { here } else { self.st.monitor };
                Some(id).filter(|id| there(id) && free(*id) && !self.in_the_bar(*id))
            })
            .flatten();
        let (quiet, secs) = (self.quiet(), Duration::from_secs(self.st.cfg.alerts.seconds as u64));
        let a = &mut self.st.arrivals;
        a.open &= on.is_some();
        a.still = a.still.filter(|_| a.open);
        if a.on != on {
            a.on = on;
            self.dirty |= topic::PLACES;
            // The numbers were not counted where nobody saw them.
            self.glides(true);
        }
        self.way_holds();
        let a = &mut self.st.arrivals;
        if on.is_some() && std::mem::take(&mut a.fresh) && !quiet {
            a.sign = Some(Instant::now() + secs);
            // One more in a parcel that is there already. A new one comes with a movement of its own.
            // Nor does one that was there on its way.
            if !self.st.arrivals.melts {
                self.screens.iter().filter(|s| Some(s.m.id) == on).for_each(|s| s.land(Island::Parcel, self.motion));
            }
        }
        if self.st.arrivals.open && !self.at_arrivals() && !self.arrival_menu() && !self.waiting(Tick::Fan) {
            self.after(Tick::Fan, CLOSES);
        }
    }
    /// Is that worth coming out for, if this bar hides itself?
    pub fn arrival_news(&self, id: isize) -> bool {
        let a = &self.st.arrivals;
        a.on == Some(id) && (a.open || self.st.tip == Some(Tip::Take) || a.held.is_some() || a.back.is_some() || a.sign.is_some_and(|t| t > Instant::now()))
    }
    /// The pointer is on something else now.
    pub fn over_arrivals(&mut self) {
        let at = self.at_arrivals();
        if at == self.st.arrivals.open {
            self.cancel(Tick::Fan);
        } else if !self.waiting(Tick::Fan) || at {
            self.later(Tick::Fan, if at { OPENS } else { CLOSES });
        }
        if self.st.arrivals.on.is_none() && self.st.arrivals.any() {
            self.place_arrivals();
        }
        self.run_arrivals();
    }
    pub fn fan_arrivals(&mut self) {
        let open = self.st.arrivals.on.is_some() && self.taking.is_none() && !self.st.arrivals.above().is_empty() && (self.at_arrivals() || self.arrival_menu());
        if self.st.arrivals.open != open {
            // The list has the place of the tip.
            self.tip_over();
            let at = self.st.arrivals.on.and_then(|id| self.screen(id)?.surface(Slot::Bar(Island::Parcel)).map(|s| s.rect.cx()));
            (self.st.arrivals.open, self.st.arrivals.still) = (open, at.filter(|_| open));
            if open {
                self.st.arrivals.turned = 0.0;
            }
            self.dirty |= topic::PLACES;
        }
    }
    /// The wheel over the list goes on in it.
    pub fn turn_arrivals(&mut self, n: usize, slot: Slot, delta: f32) -> bool {
        let Slot::Arrival(_) = slot else { return false };
        let most = self.screens[n].arrivals_beyond();
        // As in any list: up brings what is above, and that is further on when the bar is at the bottom.
        let on = if self.st.cfg.bar.edge == Edge::Bottom { delta } else { -delta };
        let to = (self.st.arrivals.turned + on * 2.0 * ROW).clamp(0.0, most);
        if to != self.st.arrivals.turned {
            self.st.arrivals.turned = to;
            self.dirty |= topic::PLACES;
        }
        true
    }
    /// Everything is painted.
    pub fn time_arrivals(&mut self) {
        self.st.arrivals.back = None;
        self.under_the_pointer();
        self.run_arrivals();
    }
    /// Does their time run, and until when?
    fn run_arrivals(&mut self) {
        let quiet = self.quiet();
        let runs = self.st.arrivals.on.is_some_and(|id| {
            // Quietly a bar that hides itself says nothing, so nothing may go before somebody has seen it.
            let seen = !quiet || self.screen(id).is_some_and(|s| s.shows(Island::Parcel));
            seen && self.st.parcel_on(id) && !self.in_the_bar(id)
        });
        let runs = runs && !self.at_arrivals() && !self.arrival_menu();
        let a = &mut self.st.arrivals;
        a.shelf.run(runs && !a.open && a.held.is_none(), Instant::now());
        self.cancel(Tick::Arrivals);
        if let Some(t) = self.st.arrivals.shelf.due() {
            self.at(Tick::Arrivals, t);
        }
    }
    /// The one it was on has gone, and another may have come to its place.
    fn under_the_pointer(&mut self) {
        let Some((w, slot @ (Slot::Arrival(_) | Slot::Bar(Island::Parcel)), _)) = self.hover else { return };
        let Some(n) = self.screens.iter().position(|s| s.input == w) else { return };
        if self.screens[n].surface(slot).is_none() && matches!(self.grab, crate::input::Grab::None) {
            let at = self.pointer.filter(|p| p.0 == w).map(|p| (p.1, p.2));
            self.hover = None;
            self.point(n, at);
            self.over_arrivals();
        }
    }
    pub fn sweep_arrivals(&mut self) {
        if self.st.arrivals.shelf.sweep(Instant::now()) {
            self.arrivals_changed();
        } else {
            self.run_arrivals();
        }
    }

    // Dragging one into another program.

    /// `false`: that is something else.
    pub fn take_arrival(&mut self, take: u64, scale: f32) -> bool {
        let Some(id) = download(take) else { return false };
        let Some(a) = self.st.arrivals.shelf.get(id).cloned() else { return true };
        self.tip_known(Tip::Take);
        let (w, h) = views::arrivals::HELD;
        let px = |v: f32| (v * scale).ceil() as u32;
        self.st.arrivals.held = Some(id);
        (self.st.arrivals.open, self.st.arrivals.still) = (false, None);
        // Its line hangs on the pointer, without the cross.
        let (st, monitor) = (&self.st, self.st.monitor);
        let drawn = self.gfx.offscreen(px(w), px(h), scale, |p| {
            let mut ui = Ui::new(p, st, Ctx { docked: false, apps: 0, monitor, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false });
            views::arrivals::held(&mut ui, id);
            ui.out = Default::default();
        });
        let Ok(bgra) = drawn else {
            self.st.arrivals.held = None;
            return true;
        };
        win::capture(None);
        self.taking = Some(Taking::new(take, Bitmap::new(px(w), px(h), bgra), (w, h), self.pointer()));
        self.dirty |= topic::PLACES;
        self.aside();
        self.hang();
        // A check says itself how it ended.
        if !cfg!(test) && (self.run.hands_off || !take::start(&self.link, Load::Own(vec![a.path]))) {
            self.taken(false);
        }
        true
    }
    /// It was let go of: gone, or back to where it was.
    pub fn arrival_taken(&mut self, take: u64, yes: bool) -> bool {
        let Some(id) = download(take) else { return false };
        self.st.arrivals.held = None;
        if yes {
            self.st.arrivals.shelf.take(id);
        } else {
            self.st.arrivals.back = Some((id, self.pointer()));
        }
        self.arrivals_changed();
        true
    }
}
