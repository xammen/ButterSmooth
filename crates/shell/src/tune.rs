// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! How loud the music is, and only the music: the wheel over its widget, and the line in its panel. Whose volume that is, is
//! decided in `core/mixer.rs`. A player on this computer is asked and told on the thread of the sound, as the apps in the dock
//! are; YouTube Music by our extension; and Spotify on a phone or a speaker by its service. Nothing is asked for again and
//! again: Windows and the page tell by themselves, and the service only when somebody looks or turns.
use crate::app::{App, Tick};
use crate::input::Grab;
use crate::loud::{who, STAYS};
use crate::overlay::Slot;
use crate::state::{Slide, State, What};
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::mixer::{Holder, Loud, Player, Who};
use smooth_core::music::{is_spotify, Link};
use smooth_core::spotify::{Answer, Ask, Device, Fault};
use smooth_core::{lyrics, resume, tube};
use smooth_platform::audio;
use std::time::{Duration, Instant};

/// What the answers about the music are called. No app is.
pub const MUSIC: &str = "\u{1}music";
/// A song that has begun is heard after a moment. So long nobody believes that it plays somewhere else.
const SOON: u64 = 1000;
/// Not more often than that the page is told, in milliseconds, and so long what it says may still be the answer to that.
const OFTEN: u64 = 50;
const ECHO: u64 = 350;
/// Who turns up what was silent from the beginning hears this much.
const SOFT: f32 = 0.25;

/// What is known about the volume of whoever plays.
#[derive(Default)]
pub struct Tune {
    /// The player, whether it plays, and whether its panel is open: what was last asked about.
    app: String,
    playing: bool,
    open: bool,
    /// The programs it is heard from, and how loud that was when Windows last said so.
    exes: Vec<String>,
    heard: Option<Loud>,
    /// It should be heard here and is not, since then; and by now it is certain.
    doubt: Option<Instant>,
    away: bool,
    pub device: Option<Device>,
    /// The page has said how loud its player is.
    pub tab: Option<Loud>,
    /// How loud it was before it was muted.
    was: Option<f32>,
    /// When the page was told, whether it has to be told again, and what it has said since.
    told: Option<Instant>,
    owed: bool,
    said: Option<Option<Loud>>,
    /// The service is being told, and that is not the latest any more.
    busy: bool,
    late: bool,
}
/// The volume of the music, as it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuned {
    pub holder: Holder,
    pub loud: Loud,
    /// By which picture one knows whose it is.
    pub icon: String,
    /// What else goes along, or where it plays.
    pub note: Option<String>,
}

impl State {
    fn afar(&self) -> bool {
        match &self.track {
            Some(t) => self.tune.away && is_spotify(&t.app),
            None => self.music.link == Link::On && self.music.now().is_some(),
        }
    }
    /// `None`: nobody could turn it, so nothing is shown.
    pub fn tuned(&self) -> Option<Tuned> {
        let t = &self.tune;
        let app = self.track.as_ref().map(|t| t.app.as_str());
        let tab = t.tab.filter(|_| self.web.link == Link::On && (self.tube() || app.is_none()));
        let service = t.device.as_ref().and_then(|d| Some((d, d.volume?))).filter(|_| self.music.link == Link::On);
        // The list is there while somebody looks, and knows it first. Who can be heard says how loud it is, as everywhere.
        let its = || self.sound.sessions.iter().filter(|s| t.exes.contains(&s.exe));
        let here = its().find(|s| s.playing).or_else(|| its().next()).map(|s| Loud { volume: s.volume, muted: s.muted }).or(t.heard).filter(|_| app.is_some());
        let browser = app.is_some_and(lyrics::ask::browser) || t.exes.iter().any(|e| resume::browser(e));
        let holder = Player { tab: tab.is_some(), here: here.is_some(), browser, away: self.afar(), service: service.is_some() }.holder()?;
        let id = app.map(|a| self.player_app(a).unwrap_or_else(|| a.into()));
        let (loud, icon, note) = match holder {
            Holder::Tab => (tab?, crate::icons::TUBE.into(), None),
            Holder::Program => (here?, id?, None),
            Holder::Browser => {
                let id = id?;
                let name = self.app_name(&id);
                let short = ["Google ", "Microsoft ", "Mozilla "].iter().find_map(|p| name.strip_prefix(p)).unwrap_or(&name);
                (here?, id, Some(tr("All of {}").replace("{}", short)))
            }
            Holder::Service => {
                let (d, v) = service?;
                (Loud { volume: v as f32 / 100.0, muted: v == 0 }, id.unwrap_or_else(|| "Spotify".into()), Some(d.name.clone()).filter(|n| !n.is_empty()))
            }
        };
        Some(Tuned { holder, loud, icon, note })
    }
    /// The player, as its sounds are found.
    fn player(&self) -> Option<Who> {
        let t = self.track.as_ref()?;
        let own = self.player_app(&t.app).map(|id| who(self, &id)).unwrap_or_default();
        Some(Who { app: format!("{MUSIC}{}", t.app), player: Some(t.app.clone()), sounding: is_spotify(&t.app) && t.playing, ..own })
    }
}

