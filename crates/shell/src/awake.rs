// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The screen stays on, for an hour or until somebody has enough of it.
use crate::app::{file, App, Tick};
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::store::{self, Awake};
use smooth_platform::{power, util};

pub const HOUR: i64 = 3600;
/// There only while one copy of the program hands over to another.
pub const KEPT: &str = "awake.json";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Waking {
    Off,
    /// For an hour from now, also if it is on already.
    Hour,
    Stay,
}

impl App {
    pub fn waking(&mut self, w: Waking) {
        let now = util::now();
        self.stay_awake(match w {
            Waking::Off => None,
            Waking::Hour => Some(Awake::new(now, Some(HOUR))),
            Waking::Stay => Some(Awake::new(now, None)),
        });
    }
    fn stay_awake(&mut self, a: Option<Awake>) {
        self.cancel(Tick::Awake);
        // It is asked for once, and let go by forgetting it.
        self.awake = a.and_then(|_| self.awake.take().or_else(|| power::Awake::new(tr("Screen kept on"))));
        self.st.awake = a.filter(|_| self.awake.is_some());
        if let Some(until) = self.st.awake.and_then(|a| a.until) {
            self.after(Tick::Awake, (until - util::now()).max(0) as u64 * 1000);
        }
        self.dirty |= topic::POWER | topic::TIMER;
    }
    /// Its time may be up. Somebody may have set the clock since, or the computer has slept.
    pub fn awake_over(&mut self) {
        let a = self.st.awake.filter(|a| a.lasts(util::now()));
        self.stay_awake(a);
    }
    /// It goes on in the next copy, for as long as it would have here.
    pub fn keep_awake(&self) {
        if let Some(a) = &self.st.awake {
            smooth_core::writer::DISK.keep(file(KEPT), *a);
        }
    }
    /// The copy before has left word.
    pub fn still_awake(&mut self) {
        let kept = file(KEPT);
        if kept.exists() {
            let a: Awake = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            // One that lies there from another time is no wish of today.
            if self.elder.is_some() && a.lasts(util::now()) {
                self.stay_awake(Some(a));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use smooth_core::config::Config;
    use smooth_platform::util::Monitor;
    use windows::Win32::System::WinRT::*;
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_screen_stays_on_and_passes_over -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_screen_stays_on_and_passes_over() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        crate::bench::SCREENS.set(vec![Monitor { id: 1, name: String::new(), x: -30000, y: -20000, w: 1920, h: 1080, scale: 1.0, primary: true }]);
        let mut c = Config::default();
        (c.general.welcomed, c.general.updates, c.feeds.clipboard, c.ai.t3, c.ai.codex) = (true, false, false, false, false);
        c.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(300);
        a.waking(Waking::Hour);
        assert!(a.awake.is_some() && a.waiting(Tick::Awake));
        a.waking(Waking::Stay);
        assert!(a.awake.is_some() && !a.waiting(Tick::Awake), "nothing to wait for");
        a.waking(Waking::Off);
        assert!(a.awake.is_none() && a.st.awake.is_none());
        // Its time is up.
        a.stay_awake(Some(Awake::new(util::now(), Some(1))));
        assert!(a.awake.is_some());
        a.run_for(2500);
        assert!(a.awake.is_none() && a.st.awake.is_none());
        // One copy leaves word, and only one that takes over believes it.
        a.waking(Waking::Hour);
        let left = a.st.awake;
        for heir in [true, false] {
            a.waking(Waking::Off);
            (a.st.awake, a.elder) = (left, None);
            a.keep_awake();
            a.st.awake = None;
            a.elder = heir.then(crate::heir::Elder::of_a_test);
            a.still_awake();
            assert_eq!((a.st.awake, a.awake.is_some()), (left.filter(|_| heir), heir));
            assert!(!file(KEPT).exists());
        }
        a.elder = None;
    }
}
