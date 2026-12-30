// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! BetterTrumpet, if it is there: which app plays through which output, and its presets. Nothing here is needed for the sound,
//! and nobody is asked while nobody looks. What it says is read in `core/trumpet.rs`.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::loud::who;
use crate::overlay::Slot;
use crate::state::*;
use crate::ui::g;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::search::{Name, Query};
use smooth_core::trumpet::{preset_name, taken, Known, Trouble, Wish, NAME, OPEN_MIXER, OPEN_SETTINGS};
use smooth_platform::audio;
use smooth_platform::trumpet::{self as os, Ask, Event};
use smooth_platform::{tray, util};

/// After somebody has started it from here: how often to look whether it is ready, and when.
const TRIES: u8 = 8;
const AGAIN: u64 = 1500;

/// Our own mixer, above its widget.
pub const PANEL: What = What::Widget(Island::Trumpet);

/// What the views know of it.
#[derive(Clone, Default)]
pub struct Trumpet {
    pub running: bool,
    pub known: Option<Known>,
    /// It runs, but there is no talking to it.
    pub mute: bool,
    /// The programs an app of the dock is heard from.
    pub heard: Option<(String, Vec<String>)>,
    /// The program whose outputs lie on our mixer; nothing in it: those of all of the sound.
    pub routing: Option<String>,
    /// A new preset is being given its name.
    pub naming: bool,
}
impl Trumpet {
    pub fn known(&self) -> Option<&Known> {
        self.known.as_ref().filter(|_| self.running)
    }
}
/// It is on this computer, by its place in the Start menu.
pub fn installed(st: &State) -> Option<&str> {
    st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(NAME)).map(|a| a.id.as_str())
}
/// Its icon beside the clock, which is the only way to its mixer.
pub fn icon(st: &State) -> Option<usize> {
    let its = |key: &str| key.strip_prefix("app:").is_some_and(|k| k.to_lowercase().starts_with("bettertrumpet:"));
    st.tray.iter().position(|i| its(&i.pin_key) && !i.is_kept() && !i.hidden)
}
/// Whether it runs, as far as that can be seen without asking anybody: its icon beside the clock comes and goes with it.
pub fn awake(st: &State) -> bool {
    icon(st).is_some() || st.tray.is_empty() && st.trumpet.running
}
/// Its settings can be opened from here: it knows the word for that, or they are in the menu of its icon.
pub fn settings(st: &State) -> bool {
    st.trumpet.known().is_some_and(|k| k.can(OPEN_SETTINGS)) || awake(st) && icon(st).is_some()
}
pub fn mixer(st: &State) -> bool {
    st.trumpet.known().is_some_and(|k| k.can(OPEN_MIXER)) || icon(st).is_some()
}
/// Whoever has it is asked once whether the widget is to be on the bar. Nothing is put there by itself.
pub fn offers(st: &State) -> bool {
    st.trumpet.known().is_some() && !st.cfg.bar.trumpet_offered && !st.anywhere(Island::Trumpet)
}
/// The programs behind an app of the dock, or the one with this path. `None`: Windows has not said yet.
pub fn programs<'a>(st: &'a State, id: &'a str) -> Option<Vec<&'a str>> {
    match &st.trumpet.heard {
        Some((app, all)) if app == id => Some(all.iter().map(String::as_str).collect()),
        _ => st.sound.sessions.iter().any(|s| s.exe == id).then(|| vec![id]),
    }
}
/// The output these can be heard from.
pub fn output<'a>(st: &'a State, exes: &[&str]) -> Option<&'a str> {
    st.sound.sessions.iter().find(|s| exes.iter().any(|e| s.exe.eq_ignore_ascii_case(e))).and_then(|s| s.on.first()).map(String::as_str)
}