/// As if this one played, for pictures and tests: `own`, `browser`, `tab`, `phone`, or `gone`, where nobody could turn anything.
pub fn sample(st: &mut State, who: &str, l: Loud) -> Option<()> {
    let site = st.site(&st.track.as_ref()?.app, &st.track.as_ref()?.title);
    let t = st.track.as_mut()?;
    let app = match who {
        "own" => "Tidal.exe",
        // A program nobody knows.
        "any" => "Player.exe",
        "browser" | "tab" => "Chrome",
        _ => "Spotify.exe",
    };
    if !(who == "own" && is_spotify(&t.app)) {
        t.app = app.into();
    }
    if let Some(s) = site.filter(|_| app == "Chrome").or((who == "tab").then_some(smooth_core::sites::TUBE)) {
        st.sites.insert((t.app.clone(), t.title.clone()), s);
    }
    st.names.insert("Chrome".into(), "Google Chrome".into());
    st.tune = Tune { app: t.app.clone(), playing: t.playing, open: true, exes: vec![format!(r"C:\Demo\{app}")], heard: Some(l), ..Default::default() };
    match who {
        "tab" => (st.tune.tab, st.web.link) = (Some(l), Link::On),
        "phone" => {
            st.music.link = Link::On;
            (st.tune.away, st.tune.device) = (true, Some(Device { name: "Pixel 9".into(), volume: Some((l.seen() * 100.0) as u8) }));
        }
        "gone" => st.tune.away = true,
        _ => {}
    }
    Some(())
}

impl App {
    /// Another player, or it begins, or somebody opens its panel: how loud is it? Otherwise there is nothing to do here.
    pub fn keep_tune(&mut self) {
        let open = self.panel() == Some(&What::Player);
        let st = &mut self.st;
        let (app, playing) = st.track.as_ref().map_or(("", false), |t| (t.app.as_str(), t.playing));
        let other = st.tune.app != app;
        if !other && (st.tune.playing, st.tune.open) == (playing, open) {
            return;
        }
        if other {
            let was = std::mem::take(&mut st.tune);
            st.tune = Tune { app: app.into(), tab: was.tab, told: was.told, owed: was.owed, said: was.said, device: was.device, busy: was.busy, late: was.late, ..Default::default() };
            // The picture is there by the time somebody turns.
            if let Some(id) = st.track.as_ref().and_then(|t| st.player_app(&t.app)) {
                st.icon(&id);
            }
            self.dirty |= topic::SOUND;
        }
        (self.st.tune.playing, self.st.tune.open) = (playing, open);
        self.ask_tune();
        if open {
            self.ask_device();
        }
    }
    /// Whether the list of the sounds is wanted for it.
    pub fn tune_listens(&self) -> bool {
        self.panel() == Some(&What::Player) && self.st.track.is_some() && self.st.tuned().is_none_or(|t| t.holder != Holder::Tab)
    }
    pub fn ask_tune(&mut self) {
        if let Some(w) = self.st.player() {
            let _ = self.to.audio.send(audio::Cmd::Turn(w, 0));
        }
    }
    fn ask_device(&mut self) {
        if self.st.music.link == Link::On && self.st.afar() {
            self.tell_spotify(Ask::Device);
        }
    }
    /// Somebody has begun or ended while the list is open.
    pub fn tune_list(&mut self, was: &audio::Sound) {
        let all = |s: &audio::Sound| s.sessions.iter().map(|s| (s.exe.clone(), s.playing)).collect::<Vec<_>>();
        if self.st.tune.open && all(was) != all(&self.st.sound) {
            self.later(Tick::Tune, 200);
        }
    }
    /// The thread of the sound has answered.
    pub fn tune_heard(&mut self, h: audio::Heard) {
        let was = self.st.tuned();
        let Some(track) = self.st.track.as_ref().filter(|t| h.app.strip_prefix(MUSIC) == Some(&t.app)) else { return };
        let here = !is_spotify(&track.app) || h.playing;
        let quiet = !here && track.playing;
        let t = &mut self.st.tune;
        (t.exes, t.heard) = (h.exes, h.loud);
        if let Some(l) = h.loud {
            self.st.sound.sessions.iter_mut().filter(|s| t.exes.contains(&s.exe)).for_each(|s| (s.volume, s.muted) = (l.volume, l.muted));
        }
        if here {
            (t.away, t.doubt) = (false, None);
        } else if quiet && !t.away {
            match t.doubt {
                None => {
                    t.doubt = Some(Instant::now());
                    self.after(Tick::Tune, SOON);
                }
                Some(d) if d.elapsed() >= Duration::from_millis(SOON * 9 / 10) => {
                    t.away = true;
                    self.ask_device();
                }
                _ => {}
            }
        }
        self.retuned(was);
        // While it is not certain where it plays nobody says how loud it is.
        if !quiet {
            self.say_tune();
        }
    }
    /// It is not what it was: only the value, or more than that.
    fn retuned(&mut self, was: Option<Tuned>) {
        let now = self.st.tuned();
        let rest = |t: &Option<Tuned>| t.as_ref().map(|t| (t.holder, t.loud.muted, t.note.clone()));
        if rest(&was) != rest(&now) {
            self.dirty |= topic::SOUND;
        } else if was != now {
            self.again |= topic::SOUND;
        }
    }

