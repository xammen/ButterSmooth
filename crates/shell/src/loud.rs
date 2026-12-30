// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The wheel over an app in the dock turns its volume. Windows is asked and told on the thread of the sound; what comes back is
//! shown in the place of the music, or above the app if this bar has no music. Shortly after the last turn all is as before.
use crate::app::{App, Tick};
use crate::overlay::{Panel, Slot};
use crate::state::{Act, Level, Menu, State, What};
use crate::surface::Place;
use crate::views::{level, topic};
use smooth_core::config::Island;
use smooth_core::mixer::{Turning, Who};
use smooth_core::tips::Tip;
use smooth_core::Rect;
use smooth_platform::audio;
use std::time::Instant;

/// How long it stays after the last turn.
pub const STAYS: u64 = 1200;

#[derive(Default)]
pub struct Turned {
    turning: Turning,
    /// Which app, on which screen, and where it is.
    at: Option<(String, isize, Rect)>,
}

impl Turned {
    /// The wheel is over this one now. How far it turns, and whether it has only begun to.
    pub fn turn(&mut self, (id, monitor, from): (&str, isize, Rect), delta: i32) -> (i32, bool) {
        let first = self.at.as_ref().is_none_or(|a| a.0 != id || a.1 != monitor);
        if first {
            self.turning = Turning::default();
            self.at = Some((id.into(), monitor, from));
        }
        (self.turning.by(delta, Instant::now()), first)
    }
    /// Where it is over this one.
    pub fn over(&self, id: &str) -> Option<(isize, Rect)> {
        self.at.as_ref().filter(|a| a.0 == id).map(|a| (a.1, a.2))
    }
}

/// The windows of this app and those of all others, by which its sounds are found.
pub fn who(st: &State, id: &str) -> Who {
    let (own, others): (Vec<_>, Vec<_>) = st.wins.iter().partition(|w| st.owner.get(&w.hwnd).is_some_and(|o| o == id));
    let of = |v: Vec<&smooth_platform::wins::Win>| {
        // Not yet known whose it is, and 0 is what the sounds of Windows itself go by.
        let mut all: Vec<_> = v.into_iter().filter(|w| w.pid != 0).map(|w| (w.pid, w.exe.clone())).collect();
        all.sort();
        all.dedup();
        all
    };
    Who { app: id.into(), own: of(own), others: of(others), ..Default::default() }
}

