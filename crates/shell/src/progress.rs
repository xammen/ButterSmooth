// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How far programs are: the dot under the icon of an app becomes a line that fills. The numbers come from `platform/tray.rs`, the rules
//! are in `core/progress.rs`, and the compositor moves it (`compose/progress.rs`).
use crate::app::{App, Tick};
use crate::state::{State, What};
use crate::views::topic;
use smooth_compose::painter::Painter;
use smooth_compose::progress::Look;
use smooth_core::color::Palette;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::progress::{cuts, ended, of, Kind, Load};
use smooth_core::{rect, Rect};
use std::time::{Duration, Instant};

/// How long a line that is full is seen before it draws together.
const STAYS: Duration = Duration::from_millis(900);

/// As long as the icon is wide, but not longer than its place allows.
pub fn width(st: &State) -> f32 {
    st.cfg.bar.icon_size.clamp(20.0, 32.0)
}
pub fn look(c: &Palette, l: Load) -> Look {
    let part = l.percent as f32 / 100.0;
    let (fill, full) = match l.kind {
        Kind::Busy => (c.accent, None),
        Kind::Running => (c.accent, Some(part)),
        Kind::Done => (c.good, Some(1.0)),
        Kind::Paused => (c.dim, Some(part)),
        // Its shape says what is wrong, and that has to be seen however early it happened.
        Kind::Failed => (c.bad, Some(1.0)),
    };
    Look { strokes: cuts(l.kind), full, track: c.track, fill }
}
/// Where nothing moves.
pub fn paint(p: &Painter, c: &Palette, l: Load, r: Rect) {
    let look = look(c, l);
    let (from, to) = look.full.map_or((0.29, 0.71), |v| (0.0, if v > 0.0 { v.max(r.h / r.w) } else { 0.0 }));
    for (a, b) in look.strokes.into_iter().filter(|s| s.1 > s.0) {
        p.fill(rect(r.x + a * r.w, r.y, (b - a) * r.w, r.h), r.h / 2.0, look.track);
        let (a, b) = (a.max(from), b.min(to));
        if b > a {
            p.fill(rect(r.x + a * r.w, r.y, (b - a) * r.w, r.h), (r.h / 2.0).min((b - a) * r.w / 2.0), look.fill);
        }
    }
}
/// For those who cannot see it.
pub fn said(l: Load) -> String {
    let percent = crate::views::bar::percent(l.percent as f32 / 100.0);
    match l.kind {
        Kind::Busy => tr("in progress").into(),
        Kind::Running => percent,
        Kind::Done => tr("finished").into(),
        Kind::Paused => tr("paused at {}").replace("{}", &percent),
        Kind::Failed => tr("stopped by an error at {}").replace("{}", &percent),
    }
}

impl App {
    /// Programs are further than before, or windows have gone that were. `done`: windows that came to a good end since the last time.
    pub fn progress(&mut self, done: &[isize]) {
        let st = &mut self.st;
        let now = |t: &smooth_core::tasks::Task| of(t.windows.iter().filter_map(|w| st.loads.get(w)).copied());
        let loads: std::collections::HashMap<_, _> = st.tasks.iter().filter_map(|t| Some((t.id.clone(), now(t)?))).collect();
        let was = std::mem::replace(&mut self.far_along, loads);
        let well = |t: &&smooth_core::tasks::Task| {
            let now = self.far_along.get(&t.id).copied();
            now.is_none() && !t.windows.is_empty() && (ended(was.get(&t.id).copied(), now) || t.windows.iter().any(|w| done.contains(w)))
        };
        let new: Vec<String> = st.tasks.iter().filter(well).map(|t| t.id.clone()).collect();
        let shown = st.finished.len();
        st.finished.retain(|id, _| !self.far_along.contains_key(id));
        let other = !new.is_empty() || shown != st.finished.len() || was != self.far_along;
        if !new.is_empty() {
            st.finished.extend(new.into_iter().map(|id| (id, Instant::now() + STAYS)));
            self.later(Tick::Finished, STAYS.as_millis() as u64 + 5);
        }
        if other {
            self.show_progress();
        }
    }
    /// What was full has been seen.
    pub fn finished(&mut self) {
        self.cancel(Tick::Finished);
        let now = Instant::now();
        self.st.finished.retain(|_, t| *t > now);
        if let Some(t) = self.st.finished.values().min() {
            self.at(Tick::Finished, *t);
        }
        self.show_progress();
    }
    fn show_progress(&mut self) {
        if self.dirty & topic::APPS != 0 {
            // It is painted anyway.
            return;
        }
        if matches!(self.panel(), Some(What::Widget(Island::Apps))) {
            self.dirty |= topic::APPS;
            return;
        }
        if self.screens.iter_mut().any(|s| s.progress(&self.st, self.motion).is_err()) {
            self.dirty = topic::ALL;
            return;
        }
        crate::uia::publish(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use smooth_core::tasks::Task;

    #[test]
    fn a_name_says_how_far_it_is() {
        smooth_core::i18n::set_language("en");
        let says = |kind, percent| said(Load { kind, percent });
        assert_eq!([says(Kind::Running, 40), says(Kind::Paused, 40), says(Kind::Busy, 0), says(Kind::Done, 100)], ["40%", "paused at 40%", "in progress", "finished"]);
        assert_eq!(says(Kind::Failed, 7), "stopped by an error at 7%");
    }
    /// Two windows of one app and one of another, from the messages to what is on the bar, and nothing stays behind.
    #[test]
    #[ignore = "needs a desktop"]
    fn an_app_goes_from_its_beginning_to_its_end() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = crate::bench::stage();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(300);
        a.st.tasks = vec![Task { id: "a".into(), windows: vec![1, 2], pinned: false }, Task { id: "b".into(), windows: vec![3], pinned: true }];
        let hear = |a: &mut App, all: &[(isize, Kind, u8)], done: &[isize]| {
            a.st.loads = all.iter().map(|(w, kind, percent)| (*w, Load { kind: *kind, percent: *percent })).collect();
            a.progress(done);
        };
        let shows = |a: &App, n: usize| a.st.load(&a.st.tasks[n]);
        hear(&mut a, &[(1, Kind::Running, 80), (2, Kind::Running, 30), (3, Kind::Failed, 10)], &[]);
        assert_eq!((shows(&a, 0), shows(&a, 1)), (Some(Load { kind: Kind::Running, percent: 30 }), Some(Load { kind: Kind::Failed, percent: 10 })));
        // One of two is done: the app is not.
        hear(&mut a, &[(2, Kind::Running, 100)], &[1]);
        assert!(a.st.finished.is_empty() && shows(&a, 1).is_none(), "an error that is over is no good end");
        hear(&mut a, &[], &[2]);
        assert_eq!(shows(&a, 0), Some(Load::DONE));
        // It begins again before the line has gone.
        hear(&mut a, &[(1, Kind::Running, 1)], &[]);
        assert_eq!(shows(&a, 0), Some(Load { kind: Kind::Running, percent: 1 }));
        hear(&mut a, &[], &[1]);
        std::thread::sleep(STAYS);
        a.finished();
        assert!(shows(&a, 0).is_none() && a.st.finished.is_empty() && a.far_along.is_empty());
        // A window that closed half way.
        hear(&mut a, &[(3, Kind::Running, 50)], &[]);
        a.st.tasks[1].windows.clear();
        a.progress(&[]);
        assert!(a.far_along.is_empty() && a.st.finished.is_empty() && shows(&a, 1).is_none());
    }
}