    /// The wheel over the widget. `false`: it is somewhere else. It never turns the volume of the computer, whatever plays.
    pub fn turn_music(&mut self, n: usize, slot: Slot, delta: i32) -> bool {
        let Some(from) = self.screens[n].surface(slot).filter(|s| s.what == What::Island(Island::Music)).map(|s| s.rect) else { return false };
        let monitor = self.screens[n].m.id;
        let (by, first) = self.loud.turn((MUSIC, monitor, from), delta);
        self.cancel(Tick::Tip);
        self.later(Tick::Loud, STAYS);
        let t = self.st.tuned();
        match t.as_ref().map(|t| t.holder) {
            Some(Holder::Tab | Holder::Service) => {
                if by != 0 {
                    self.set_music(t.unwrap().loud.turned(by));
                }
                self.say_tune();
                // By now it may be heard here again.
                if first && self.st.afar() {
                    self.ask_tune();
                }
            }
            _ if self.st.afar() => {
                if first {
                    self.ask_tune();
                    self.ask_device();
                }
            }
            _ => {
                if let Some(w) = self.st.player().filter(|_| by != 0 || first) {
                    let _ = self.to.audio.send(audio::Cmd::Turn(w, by));
                }
            }
        }
        true
    }
    /// So loud it is, in the widget, for whoever has just turned it there.
    fn say_tune(&mut self) {
        let Some((monitor, from)) = self.loud.over(MUSIC) else { return };
        if let Some(t) = self.st.tuned() {
            self.show_loud(crate::state::Level { app: t.icon, note: t.note, monitor, loud: Some(t.loud), over: false }, from);
        }
    }
    /// It is to be so loud, whoever has it.
    pub fn set_music(&mut self, l: Loud) {
        let Some(was) = self.st.tuned() else { return };
        let t = &mut self.st.tune;
        if !was.loud.muted && was.loud.volume >= 0.05 {
            t.was = Some(was.loud.volume);
        }
        match was.holder {
            Holder::Tab => {
                t.tab = Some(l);
                if t.told.is_some_and(|x| x.elapsed() < Duration::from_millis(OFTEN)) {
                    if !std::mem::replace(&mut t.owed, true) {
                        self.later(Tick::Tab, OFTEN);
                    }
                } else {
                    self.tell_tab();
                }
            }
            Holder::Program | Holder::Browser => {
                t.heard = Some(l);
                self.st.sound.sessions.iter_mut().filter(|s| t.exes.contains(&s.exe)).for_each(|s| (s.volume, s.muted) = (l.volume, l.muted));
                for exe in &t.exes {
                    // Muted it keeps how loud it was.
                    let _ = self.to.audio.send(if l.muted && l.volume > 0.0 { audio::Cmd::SessionMute(exe.clone(), true) } else { audio::Cmd::Session(exe.clone(), l.volume) });
                }
            }
            Holder::Service => {
                let v = (l.seen() * 100.0).round() as u8;
                t.device.iter_mut().for_each(|d| d.volume = Some(v));
                // One after the other, and only the latest of what came in between.
                t.late = t.busy;
                if !std::mem::replace(&mut t.busy, true) {
                    self.tell_spotify(Ask::Loud(v));
                }
            }
        }
        self.retuned(Some(was));
    }
    /// The sign of it: silent, or as loud as before.
    pub fn mute_music(&mut self) {
        let Some(l) = self.st.tuned().map(|t| t.loud) else { return };
        let back = if l.volume > 0.0 { l.volume } else { self.st.tune.was.unwrap_or(SOFT) };
        self.set_music(Loud { volume: back, muted: !l.muted });
        self.dirty |= topic::SOUND;
    }