impl App {
    /// `false`: the wheel is not over an app, or it is to do nothing there.
    pub fn turn_app(&mut self, n: usize, slot: Slot, place: Option<Place>, delta: i32) -> bool {
        if !self.st.cfg.bar.wheel_volume || slot != Slot::Bar(Island::Apps) || self.shown.menu.is_some() {
            return false;
        }
        let Some((id, from)) = place.and_then(|p| self.screens[n].spot(slot, p)).and_then(|(s, r)| if let Act::App(id) = &s.act { Some((id.clone(), r)) } else { None }) else { return false };
        self.tip_known(Tip::Mixer);
        let monitor = self.screens[n].m.id;
        let (by, _) = self.loud.turn((&id, monitor, from), delta);
        // Whoever turns does not want to see its windows in between.
        self.cancel(Tick::Tip);
        if self.st.level.is_some() {
            self.later(Tick::Loud, STAYS);
            if by == 0 {
                return true;
            }
        }
        // By nothing it only says how loud it is.
        let _ = self.to.audio.send(audio::Cmd::Turn(who(&self.st, &id), by));
        true
    }
    /// So loud it is now.
    pub fn heard(&mut self, h: audio::Heard) {
        if h.app.starts_with(crate::tune::MUSIC) {
            return self.tune_heard(h);
        }
        if matches!(&self.shown.menu, Some(Panel { what: What::Menu(Menu::Output(id)), .. }) if *id == h.app) {
            self.dirty |= topic::VIEW;
        }
        self.st.trumpet.heard = Some((h.app.clone(), h.exes));
        let Some((monitor, from)) = self.loud.over(&h.app) else { return };
        self.show_loud(Level { app: h.app, note: None, monitor, loud: h.loud, over: false }, from);
    }
    /// In the place of the music if that is wide enough, and above `from` otherwise.
    pub fn show_loud(&mut self, now: Level, from: Rect) {
        let monitor = now.monitor;
        let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) else { return };
        let s = &self.screens[n];
        let there = |s: &crate::surface::Surface| matches!(s.what, What::Island(Island::Music)) && level::fits(s.rect.w);
        let over = !self.st.arranges(monitor) && s.shows(Island::Music) && s.surface(Slot::Bar(Island::Music)).is_some_and(there);
        let now = Level { over, ..now };
        self.later(Tick::Loud, STAYS);
        if self.st.level.as_ref() == Some(&now) {
            return;
        }
        let was = self.st.level.replace(now);
        if was.as_ref().is_some_and(|w| w.over && w.monitor != monitor) {
            self.say_loud();
        }
        let pill = Panel { what: What::Level, monitor, from };
        if over {
            if self.shown.tip.take_if(|t| t.what == What::Level).is_some() {
                self.dirty |= topic::PLACES;
            }
        } else if self.shown.tip.as_ref() != Some(&pill) {
            // It takes the place of the pictures of its windows, and of its name.
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(pill);
            self.dirty |= topic::PLACES;
        }
        self.say_loud();
    }
    /// All is as before.
    pub fn loud_over(&mut self) {
        self.cancel(Tick::Loud);
        self.loud.at = None;
        let Some(was) = self.st.level.take() else { return };
        if was.over {
            return self.say_loud();
        }
        // The glass goes with what it says on it.
        if self.shown.tip.take_if(|t| t.what == What::Level).is_some() {
            self.dirty |= topic::PLACES;
        }
    }
    fn say_loud(&mut self) {
        for s in self.screens.iter_mut() {
            let _ = s.loud(&self.st, self.motion);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use crate::state::Quick;
    use smooth_core::config::{Config, Glass, Width};
    use smooth_core::mixer::Loud;
    use smooth_core::trumpet::{Known, Output};
    use std::sync::mpsc::Receiver;
    use windows::System::DispatcherQueueController;
    use windows::Win32::System::WinRT::*;

    /// The wheel and the menus in the whole program. Nothing gets to the real sound, nor to BetterTrumpet.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_wheel_turns_one_app -- --ignored`.
    #[test]
    #[ignore]
    fn the_wheel_turns_one_app() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue: DispatcherQueueController = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let exe = r"C:\Windows\regedit.exe".to_string();
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Music, Island::Apps, Island::Status];
        cfg.bar.sizes.insert(Island::Music, Width::Wide);
        cfg.bar.pins = Some(vec![exe.clone()]);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        a.to.audio = tx;
        a.st.track = crate::render::demo(true, None, None).track;
        a.dirty |= topic::MEDIA;
        // By then it knows the apps, and has given the pin the name Windows has for it.
        a.run_for(1500);
        let app = a.st.tasks[0].id.clone();
        let slot = Slot::Bar(Island::Apps);
        let place = |a: &App| {
            let r = a.screens[0].island(Island::Apps).unwrap();
            let is = |p: &Place| a.screens[0].spot(slot, *p).is_some_and(|(s, _)| matches!(&s.act, Act::App(id) if *id == app));
            (0..r.w as i32).filter_map(|x| a.screens[0].hit(&a.st, r.x + x as f32, r.cy())).filter(|h| h.0 == slot).find_map(|h| h.1.filter(is))
        };
        // The dock fills up as the program learns what is there.
        let find = |a: &mut App| {
            for _ in 0..30 {
                a.run_for(100);
                if let Some(p) = place(a) {
                    return p;
                }
            }
            panic!("it is not in the dock: {:?}", a.st.tasks.iter().map(|t| &t.id).collect::<Vec<_>>());
        };
        let p = find(&mut a);
        let r = a.screens[0].island(Island::Apps).unwrap();
        let turns = |rx: &Receiver<audio::Cmd>| rx.try_iter().filter_map(|c| if let audio::Cmd::Turn(w, by) = c { Some((w.app, by)) } else { None }).collect::<Vec<_>>();
        let watched = |rx: &Receiver<audio::Cmd>| rx.try_iter().filter_map(|c| if let audio::Cmd::Watch(on) = c { Some(on) } else { None }).collect::<Vec<_>>();
        let heard = |loud| audio::Heard { app: app.clone(), loud, playing: true, exes: vec![exe.clone()] };
        let loud = |volume| Some(Loud { volume, muted: volume == 0.0 });
        turns(&rx);

        assert!(!a.turn_app(0, Slot::Bar(Island::Music), Some(p), 120), "only over an app");
        assert!(a.turn_app(0, slot, Some(p), 120));
        assert_eq!(turns(&rx), [(app.clone(), 2)]);
        assert!(a.st.level.is_none(), "nothing is said that Windows has not confirmed");
        a.heard(heard(loud(0.42)));
        a.run_for(200);
        assert!(a.st.level.as_ref().is_some_and(|l| l.over && l.loud == loud(0.42)) && a.shown.tip.is_none(), "in the place of the music");
        assert_eq!(a.screens[0].island(Island::Apps), Some(r), "nothing moves under the pointer");
        // Whoever goes on turning keeps it there.
        a.run_for(800);
        a.turn_app(0, slot, Some(p), -120);
        a.heard(heard(loud(0.0)));
        a.run_for(800);
        assert!(a.st.level.is_some());
        a.run_for(700);
        assert!(a.st.level.is_none(), "and then the music is back");
        // One that is silent says so.
        turns(&rx);
        let p = find(&mut a);
        assert!(a.turn_app(0, slot, Some(p), 120));
        a.heard(heard(None));
        assert!(a.st.level.as_ref().is_some_and(|l| l.loud.is_none()));
        a.loud_over();
        // Where the music is only a cover there is a pill above the app.
        a.set(|c| {
            c.bar.sizes.insert(Island::Music, Width::Compact);
        });
        a.run_for(600);
        let r = a.screens[0].island(Island::Apps).unwrap();
        let p = Some(find(&mut a));
        assert!(a.turn_app(0, slot, p, 120));
        a.heard(heard(loud(0.5)));
        assert!(a.st.level.as_ref().is_some_and(|l| !l.over) && a.shown.tip.as_ref().is_some_and(|t| t.what == What::Level));
        a.run_for(1500);
        assert!(a.st.level.is_none() && a.shown.tip.is_none());
        a.set(|c| c.bar.wheel_volume = false);
        assert!(!a.turn_app(0, slot, p, 120), "it can be switched off");

        // The list of the sounds is only kept while somebody looks at it.
        a.run_for(50);
        watched(&rx);
        a.open(What::Quick(Quick::Sound), None, None);
        a.run_for(50);
        assert_eq!(watched(&rx), [true]);
        a.close(false);
        a.run_for(50);
        assert_eq!(watched(&rx), [false]);
        a.open_menu(What::Menu(Menu::App(app.clone())), a.st.monitor, r.x, r.y);
        a.run_for(50);
        assert!(watched(&rx).is_empty(), "without BetterTrumpet the menu has nothing about the sound");
        a.close_menu();
        a.run_for(50);
        a.st.trumpet.running = true;
        a.open_menu(What::Menu(Menu::App(app.clone())), a.st.monitor, r.x, r.y);
        a.run_for(50);
        let all: Vec<_> = rx.try_iter().collect();
        assert!(all.iter().any(|c| matches!(c, audio::Cmd::Watch(true))) && all.iter().any(|c| matches!(c, audio::Cmd::Turn(w, 0) if w.app == app)));
        a.heard(heard(loud(0.5)));
        assert!(a.st.level.is_none(), "it was only asked");
        assert_eq!(crate::trumpet::programs(&a.st, &app).unwrap(), [exe.as_str()]);
        // Two outputs of one name cannot be told apart, and that is said.
        let out = |id: &str| Output { id: id.into(), name: "Speakers".into(), apps: vec![smooth_core::trumpet::App { exe: "regedit".into(), name: "Registry".into(), ..Default::default() }] };
        a.st.trumpet.known = Some(Known { outputs: vec![out("a"), out("b")], ..Default::default() });
        a.st.toast = None;
        a.route(&app, "a");
        assert!(a.st.toast.is_none());
        a.route(&app, "b");
        assert!(a.st.toast.is_some());
        a.close_menu();
        a.run_for(50);
        assert_eq!(watched(&rx), [false]);
    }
}