/// What typing in Start finds: outputs of Windows by name, and presets.
pub fn hits(st: &State, typed: &str) -> Vec<Hit> {
    if typed.chars().count() < 2 {
        return vec![];
    }
    let q = Query::new(typed);
    let score = |name: &str, called: &[&str]| called.iter().map(|c| format!("{c} {name}")).chain([name.to_string()]).filter_map(|n| q.score(&Name::new(&n))).max();
    let hit = |title: &str, sub: &str, glyph, kind, act, score| Hit { title: title.into(), sub: sub.into(), icon: IconRef::Glyph(glyph), act, kind, more: vec![], score };
    let presets = st.trumpet.known().into_iter().flat_map(|k| &k.presets);
    let presets =
        presets.filter_map(|p| Some(hit(&p.name, NAME, g::QUEUE, tr("Preset"), Act::Trumpet(Wish::Apply(p.name.clone())), score(&p.name, &["mode", "preset", "profil", tr("Preset")])? - 20)));
    let others = st.sound.devices.iter().filter(|d| d.id != st.sound.device);
    let outputs = others.filter_map(|d| {
        let glyph = if d.headphones { g::HEADPHONES } else { g::SPEAKER };
        Some(hit(&d.name, tr("Play the sound here"), glyph, tr("Play through"), Act::Output(d.id.clone()), score(&d.name, &["audio", tr("Sound"), tr("Play through")])? - 30))
    });
    presets.chain(outputs).collect()
}

/// What the program itself remembers about it.
#[derive(Default)]
pub struct Follow {
    watching: bool,
    /// A slider of the volume can be seen.
    slider: bool,
    looking: bool,
    hearing: bool,
    asked: Option<String>,
    tries: u8,
}

