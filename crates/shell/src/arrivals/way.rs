// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the parcel shows while a download is on its way, and until it has arrived. That is not what was heard of it last: the butter glides
//! after that, the number goes with the butter, and the file takes its place only once the light has got there.
use crate::app::{App, Tick};
use crate::views::topic;
use smooth_compose::butter::REACHES;
use smooth_core::coming::Far;
use smooth_core::progress::Kind;
use smooth_motion::glide::Glide;
use std::time::{Duration, Instant};

/// A browser takes its number away a moment before the file is there. Only when it has said nothing for so long, nobody knows any more.
const SILENT: Duration = Duration::from_millis(1500);

pub struct Way {
    /// Another one has another number, and butter of its own.
    pub nr: u32,
    pub far: Far,
    /// Somebody can say how far it is.
    pub known: bool,
    /// Since when nobody says so any more.
    silent: Option<Instant>,
    pub glide: Glide,
    /// The whole number for where the butter is.
    pub said: u8,
    /// It has turned out as this one, which is shown afterwards.
    pub ends: Option<u64>,
    /// The butter was there, and sinks.
    pub over: Option<Instant>,
}
impl Way {
    pub fn new(nr: u32, far: Far, still: bool) -> Way {
        Way { nr, known: far.part.is_some(), silent: None, far, glide: Glide::new(still), said: 0, ends: None, over: None }
    }
    /// `closes`: all of them have their names already, and it is only a moment. That is no news about how far it was.
    fn hear(&mut self, far: Far, closes: bool, now: Instant) {
        self.known |= far.part.is_some() && !closes;
        self.silent = self.silent.or(Some(now)).filter(|_| self.known && far.part.is_none());
        self.far = far;
        if let Some(p) = self.far.part.filter(|_| self.known) {
            self.glide.tell(now, p);
        }
    }
    /// Nobody has known for a while.
    fn forget(&mut self, now: Instant) -> bool {
        let over = self.ends.is_none() && self.silent.is_some_and(|t| now >= t + SILENT);
        if over {
            (self.known, self.silent) = (false, None);
            self.glide.tell(now, 0.0);
        }
        over
    }
    pub fn held(&self) -> bool {
        self.far.kind != Kind::Running
    }
}

impl App {
    /// Something new was heard of those that are on their way, or nothing is left of them.
    pub(super) fn on_the_way(&mut self, far: Option<Far>, closes: bool) {
        let (now, still, a) = (Instant::now(), self.motion.reduced, &mut self.st.arrivals);
        let look = |w: &Way| (w.nr, w.far.name.clone(), w.far.files, w.far.kind);
        let was = a.way.as_ref().map(look);
        match (&mut a.way, far) {
            (Some(w), None) if w.ends.is_some() => return,
            (w, None) => *w = None,
            (Some(w), Some(f)) if w.ends.is_none() => w.hear(f, closes, now),
            (w, Some(f)) => {
                a.ways += 1;
                let mut new = Way::new(a.ways, f.clone(), still);
                new.hear(f, closes, now);
                (*w, a.melts) = (Some(new), false);
            }
        }
        // Only how far it is: that is one movement in the parcel, and nothing else in the bar.
        if was != a.way.as_ref().map(look) {
            self.dirty |= topic::PLACES;
        }
        self.glides(true);
    }
    /// The one that was on its way is there, as `id`.
    pub(super) fn arrives(&mut self, id: u64) {
        let now = Instant::now();
        // Where nobody sees it, or without movement, it is simply there.
        let seen = self.st.arrivals.on.is_some() && !self.motion.reduced;
        let a = &mut self.st.arrivals;
        a.melts = a.way.is_some();
        match &mut a.way {
            // That one has ended already, and this is one more.
            Some(w) if seen && w.ends.is_none() => {
                w.ends = Some(id);
                // It may have been waiting, or have failed at first.
                w.far.kind = Kind::Running;
                w.glide.finish(now);
            }
            w => *w = None,
        }
        self.dirty |= topic::PLACES;
        self.glides(true);
    }
    /// What the parcel shows goes on. `new`: something else about it is new as well.
    pub fn glides(&mut self, new: bool) {
        self.cancel(Tick::Glide);
        let (now, quiet) = (Instant::now(), self.quiet());
        let a = &mut self.st.arrivals;
        let Some(w) = &mut a.way else { return };
        let (was, new) = ((w.glide.surges, w.said, w.over), w.forget(now) || new);
        w.glide.run(now);
        w.said = w.glide.percent(now);
        if w.ends.is_some() && w.over.is_none() && w.glide.there(now) {
            w.over = Some(now);
        }
        if w.over.is_some_and(|o| now >= o + REACHES) {
            a.way = None;
            self.dirty |= topic::PLACES;
            return;
        }
        // Nobody reads a number that is not there.
        let next = w.over.map(|o| o + REACHES).or_else(|| {
            let silent = w.silent.filter(|_| w.ends.is_none()).map(|t| t + SILENT);
            w.glide.next(now, w.known && a.on.is_some() && !quiet).into_iter().chain(silent).min()
        });
        let (moved, counted) = (new || was.0 != w.glide.surges || was.2 != w.over, was.1 != w.said && w.known);
        if let Some(t) = next {
            self.at(Tick::Glide, t);
        }
        // Whoever paints the bar anyway paints this as well.
        if (moved || counted) && self.dirty & topic::PLACES == 0 {
            let (st, motion) = (&self.st, self.motion);
            if self.screens.iter_mut().any(|s| if moved { s.further(st, motion) } else { s.count(st, motion) }.is_err()) {
                self.dirty = topic::ALL;
            }
        }
    }
    /// The end is about one that is not there any more, or in somebody's hand: then it is not told.
    pub(super) fn way_holds(&mut self) {
        let a = &mut self.st.arrivals;
        let Some(id) = a.way.as_ref().and_then(|w| w.ends) else { return };
        if a.on.is_none() || a.held.is_some() || a.newest() != Some(id) {
            a.way = None;
            self.dirty |= topic::PLACES;
            self.cancel(Tick::Glide);
        }
    }
}