    fn tell_tab(&mut self) {
        let t = &mut self.st.tune;
        (t.told, t.owed) = (Some(Instant::now()), false);
        if let Some(l) = t.tab {
            self.tube_do(tube::loud(l));
        }
        self.later(Tick::Tab, ECHO);
    }
    /// The page says how loud it is. What answers to something older than the last turn would pull the line back.
    pub fn tab_loud(&mut self, l: Option<Loud>) {
        let t = &mut self.st.tune;
        if t.told.is_some_and(|x| x.elapsed() < Duration::from_millis(ECHO)) || matches!(&self.grab, Grab::Slide(Slide::Music, ..)) {
            t.said = Some(l);
            if !self.waiting(Tick::Tab) {
                self.after(Tick::Tab, ECHO);
            }
            return;
        }
        t.said = None;
        let was = self.st.tuned();
        self.st.tune.tab = l;
        self.retuned(was);
    }
    pub fn tab_due(&mut self) {
        if self.st.tune.owed {
            return self.tell_tab();
        }
        if let Some(l) = self.st.tune.said.take() {
            self.tab_loud(l);
        }
    }
    /// The tab is gone, or another one counts now.
    pub fn tab_gone(&mut self) {
        let was = self.st.tuned();
        let t = &mut self.st.tune;
        (t.tab, t.told, t.owed, t.said) = (None, None, false, None);
        self.retuned(was);
    }