impl App {
    /// Whoever looks at the sound sees it as it is now, and only as long as somebody looks there is anything to know.
    pub fn keep_sounds(&mut self) {
        self.keep_tune();
        self.keep_list();
        self.keep_jumps();
        let menu = self.shown.menu.as_ref().and_then(|m| if let What::Menu(m) = &m.what { Some(m) } else { None });
        let ours = self.panel() == Some(&PANEL);
        let page = matches!(self.panel(), Some(What::Start | What::Quick(_))) || ours || self.settings_page() == Some(Page::Music);
        let looking = page || matches!(menu, Some(Menu::App(_) | Menu::Output(_)));
        let asked = menu.and_then(|m| if let Menu::App(id) | Menu::Output(id) = m { Some(id.clone()) } else { None });
        if std::mem::replace(&mut self.follow.looking, looking) != looking && looking {
            self.meet_trumpet();
        }
        let list = matches!(self.panel(), Some(What::Quick(Quick::Sound))) || ours || self.st.mixer && self.panel() == Some(&What::Quick(Quick::Main));
        let watch = list || self.tune_listens() || asked.is_some() && self.st.trumpet.running;
        if std::mem::replace(&mut self.follow.watching, watch) != watch {
            let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        }
        let slider = ours || matches!(self.panel(), Some(What::Quick(_) | What::Player));
        if std::mem::replace(&mut self.follow.slider, slider) != slider {
            let _ = self.to.audio.send(audio::Cmd::Slider(slider));
        }
        // After the list itself is wanted: without that there is nothing to listen to.
        let hear = ours && self.awake() && !self.motion.reduced;
        if std::mem::replace(&mut self.follow.hearing, hear) != hear {
            let _ = self.to.audio.send(audio::Cmd::Hear(hear));
            if !hear {
                self.st.peaks.clear();
            }
        }
        if self.follow.asked != asked {
            // A path is a row of the mixer, and that is known already.
            if let Some(id) = asked.as_ref().filter(|id| self.st.trumpet.running && self.st.tasks.iter().any(|t| t.id == **id)) {
                let _ = self.to.audio.send(audio::Cmd::Turn(who(&self.st, id), 0));
            }
            self.follow.asked = asked;
        }
    }
    /// Is it there? That takes no time; what it knows comes later.
    fn meet_trumpet(&mut self) {
        let there = if self.run.hands_off { self.st.trumpet.running } else { os::there() };
        if self.st.trumpet.running != there {
            let routing = self.st.trumpet.routing.take();
            self.st.trumpet = Trumpet { running: there, routing, ..Default::default() };
            self.dirty |= topic::SOUND | topic::VIEW;
        }
        if there {
            self.ask_trumpet(Ask::Look);
        }
    }
    fn ask_trumpet(&mut self, a: Ask) {
        // Tests put somebody there who only listens.
        if self.run.hands_off && self.to.trumpet.is_none() {
            return;
        }
        let _ = self.to.trumpet.get_or_insert_with(|| os::start(self.link.post(Msg::Trumpet))).send(a);
    }
    pub fn preset(&mut self, w: Wish) {
        if matches!(self.panel(), Some(What::Start)) {
            self.close(true);
        }
        if let (Wish::Apply(name), Some(k)) = (&w, &mut self.st.trumpet.known) {
            // The mark is there at once; what it says afterwards is what counts.
            k.presets.iter_mut().for_each(|p| p.last = p.name == *name);
            self.dirty |= topic::SOUND | topic::VIEW;
        }
        self.ask_trumpet(Ask::Do(w));
    }
    /// How loud each app is right now.
    pub fn peaks(&mut self, p: audio::Peaks) {
        // Some may have been on their way when the panel closed.
        if !self.follow.hearing || self.st.peaks == p {
            return;
        }
        self.st.peaks = p;
        for s in &mut self.screens {
            let _ = s.glow(&self.st, self.motion);
        }
    }
    /// The list of outputs on the mixer. It goes with what it is about, and stays beside the line it belongs to.
    fn keep_list(&mut self) {
        let who = match self.shown.menu.as_ref().map(|m| &m.what) {
            Some(What::Menu(Menu::Places(who))) => Some(who.clone()),
            _ => None,
        };
        let there = match &who {
            Some(Some(exe)) => self.st.sound.sessions.iter().any(|s| s.exe == *exe),
            Some(None) => !self.st.sound.devices.is_empty(),
            None => true,
        };
        if !there || who.is_some() && self.panel() != Some(&PANEL) {
            self.close_menu();
            return self.keep_list();
        }
        let now = who.as_ref().map(|w| w.clone().unwrap_or_default());
        if std::mem::replace(&mut self.st.trumpet.routing, now.clone()) != now {
            self.dirty |= topic::VIEW;
        }
        if let (Some(who), Some(p)) = (who, &mut self.shown.menu) {
            let line = self.screens.iter().find(|s| s.m.id == p.monitor).and_then(|s| {
                let leads = |f: &crate::ui::Spot| f.role != crate::ui::Role::Text && matches!(&f.act, Act::Open(What::Menu(Menu::Places(w))) if *w == who);
                let mut slots = [Slot::Pop, Slot::Bar(Island::Trumpet)].into_iter();
                slots.find_map(|slot| s.surface(slot)?.page.order().into_iter().filter_map(|x| s.spot(slot, x)).find(|x| leads(x.0)).map(|x| x.1))
            });
            if let Some(r) = line.filter(|r| *r != p.from) {
                p.from = r;
                self.dirty |= topic::VIEW;
            }
        }
    }
    pub fn name_preset(&mut self, on: bool) {
        self.st.trumpet.naming = on;
        self.st.drafts.insert(Field::Preset, TextBox::default());
        self.set_field(on.then_some(Field::Preset));
        self.dirty |= topic::VIEW | topic::EDIT;
    }
    pub fn save_preset(&mut self) {
        let (Some(name), Some(k)) = (preset_name(self.st.draft(Field::Preset)), self.st.trumpet.known()) else { return };
        // The panel says why.
        if !taken(&k.presets, &name) {
            self.ask_trumpet(Ask::Do(Wish::Save(name)));
        }
    }
    /// Escape goes back step by step. `false`: there is nothing to go back from.
    pub fn fold_mixer(&mut self) -> bool {
        if self.panel() != Some(&PANEL) {
            return false;
        }
        if self.st.trumpet.naming {
            self.name_preset(false);
            return true;
        }
        self.dirty |= topic::VIEW;
        self.st.unfolded.pop().is_some()
    }
    /// The panel has closed: the next time it is as it always is.
    pub fn leave_mixer(&mut self) {
        (self.st.trumpet.naming, self.st.trumpet.routing) = (false, None);
        self.st.drafts.remove(&Field::Preset);
        self.st.unfolded.clear();
    }
    /// Its settings. Up to 3.5 there is no word for that: they are a line in the menu of its icon, so that menu is asked for as if
    /// the icon had been clicked, and the line is chosen the way a screen reader does it. If it is not found, the menu is there.
    pub fn trumpet_settings(&mut self, at: At) {
        if self.st.trumpet.known().is_some_and(|k| k.can(OPEN_SETTINGS)) {
            self.close(false);
            return self.ask_trumpet(Ask::Do(Wish::Settings));
        }
        let Some(i) = icon(&self.st) else { return };
        if self.run.hands_off {
            return;
        }
        let pid = tray::owner_pid(&self.st.tray[i]);
        self.tray_icon(i, at, tray::Click::Right);
        if pid != 0 {
            util::thread("trumpet settings", move || {
                os::settings_from_menu(pid);
            });
        }
    }
    pub fn trumpet_mixer(&mut self, at: At) {
        if self.st.trumpet.known().is_some_and(|k| k.can(OPEN_MIXER)) {
            self.close(false);
            return self.ask_trumpet(Ask::Do(Wish::Mixer));
        }
        if let Some(i) = icon(&self.st) {
            self.act(Act::Tray(i), at);
        }
    }
    /// An app, or the program with this path, to another output.
    pub fn route(&mut self, id: &str, to: &str) {
        let exes: Vec<String> = programs(&self.st, id).unwrap_or_default().into_iter().map(String::from).collect();
        let known = self.st.trumpet.known().cloned().unwrap_or_default();
        let wishes: Vec<Wish> = exes.iter().flat_map(|e| known.moves(e, to)).collect();
        if wishes.is_empty() {
            self.say(tr("That did not work"), tr("BetterTrumpet knows another app or another output with the same name."));
        }
        wishes.into_iter().for_each(|w| self.ask_trumpet(Ask::Do(w)));
    }
    /// It has been started from here.
    pub fn start_trumpet(&mut self) {
        let Some(id) = installed(&self.st).map(String::from) else { return };
        self.follow.tries = TRIES;
        self.later(Tick::Trumpet, AGAIN);
        self.launch(id, false);
    }
    pub fn trumpet_again(&mut self) {
        self.meet_trumpet();
        self.follow.tries = self.follow.tries.saturating_sub(1);
        let ready = self.st.trumpet.known().is_some_and(|k| !k.starting);
        if !ready && self.follow.tries > 0 && self.follow.looking {
            self.later(Tick::Trumpet, AGAIN);
        }
    }
    pub fn trumpet_said(&mut self, e: Event) {
        match e {
            Event::Known(r) => {
                let t = &mut self.st.trumpet;
                let was = (t.running, t.mute, t.known.take());
                (t.running, t.mute) = (r != Err(Trouble::Away), !matches!(r, Ok(_) | Err(Trouble::Away)));
                t.known = r.ok();
                if was != (t.running, t.mute, t.known.clone()) {
                    self.refresh_search();
                    self.dirty |= topic::SOUND | topic::VIEW | topic::SEARCH;
                }
            }
            Event::Done(Wish::Move(..) | Wish::Exact(..) | Wish::Settings | Wish::Mixer, Ok(_)) => {}
            // It is gone from among the others in a moment.
            Event::Done(Wish::Delete(_), Ok(_)) => {}
            // The new one stands among the others in a moment.
            Event::Done(Wish::Save(_), Ok(_)) => {
                if self.st.trumpet.naming {
                    self.name_preset(false);
                }
            }
            // In our own mixer the mark says it.
            Event::Done(_, Ok(_)) if self.panel() == Some(&PANEL) => {}
            // It says nothing itself when it was told by somebody else.
            Event::Done(w, Ok(name)) => {
                let name = name.or(if let Wish::Apply(n) = w { Some(n) } else { None }).unwrap_or_default();
                self.say(&name, tr("This preset is on now"));
            }
            Event::Done(_, Err(t)) => {
                let why = match t {
                    Trouble::Away => tr("BetterTrumpet is not running"),
                    Trouble::Taken => tr("There is already a preset with this name"),
                    Trouble::Refused(_) => tr("BetterTrumpet could not do it"),
                    _ => tr("BetterTrumpet does not answer"),
                };
                self.say(tr("That did not work"), why);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use crate::overlay::Slot;
    use crate::surface::Place;
    use smooth_core::config::{Config, Glass, Width};
    use smooth_core::trumpet::{BY_ID, DEFAULT};
    use std::sync::mpsc::Receiver;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    /// The mixer by hand: `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_mixer_by_hand -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_mixer_by_hand() {
        use crate::win::{push, Button, Ev};
        use smooth_core::{rect, Rect};
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.bar.order = vec![Island::Status, Island::Trumpet];
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let ((tx, sound), (asks, asked)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
        (a.to.audio, a.to.trumpet) = (tx, Some(asks));
        a.run_for(300);
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, "trumpet-panel-back-rest").unwrap();
        (a.st.sound, a.st.trumpet, a.st.tray, a.st.wins, a.st.names) = (st.sound, st.trumpet, st.tray, st.wins, st.names);
        a.dirty |= topic::ALL;
        let at = a.keyboard();
        a.act(Act::Toggle(PANEL), at);
        a.run_for(700);

        let app = |n: &str| format!(r"C:\Demo\{n}.exe");
        let places = |who: Option<String>| Act::Open(What::Menu(Menu::Places(who)));
        // The last one that does this: what is for the pointer only comes first.
        let spot = |a: &App, slot: Slot, is: &dyn Fn(&Act) -> bool| {
            let s = &a.screens[0];
            let all: Vec<_> = s.surface(slot).unwrap().page.order().into_iter().filter_map(|p| s.spot(slot, p)).filter(|x| is(&x.0.act)).map(|(s, r)| (s.clone(), r)).collect();
            all.last().unwrap_or_else(|| panic!("nothing like that in {slot:?}")).clone()
        };
        let slide = |n: &str| {
            let n = app(n);
            move |x: &Act| matches!(x, Act::Slide(Slide::App(e)) if *e == n)
        };
        let list = |who: Option<&str>| {
            let who = who.map(app);
            move |x: &Act| matches!(x, Act::Open(What::Menu(Menu::Places(w))) if *w == who)
        };
        let send = |a: &mut App, e: Ev| {
            push(e);
            a.run_for(20)
        };
        let px = |a: &App, x: f32, y: f32| {
            let s = &a.screens[0];
            (s.m.x + (x * s.scale) as i32, s.m.y + (y * s.scale) as i32)
        };
        let drag = |a: &mut App, b: Button, (x, y): (f32, f32), to: f32| {
            let (w, p, q) = (a.screens[0].input, px(a, x, y), px(a, to, y));
            send(a, Ev::Move(w, p.0, p.1));
            send(a, Ev::Press(w, b, p.0, p.1));
            if p != q {
                send(a, Ev::Move(w, (p.0 + q.0) / 2, p.1));
                send(a, Ev::Move(w, q.0, q.1));
            }
            send(a, Ev::Release(w, b, q.0, q.1));
        };
        let click = |a: &mut App, r: Rect| drag(a, Button::Left, (r.cx(), r.cy()), r.cx());
        let loud = |a: &App, n: &str| a.st.sound.sessions.iter().find(|s| s.exe == app(n)).map(|s| (s.volume, s.muted)).unwrap();
        let whole = |a: &App| a.screens[0].surface(Slot::Pop).unwrap().rect;
        let open = |a: &App| a.st.trumpet.routing.clone();
        let size = whole(&a);

        // On the line it goes to the finger, on the name it goes along with it.
        let (s, r) = spot(&a, Slot::Pop, &slide("Spotify"));
        let line = s.run.unwrap().offset(r.x - s.r.x, r.y - s.r.y);
        drag(&mut a, Button::Left, (line.x + line.w * 0.2, r.cy()), line.x + line.w * 0.5);
        assert!((loud(&a, "Spotify").0 - 0.5).abs() < 0.02, "{:?}", loud(&a, "Spotify"));
        drag(&mut a, Button::Left, (r.x + 60.0, r.cy()), r.x + 60.0 + line.w * 0.25);
        assert!((loud(&a, "Spotify").0 - 0.75).abs() < 0.03, "{:?}", loud(&a, "Spotify"));
        // Two quick pulls are no double click, a double click is all of it, and so is the middle button.
        a.run_for(600);
        let name = rect(r.x + 50.0, r.y, 20.0, r.h);
        click(&mut a, name);
        assert!((loud(&a, "Spotify").0 - 0.75).abs() < 0.03);
        click(&mut a, name);
        assert_eq!(loud(&a, "Spotify").0, 1.0);
        let (_, h) = spot(&a, Slot::Pop, &slide("Helium"));
        drag(&mut a, Button::Middle, (h.x + 60.0, h.cy()), h.x + 60.0);
        assert_eq!(loud(&a, "Helium").0, 1.0);
        // The wheel anywhere on the line; it brings back what was muted.
        let (_, q) = spot(&a, Slot::Pop, &slide("Steam"));
        let p = px(&a, q.x + 60.0, q.cy());
        let w = a.screens[0].input;
        send(&mut a, Ev::Move(w, p.0, p.1));
        send(&mut a, Ev::Wheel(w, 120, p.0, p.1));
        assert!(loud(&a, "Steam").0 > 0.3 && !loud(&a, "Steam").1);
        // The picture mutes.
        let mute = app("Spotify");
        let (_, m) = spot(&a, Slot::Pop, &|x| matches!(x, Act::MuteApp(e, _) if *e == mute));
        assert_eq!(m.h, 28.0);
        click(&mut a, m);
        assert!(loud(&a, "Spotify").1 || sound.try_iter().any(|c| matches!(c, audio::Cmd::SessionMute(e, true) if e == mute)));
        a.run_for(600);

        // One click opens a list, the next one that of another app at once, the third chooses.
        let (_, one) = spot(&a, Slot::Pop, &list(Some("Spotify")));
        let (_, two) = spot(&a, Slot::Pop, &list(Some("Discord")));
        click(&mut a, one);
        a.run_for(250);
        assert_eq!(open(&a), Some(app("Spotify")));
        click(&mut a, two);
        a.run_for(250);
        assert_eq!(open(&a), Some(app("Discord")));
        let l = a.screens[0].surface(Slot::Menu).unwrap().rect;
        assert!(l.right() < two.x && l.y < two.cy() && l.bottom() > two.cy());
        // The wheel turns nothing behind it.
        let before = loud(&a, "Steam");
        send(&mut a, Ev::Wheel(w, 120, p.0, p.1));
        assert_eq!(loud(&a, "Steam"), before);
        let (_, c) = spot(&a, Slot::Menu, &|x| matches!(x, Act::Route(_, id) if id == "c"));
        asked.try_iter().for_each(drop);
        click(&mut a, c);
        a.run_for(250);
        assert_eq!((open(&a), a.shown.menu.is_none()), (None, true));
        assert!(asked.try_iter().any(|x| matches!(x, Ask::Do(w) if w.line().contains("--device-id \"c\""))));
        // All of the sound: by its name, too. A click beside it only closes it.
        let (s, _) = spot(&a, Slot::Pop, &|x| matches!(x, Act::Slide(Slide::Volume)));
        assert!(s.r.h >= 28.0);
        let (_, to) = spot(&a, Slot::Pop, &list(None));
        click(&mut a, rect(size.x + 70.0, to.y, 10.0, to.h));
        a.run_for(250);
        assert_eq!(open(&a).as_deref(), Some(""));
        let l = a.screens[0].surface(Slot::Menu).unwrap().rect;
        assert!(l.y > to.bottom() && l.right() < to.x);
        let was = loud(&a, "Helium");
        click(&mut a, rect(h.x + 60.0, h.y, 4.0, h.h));
        assert!(open(&a).is_none() && loud(&a, "Helium") == was);
        a.run_for(250);
        click(&mut a, to);
        a.run_for(250);
        let (_, b) = spot(&a, Slot::Menu, &|x| matches!(x, Act::Output(id) if id == "b"));
        sound.try_iter().for_each(drop);
        click(&mut a, b);
        assert!(open(&a).is_none() && sound.try_iter().any(|c| matches!(c, audio::Cmd::Device(d) if d == "b")));
        assert_eq!(whole(&a), size);

        // By keyboard: in, out, and back where one was.
        let key = |a: &mut App, k: VIRTUAL_KEY| {
            push(Ev::Key(k.0));
            a.run_for(200)
        };
        let on = |a: &App| {
            let (_, slot, p) = a.focus.unwrap();
            a.screens[0].spot(slot, p).unwrap().0.clone()
        };
        let mut names = vec![];
        for _ in 0..60 {
            key(&mut a, VK_TAB);
            let s = on(&a);
            names.push(format!("{:?} {} {}", s.role, s.label, s.detail));
            assert!(!s.label.is_empty());
            if matches!(&s.act, Act::Open(What::Menu(Menu::Places(Some(e)))) if *e == app("Spotify")) {
                break;
            }
        }
        println!("{names:#?}");
        key(&mut a, VK_RETURN);
        assert_eq!(open(&a), Some(app("Spotify")));
        key(&mut a, VK_ESCAPE);
        assert!(open(&a).is_none() && matches!(on(&a).act, x if matches!((&x, &places(Some(app("Spotify")))), (Act::Open(a), Act::Open(b)) if a == b)));
        key(&mut a, VK_RETURN);
        key(&mut a, VK_DOWN);
        key(&mut a, VK_DOWN);
        key(&mut a, VK_RETURN);
        assert!(open(&a).is_none() && matches!(on(&a).act, Act::Open(What::Menu(Menu::Places(Some(_))))), "{:?}", on(&a).label);
        // A preset: Delete asks, and only the answer takes it away.
        for _ in 0..60 {
            key(&mut a, VK_TAB);
            if on(&a).label == "Jeu" {
                break;
            }
        }
        asked.try_iter().for_each(drop);
        key(&mut a, VK_DELETE);
        assert!(matches!(&a.shown.menu.as_ref().unwrap().what, What::Menu(Menu::Preset(n)) if n == "Jeu") && asked.try_iter().next().is_none());
        key(&mut a, VK_DOWN);
        key(&mut a, VK_RETURN);
        assert!(asked.try_iter().any(|x| matches!(x, Ask::Do(Wish::Delete(n)) if n == "Jeu")) && a.shown.menu.is_none());
        assert_eq!(whole(&a), size);
    }

    /// The whole program with either version. Nothing gets to the real sound, nor to BetterTrumpet.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_mixer_says -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn the_mixer_says_what_either_version_understands() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Status, Island::Trumpet];
        cfg.bar.sizes.insert(Island::Trumpet, Width::Wide);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let ((tx, sound), (asks, asked)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
        (a.to.audio, a.to.trumpet) = (tx, Some(asks));
        a.run_for(300);
        let press = |a: &mut App, act: Act| {
            let at = a.keyboard();
            a.act(act, at);
            a.run_for(40);
        };
        let done = |rx: &Receiver<Ask>| rx.try_iter().filter_map(|x| if let Ask::Do(w) = x { Some(w.line()) } else { None }).collect::<Vec<_>>();
        let told = |rx: &Receiver<audio::Cmd>| {
            let name = |c| match c {
                audio::Cmd::Watch(on) => Some(("watch", on)),
                audio::Cmd::Hear(on) => Some(("hear", on)),
                audio::Cmd::ToggleMute => Some(("mute", true)),
                audio::Cmd::Step(n) => Some(("step", n > 0)),
                _ => None,
            };
            rx.try_iter().filter_map(name).collect::<Vec<_>>()
        };
        let demo = |a: &mut App, view: &str| {
            let mut st = crate::render::demo(true, None, None);
            crate::render::pick(&mut st, view).unwrap();
            (a.st.sound, a.st.trumpet, a.st.tray, a.st.wins, a.st.names) = (st.sound, st.trumpet, st.tray, st.wins, st.names);
            a.dirty |= topic::ALL;
            a.run_for(60);
        };
        let discord = r"C:\Demo\Discord.exe";

        // On the bar: the wheel and the middle button, and the same button opens and closes.
        demo(&mut a, "trumpet-panel");
        told(&sound);
        let r = a.screens[0].island(Island::Trumpet).unwrap();
        assert!(r.w > 100.0);
        let slot = Slot::Bar(Island::Trumpet);
        assert!(matches!(a.screens[0].hit(&a.st, r.cx(), r.cy()), Some((s, Some(Place::Chrome(_)))) if s == slot));
        a.volume(1);
        press(&mut a, Act::Mute);
        assert_eq!(told(&sound), [("step", true), ("mute", true)]);
        press(&mut a, Act::Toggle(PANEL));
        assert!(a.panel() == Some(&PANEL));
        assert_eq!(told(&sound), [("watch", true), ("hear", true)], "levels are only read while it is open");

        // 3.5: by name, no way back to the default, and its settings are in its menu.
        demo(&mut a, "trumpet-panel");
        done(&asked);
        press(&mut a, Act::Route(discord.into(), "c".into()));
        assert_eq!(done(&asked), [r#"set-device "Discord" "PV27QHD (NVIDIA High Definition Audio)""#]);
        assert!(a.st.trumpet.known().unwrap().moves(discord, DEFAULT).is_empty() && settings(&a.st));
        press(&mut a, Act::TrumpetSettings);
        assert!(done(&asked).is_empty(), "it does not know that word, and would take it for a preset");

        // The mark moves at once. Levels paint nothing.
        press(&mut a, Act::Trumpet(Wish::Apply("Jeu".into())));
        assert_eq!(done(&asked), [r#"apply-profile "Jeu""#]);
        assert_eq!(a.st.trumpet.known().unwrap().presets.iter().filter(|p| p.last).map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Jeu"]);
        a.run_for(500);
        a.peaks(vec![(discord.into(), 12)]);
        assert!(a.dirty == 0 && a.st.peaks.len() == 1);

        // A new preset: a name that is taken is not sent.
        press(&mut a, Act::PresetName(true));
        assert_eq!(a.st.field, Some(Field::Preset));
        for (typed, sent) in [("réunion", vec![]), ("  ", vec![]), ("--Soir \"calme\"", vec![r#"save "Soir calme""#])] {
            a.st.drafts.insert(Field::Preset, TextBox::new(typed));
            press(&mut a, Act::Submit(Field::Preset));
            assert_eq!(done(&asked), sent, "{typed}");
            assert!(a.st.trumpet.naming);
        }
        a.trumpet_said(Event::Done(Wish::Save("Soir calme".into()), Ok(None)));
        assert!(!a.st.trumpet.naming && a.st.field.is_none());

        // Escape goes back step by step, and closes last.
        let escape = |a: &mut App| {
            crate::win::push(crate::win::Ev::Key(VK_ESCAPE.0));
            a.run_for(60);
        };
        press(&mut a, Act::Unfold(crate::views::trumpet::QUIET));
        press(&mut a, Act::PresetName(true));
        let places = |who: Option<&str>| What::Menu(Menu::Places(who.map(String::from)));
        press(&mut a, Act::Open(places(Some(discord))));
        assert_eq!(a.st.trumpet.routing.as_deref(), Some(discord));
        let (sign, list) = (a.shown.menu.as_ref().unwrap().from, a.screens[0].surface(Slot::Menu).unwrap().rect);
        assert!(sign.w > 20.0 && list.right() < sign.x, "{list:?} beside {sign:?}");
        escape(&mut a);
        assert!(a.st.trumpet.naming && a.st.trumpet.routing.is_none() && a.shown.menu.is_none());
        escape(&mut a);
        assert!(!a.st.trumpet.naming && a.st.unfolded.len() == 1);
        // What it is about can go while it is open.
        press(&mut a, Act::Open(places(Some(discord))));
        a.st.sound.sessions.retain(|s| s.exe != discord);
        a.dirty |= topic::SOUND;
        a.run_for(60);
        assert!(a.shown.menu.is_none() && a.st.trumpet.routing.is_none() && a.panel() == Some(&PANEL));
        press(&mut a, Act::Open(places(None)));
        let tall = |a: &App| a.screens[0].surface(Slot::Menu).unwrap().rect.h;
        let (was, whole) = (tall(&a), a.screens[0].surface(Slot::Pop).unwrap().rect);
        a.st.sound.devices.pop();
        a.dirty |= topic::SOUND;
        a.run_for(60);
        assert!(tall(&a) < was && a.screens[0].surface(Slot::Pop).unwrap().rect == whole);
        a.st.sound.devices.clear();
        a.dirty |= topic::SOUND;
        a.run_for(60);
        assert!(a.shown.menu.is_none());
        // One is only taken away after a question.
        press(&mut a, Act::Open(What::Menu(Menu::Preset("Jeu".into()))));
        assert!(done(&asked).is_empty());
        press(&mut a, Act::Trumpet(Wish::Delete("Jeu".into())));
        assert_eq!(done(&asked), [r#"delete "Jeu""#]);
        a.close_menu();
        escape(&mut a);
        assert!(a.st.unfolded.is_empty() && a.panel() == Some(&PANEL));
        told(&sound);
        escape(&mut a);
        assert!(a.panel().is_none() && a.st.peaks.is_empty());
        assert_eq!(told(&sound), [("watch", false), ("hear", false)]);

        // The next one: by its process, back to the default, and with a word for its settings.
        press(&mut a, Act::Toggle(PANEL));
        demo(&mut a, "trumpet-panel-back");
        done(&asked);
        assert!([OPEN_SETTINGS, OPEN_MIXER, BY_ID].iter().all(|w| a.st.trumpet.known().unwrap().can(w)));
        press(&mut a, Act::Route(discord.into(), DEFAULT.into()));
        press(&mut a, Act::Route(discord.into(), "c".into()));
        assert_eq!(done(&asked), [r#"set-device --pid 101 --device-id "default""#, r#"set-device --pid 101 --device-id "c""#]);
        press(&mut a, Act::TrumpetSettings);
        assert!(a.panel().is_none(), "it makes room for the window");
        press(&mut a, Act::TrumpetMixer);
        assert_eq!(done(&asked), ["open-settings", "open-mixer"]);

        // Nothing is put on the bar by itself, and it is asked once.
        a.set(|c| c.bar.remove(Island::Trumpet));
        assert!(offers(&a.st));
        press(&mut a, Act::TrumpetOffer(false));
        assert!(!offers(&a.st) && !a.st.cfg.bar.order.contains(&Island::Trumpet));
        press(&mut a, Act::TrumpetOffer(true));
        assert!(a.st.cfg.bar.order.contains(&Island::Trumpet));
        // Without it the widget sleeps, and is smaller.
        demo(&mut a, "trumpet-panel-away");
        assert!(!awake(&a.st) && a.screens[0].island(Island::Trumpet).unwrap().w < 60.0);
    }
}