    /// `true`: that was about the volume, and nobody else has to know.
    pub fn tune_answered(&mut self, a: &Ask, r: &Result<Box<Answer>, Fault>) -> bool {
        if !matches!(a, Ask::Device | Ask::Loud(_)) {
            return false;
        }
        let was = self.st.tuned();
        let t = &mut self.st.tune;
        match (a, r) {
            // What was turned since is newer than the answer.
            (Ask::Device, Ok(d)) if !t.busy => {
                if let Answer::Device(d) = &**d {
                    t.device = d.clone();
                }
            }
            (Ask::Loud(_), r) => {
                t.busy = false;
                match (r, &t.device) {
                    // It cannot be turned from here after all, so there is nothing to take hold of.
                    (Err(Fault::Refused | Fault::Premium | Fault::NoDevice | Fault::Gone), _) => (t.device, t.late) = (None, false),
                    (_, Some(Device { volume: Some(v), .. })) if std::mem::take(&mut t.late) => {
                        let v = *v;
                        t.busy = true;
                        self.tell_spotify(Ask::Loud(v));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.retuned(was);
        if *a == Ask::Device {
            self.say_tune();
        }
        // The account is not connected any more: that is said where everything about it is.
        !matches!(r, Err(Fault::SignIn | Fault::Client))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use crate::overlay::Slot;
    use crate::render::demo;
    use crate::state::Act;
    use crate::win::{push, Button, Ev};
    use smooth_core::config::{Config, Glass, Width};
    use smooth_platform::media::Track;
    use smooth_platform::spotify::Event;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    const fn loud(volume: f32) -> Loud {
        Loud { volume, muted: volume == 0.0 }
    }

    #[test]
    fn everybody_turns_what_is_theirs() {
        smooth_core::i18n::set_language("en");
        let of = |who: &str| {
            let mut st = demo(true, None, None);
            sample(&mut st, who, loud(0.42)).unwrap();
            st
        };
        let says = |st: &State| st.tuned().map(|t| (t.holder, t.icon, t.note, t.loud));
        assert_eq!(says(&of("own")), Some((Holder::Program, "Tidal.exe".into(), None, loud(0.42))));
        assert_eq!(says(&of("browser")), Some((Holder::Browser, "Chrome".into(), Some("All of Chrome".into()), loud(0.42))));
        assert_eq!(says(&of("tab")), Some((Holder::Tab, crate::icons::TUBE.into(), None, loud(0.42))));
        assert_eq!(says(&of("phone")), Some((Holder::Service, "Spotify.exe".into(), Some("Pixel 9".into()), loud(0.42))));
        assert_eq!(says(&of("gone")), None);
        // An older extension says nothing about it, and with another site in front the tab has nothing to do with it.
        let mut st = of("tab");
        st.tune.tab = None;
        assert_eq!(st.tuned().map(|t| t.holder), Some(Holder::Browser));
        let mut st = of("tab");
        st.sites.clear();
        assert_eq!(st.tuned().map(|t| t.holder), Some(Holder::Browser));
        // Without an account, or with a speaker nobody can turn from afar, there is nothing to take hold of.
        let mut st = of("phone");
        st.music.link = Link::Out;
        assert_eq!(st.tuned(), None);
        let mut st = of("phone");
        st.tune.device.as_mut().unwrap().volume = None;
        assert_eq!(st.tuned(), None);
        // What the list of the sounds says is newer than the last answer. Who can be heard counts, on whichever output.
        let mut st = of("own");
        let s = |volume, playing| audio::Session { exe: st.tune.exes[0].clone(), volume, muted: false, playing, on: vec![] };
        st.sound.sessions = vec![s(0.1, false), s(0.7, true)];
        assert_eq!(st.tuned().unwrap().loud, loud(0.7));
        st.track = None;
        assert_eq!(st.tuned(), None);
    }

    /// The wheel over the widget, and the line in the panel, in the whole program. Nothing gets to the real sound, nor to Spotify or a
    /// browser. `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_music_gets_louder -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_music_gets_louder() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Music, Island::Status];
        cfg.bar.sizes.insert(Island::Music, Width::Wide);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        a.to.audio = tx;
        let song = |app: &str, playing| Track { app: app.into(), playing, ..demo(true, None, None).track.unwrap() };
        a.track(Some(song("Tidal.exe", true)));
        a.run_for(1200);
        let slot = Slot::Bar(Island::Music);
        let turns = || rx.try_iter().filter(|c| !matches!(c, audio::Cmd::Watch(_) | audio::Cmd::Slider(_) | audio::Cmd::Hear(_) | audio::Cmd::Refresh)).collect::<Vec<_>>();
        let by =
            |v: &[audio::Cmd]| -> Vec<(String, i32)> { v.iter().map(|c| if let audio::Cmd::Turn(w, by) = c { (w.app.trim_start_matches(MUSIC).to_string(), *by) } else { panic!("{c:?}") }).collect() };
        let exe = |app: &str| format!(r"C:\Demo\{app}");
        let heard = |app: &str, l: Option<Loud>, playing| audio::Heard { app: format!("{MUSIC}{app}"), loud: l, playing, exes: l.map(|_| exe(app)).into_iter().collect() };
        let px = |a: &App, x: f32, y: f32| {
            let s = &a.screens[0];
            (s.m.x + (x * s.scale) as i32, s.m.y + (y * s.scale) as i32)
        };
        let wheel = |a: &mut App, slot: Slot, y: f32, delta: i32| {
            let r = a.screens[0].surface(slot).unwrap().rect;
            let (p, w) = (px(a, r.cx(), if slot == Slot::Pop { r.y + y } else { r.cy() }), a.screens[0].input);
            push(Ev::Move(w, p.0, p.1));
            push(Ev::Wheel(w, delta, p.0, p.1));
            a.run_for(20);
        };

        // Asked once when it began, and only the music is turned.
        assert_eq!(by(&turns()), [("Tidal.exe".to_string(), 0)]);
        let r = a.screens[0].island(Island::Music).unwrap();
        let all = (a.st.sound.volume, a.st.sound.muted);
        wheel(&mut a, slot, 0.0, 120);
        assert_eq!(by(&turns()), [("Tidal.exe".to_string(), 2)], "nothing about the volume of the computer");
        assert!(a.st.level.is_none(), "nothing is said that Windows has not confirmed");
        a.heard(heard("Tidal.exe", Some(loud(0.42)), true));
        a.run_for(200);
        println!("{:?} {:?} {:?}", a.st.level, a.loud.over(MUSIC), a.st.tuned());
        assert!(a.st.level.as_ref().is_some_and(|l| l.over && l.loud == Some(loud(0.42)) && l.note.is_none()));
        assert_eq!((a.screens[0].island(Island::Music), (a.st.sound.volume, a.st.sound.muted)), (Some(r), all), "nothing moves, and nothing else is louder");
        a.run_for(1500);
        assert!(a.st.level.is_none(), "and then the song is back");
        // One without any sound says nothing, and does not turn the computer instead.
        a.heard(heard("Tidal.exe", None, false));
        turns();
        wheel(&mut a, slot, 0.0, 120);
        a.heard(heard("Tidal.exe", None, false));
        a.run_for(50);
        assert!(a.st.level.is_none() && by(&turns()).iter().all(|t| t.0 == "Tidal.exe"));
        a.loud_over();

        // The panel follows what others turn, and has the line, the sign and the keyboard.
        a.heard(heard("Tidal.exe", Some(loud(0.42)), true));
        a.st.cfg.look.player = smooth_core::config::Player::Plain;
        let at = a.keyboard();
        a.act(Act::Toggle(What::Player), at);
        a.run_for(600);
        turns();
        let its = |a: &App| {
            let s = &a.screens[0];
            let spot = |is: fn(&Act) -> bool| s.surface(Slot::Pop).unwrap().page.order().into_iter().filter_map(|p| s.spot(Slot::Pop, p)).find(|x| is(&x.0.act)).map(|(s, r)| (s.clone(), r));
            spot(|x| matches!(x, Act::Slide(Slide::Music))).zip(spot(|x| matches!(x, Act::MuteMusic)))
        };
        let ((line, lr), (_, mr)) = its(&a).unwrap();
        let session = |volume, muted| audio::Session { exe: exe("Tidal.exe"), volume, muted, playing: true, on: vec![] };
        let sound = |a: &App, l: Loud| audio::Sound { sessions: vec![session(l.volume, l.muted)], ..a.st.sound.clone() };
        let tell = |a: &mut App, s: audio::Sound| {
            a.link.send(crate::jobs::Msg::Sound(s));
            a.run_for(300);
        };
        let s = sound(&a, loud(0.7));
        tell(&mut a, s);
        assert_eq!(its(&a).unwrap().0 .0.value, 0.7, "somebody else has turned it");
        turns();
        let click = |a: &mut App, x: f32, y: f32| {
            let (w, p) = (a.screens[0].input, px(a, x, y));
            push(Ev::Move(w, p.0, p.1));
            push(Ev::Press(w, Button::Left, p.0, p.1));
            push(Ev::Release(w, Button::Left, p.0, p.1));
            a.run_for(100);
        };
        let run = line.run.unwrap().offset(lr.x - line.r.x, lr.y - line.r.y);
        click(&mut a, run.x + run.w * 0.3, lr.cy());
        let set = |v: Vec<audio::Cmd>| v.into_iter().filter_map(|c| if let audio::Cmd::Session(e, v) = c { Some((e, (v * 100.0).round())) } else { None }).collect::<Vec<_>>();
        assert_eq!(set(turns()).last(), Some(&(exe("Tidal.exe"), 30.0)));
        click(&mut a, mr.cx(), mr.cy());
        assert!(turns().iter().any(|c| matches!(c, audio::Cmd::SessionMute(e, true) if *e == exe("Tidal.exe"))));
        assert!(a.st.tuned().unwrap().loud.muted);
        // The wheel on the line and on the sign; louder is never silent.
        let pop = a.screens[0].surface(Slot::Pop).unwrap().rect;
        wheel(&mut a, Slot::Pop, lr.cy() - pop.y, 120);
        assert_eq!(set(turns()), [(exe("Tidal.exe"), 32.0)]);
        assert!(!a.st.tuned().unwrap().loud.muted);
        // With the arrows, too.
        for _ in 0..40 {
            push(Ev::Key(VK_TAB.0));
            a.run_for(30);
            let (_, slot, p) = a.focus.unwrap();
            if matches!(a.screens[0].spot(slot, p).unwrap().0.act, Act::Slide(Slide::Music)) {
                break;
            }
        }
        turns();
        push(Ev::Key(VK_LEFT.0));
        a.run_for(50);
        assert!(set(turns()).last().is_some_and(|s| s.1 < 32.0));

        // Spotify begins on a phone. For a moment nobody can know that; then the line is gone, as no account is connected.
        a.track(Some(song("Spotify.exe", true)));
        a.run_for(50);
        assert!(by(&turns()).contains(&("Spotify.exe".to_string(), 0)));
        a.heard(heard("Spotify.exe", Some(loud(0.5)), false));
        a.run_for(950);
        assert!(a.st.tuned().is_some(), "it may only have begun");
        a.run_for(300);
        assert!(by(&turns()).contains(&("Spotify.exe".to_string(), 0)), "asked once more");
        a.heard(heard("Spotify.exe", Some(loud(0.5)), false));
        a.run_for(300);
        assert_eq!(a.st.tuned(), None);
        assert!(its(&a).is_none(), "a line that does nothing");
        // With an account it is the volume of the phone, and nothing here is turned.
        a.st.music = smooth_core::music::Music::new(Link::On);
        let phone = |volume| Event::Answer(Ask::Device, Ok(Box::new(Answer::Device(Some(Device { name: "Phone".into(), volume })))));
        a.spotify_says(phone(Some(40)));
        a.run_for(300);
        assert_eq!(a.st.tuned().map(|t| (t.holder, t.loud, t.note)), Some((Holder::Service, loud(0.4), Some("Phone".into()))));
        a.close(false);
        a.run_for(500);
        turns();
        for _ in 0..3 {
            wheel(&mut a, slot, 0.0, 120);
        }
        assert!(a.st.tuned().unwrap().loud.volume > 0.44 && by(&turns()).iter().all(|t| t.1 == 0));
        assert!(a.st.tune.busy && a.st.tune.late, "one after the other");
        a.spotify_says(Event::Answer(Ask::Loud(42), Ok(Box::new(Answer::Done))));
        assert!(a.st.tune.busy && !a.st.tune.late, "and then the latest");
        assert!(a.st.level.as_ref().is_some_and(|l| l.over && l.note.as_deref() == Some("Phone")));
        a.spotify_says(Event::Answer(Ask::Loud(46), Err(Fault::Refused)));
        assert_eq!(a.st.tuned(), None, "it cannot be turned after all");
        // It is heard here again.
        a.heard(heard("Spotify.exe", Some(loud(0.5)), true));
        assert_eq!(a.st.tuned().map(|t| t.holder), Some(Holder::Program));
        a.loud_over();

        // YouTube Music: all of the browser, until the page says how loud its own player is.
        let t = song("Chrome", true);
        a.st.sites.insert((t.app.clone(), t.title.clone()), smooth_core::sites::TUBE);
        a.track(Some(t));
        a.run_for(50);
        a.heard(heard("Chrome", Some(loud(0.8)), true));
        assert_eq!(a.st.tuned().map(|t| t.holder), Some(Holder::Browser));
        a.st.web.link = Link::On;
        a.tab_loud(Some(loud(0.5)));
        assert_eq!(a.st.tuned().map(|t| (t.holder, t.loud)), Some((Holder::Tab, loud(0.5))));
        turns();
        wheel(&mut a, slot, 0.0, 120);
        let now = a.st.tuned().unwrap().loud;
        assert!(now.volume > 0.51 && turns().is_empty(), "the other tabs keep theirs");
        // The answer to an older turn does not pull it back, and what is said later counts.
        a.tab_loud(Some(loud(0.5)));
        assert_eq!(a.st.tuned().unwrap().loud, now);
        a.tab_loud(Some(now));
        a.run_for(800);
        assert_eq!(a.st.tuned().unwrap().loud, now);
        a.tab_loud(Some(loud(0.2)));
        assert_eq!(a.st.tuned().unwrap().loud, loud(0.2), "turned on the page");
        a.tab_gone();
        assert_eq!(a.st.tuned().map(|t| t.holder), Some(Holder::Browser));
        a.loud_over();

        // Nothing plays: nothing to turn, and the computer stays as it is.
        a.track(None);
        a.run_for(100);
        turns();
        wheel(&mut a, slot, 0.0, 120);
        assert!(turns().is_empty() && a.st.level.is_none());
        assert_eq!((a.st.sound.volume, a.st.sound.muted), all);
    }
}
