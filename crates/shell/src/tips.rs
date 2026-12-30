// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The small tips about hidden gestures: what the program notices for them, when one is on show, and the one line it is. Which there are
//! and how often each may come is in `core::tips`. All but one are decided before their panel opens and are painted with it, so nothing
//! moves for them; the one about a download comes by itself over the parcel. Nothing here runs while there is nothing to say.
use crate::app::{file, App, Tick};
use crate::state::*;
use crate::ui::{keys, Ui};
use crate::views::topic;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_core::color::Color;
use smooth_core::config::{Face, Island};
use smooth_core::i18n::tr;
use smooth_core::tips::{Memory, Tally, Tip, GLANCES};
use smooth_core::writer::DISK;
use smooth_core::{rect, Rect};
use smooth_platform::{stage, util, wins};

/// So long after a download has come, and for so long.
const SETTLED: u64 = 1500;
const STAYS: u64 = 6000;
/// Whoever has pressed a key this short a time ago is writing.
const WRITES: u64 = 3000;

#[derive(Default)]
pub struct Tips {
    memory: Memory,
    /// The file has been read. Nothing is said before, and nothing written over it.
    ready: bool,
    tally: Tally,
    /// It has stood there long enough.
    seen: bool,
    /// How often Alt+Tab was left before that.
    glances: u8,
    /// In the control centre: nothing was touched, only the volume was, or something else was as well.
    touched: Option<bool>,
    /// Instead of the time of day; with it a check that nobody sees has tips as well.
    #[cfg(test)]
    pub pretend: Option<i64>,
}

impl App {
    /// The lists have been read, and this one with them.
    pub fn tips_read(&mut self, memory: Memory) {
        self.tips.memory = memory;
        self.tips.ready = true;
        if self.tips.memory.begin(self.tips_now()) {
            self.keep_tips();
        }
        self.known_by_settings();
    }
    /// The welcome has come to its end: four hours without tips from now on.
    pub fn tips_after_welcome(&mut self) {
        let now = self.tips_now();
        self.tips.memory.welcomed(now);
        self.keep_tips();
    }
    fn keep_tips(&self) {
        if self.tips.ready && !self.run.hands_off {
            DISK.keep(file("tips.json"), self.tips.memory.clone());
        }
    }
    fn tips_now(&self) -> i64 {
        #[cfg(test)]
        if let Some(t) = self.tips.pretend {
            return t;
        }
        util::now()
    }
    /// On a stage and in automatic checks there are none.
    fn tips_on(&self) -> bool {
        #[cfg(test)]
        if self.tips.pretend.is_some() {
            return self.st.cfg.general.tips && self.tips.ready;
        }
        self.st.cfg.general.tips && self.tips.ready && !stage::on() && !self.run.hands_off
    }
    /// Nobody plays, watches, talks, writes, or wants to be left alone.
    fn at_ease(&self, tip: Tip) -> bool {
        let st = &self.st;
        // These two come with a key.
        let by_key = matches!(tip, Tip::Close | Tip::Several);
        let real = !stage::on() && !self.run.hands_off;
        !(self.game
            || !self.covered.is_empty()
            || self.locked
            || self.quiet()
            || !st.in_use.microphone.is_empty()
            || self.first.is_some()
            || self.st.tour.is_some()
            || self.on_tour()
            || !by_key && real && (smooth_platform::keys::since_last() < WRITES || wins::presenting()))
    }
    /// Whether it may be shown now, with what has happened with this app.
    fn tip_due(&self, tip: Tip, of: &str) -> bool {
        let t = &self.tips;
        self.tips_on() && t.memory.open(tip) && t.tally.due(tip, of, self.tips_now()) && t.memory.may(tip, self.tips_now()) && self.at_ease(tip)
    }
    /// The one that goes with this panel, if any.
    fn tip_for(&self, what: &What, monitor: isize) -> Option<Tip> {
        let st = &self.st;
        let (tip, fits) = match what {
            What::Switch => (Tip::Close, st.switch.len() > 1),
            What::Home => (Tip::Faces, st.cfg.home.face == Face::Dial),
            What::Quick(Quick::Main) => (Tip::Volume, st.bar(monitor).has(Island::Status)),
            What::Quick(Quick::Sound) => {
                let there = |exe: &str| st.tasks_on(st.main).iter().any(|t| t.windows.iter().any(|h| st.wins.iter().any(|w| w.hwnd == *h && w.exe.eq_ignore_ascii_case(exe))));
                let one = st.sound.sessions.iter().find(|s| there(&s.exe) && self.tip_due(Tip::Mixer, &s.exe));
                return one.filter(|_| st.cfg.bar.wheel_volume).map(|_| Tip::Mixer);
            }
            What::Clips => (Tip::Several, st.clips.len() > 1),
            What::Windows(_) => (Tip::Across, st.displays.len() > 1),
            What::Notes => {
                let one = st.notes.iter().filter(|n| !n.aumid.is_empty() && !st.muted(n)).any(|n| self.tip_due(Tip::Mute, &st.sender(n)));
                return one.then_some(Tip::Mute);
            }
            _ => return None,
        };
        Some(tip).filter(|t| fits && self.tip_due(*t, ""))
    }
    /// Another panel is about to open, and is not measured yet.
    pub fn tip_with(&mut self, what: &What, monitor: isize) {
        self.tip_over();
        match what {
            What::Home => self.tip_counts(Tip::Faces, ""),
            What::Quick(Quick::Main) => self.tips.touched = None,
            _ => {}
        }
        if let Some(t) = self.tip_for(what, monitor) {
            self.show_line(t);
        }
    }
    /// Alt is down: the line is painted before anybody sees it. Says what was there, to be put back.
    pub fn tip_ahead(&mut self) -> Option<Tip> {
        let tip = self.tip_for(&What::Switch, self.st.monitor);
        std::mem::replace(&mut self.st.tip, tip)
    }
    fn show_line(&mut self, tip: Tip) {
        (self.st.tip, self.tips.seen) = (Some(tip), false);
        self.st.tip_fits.set(false);
        self.later(Tick::TipSeen, tip.row().seen);
    }
    /// It stands there for long enough to have been read.
    pub fn tip_seen(&mut self) {
        let Some(tip) = self.st.tip.filter(|_| self.st.tip_fits.get() && !self.tips.seen) else { return };
        if self.tips.memory.first(tip) {
            crate::uia::announce(self, &said(tip));
        }
        self.count_seen(tip);
    }
    fn count_seen(&mut self, tip: Tip) {
        let now = self.tips_now();
        self.tips.seen = true;
        self.tips.memory.seen(tip, now);
        self.tips.tally.clear(tip);
        self.keep_tips();
    }
    /// What it stood in has closed.
    pub fn tip_over(&mut self) {
        let Some(tip) = self.st.tip.take() else { return };
        self.cancel(Tick::TipSeen);
        self.cancel(Tick::Tips);
        if tip == Tip::Take {
            self.dirty |= topic::PLACES;
        }
        if tip == Tip::Close && !self.tips.seen && self.st.tip_fits.get() {
            self.tips.glances += 1;
            if self.tips.glances >= GLANCES {
                self.tips.glances = 0;
                self.count_seen(tip);
            }
        }
    }
    /// A panel closes.
    pub fn tip_leaves(&mut self, what: &What) {
        self.tip_over();
        if *what == What::Quick(Quick::Main) && self.tips.touched.take() == Some(false) {
            self.tip_counts(Tip::Volume, "");
        }
    }

    // What somebody does.

    /// The gesture was made, however. It is never spoken of again.
    pub fn tip_known(&mut self, tip: Tip) {
        // Read first: what is in the file is more than this.
        if !self.tips.ready || !self.tips.memory.open(tip) || !self.tips.memory.knows(tip) {
            return;
        }
        self.keep_tips();
        // The words on the clock stay with it: without them all of the face would be built anew.
        if self.st.tip == Some(tip) && tip != Tip::Faces {
            self.st.tip = None;
            self.cancel(Tick::TipSeen);
            self.cancel(Tick::Tips);
            self.dirty |= topic::VIEW | topic::PLACES;
        }
    }
    /// One more of what makes it worth saying.
    pub fn tip_counts(&mut self, tip: Tip, of: &str) {
        if self.tips.memory.open(tip) {
            let now = self.tips_now();
            self.tips.tally.count(tip, of, now);
        }
    }
    /// What the settings say by themselves.
    pub fn known_by_settings(&mut self) {
        let c = &self.st.cfg;
        let (face, muted, on) = (c.home.face != Face::Dial, !c.alerts.muted.is_empty(), c.general.tips);
        if face {
            self.tip_known(Tip::Faces);
        }
        if muted {
            self.tip_known(Tip::Mute);
        }
        if !on {
            self.tip_over();
        }
    }
    /// A slider was moved: the volume of everything, or of an app, or something else.
    pub fn tip_slid(&mut self, s: &Slide) {
        if self.panel() == Some(&What::Quick(Quick::Main)) {
            let other = *s != Slide::Volume;
            self.tips.touched = Some(self.tips.touched.unwrap_or_default() || other);
        }
        if let (Slide::App(exe), true) = (s, self.tips.memory.open(Tip::Mixer)) {
            let now = self.tips_now();
            self.tips.tally.count_apart(Tip::Mixer, exe, now);
        }
    }
    /// Something was pressed. In the control centre it was not only about the volume then.
    pub fn tip_pressed(&mut self, a: &Act) {
        if self.panel() == Some(&What::Quick(Quick::Main)) && !matches!(a, Act::None | Act::Slide(_) | Act::Toggle(What::Quick(_))) {
            self.tips.touched = Some(true);
        }
    }
    /// Of the windows that are there now: was one of them taken to another screen by its title?
    pub fn tip_moved(&mut self, list: &[wins::Win]) {
        let h = wins::DRAGGED.load(std::sync::atomic::Ordering::Relaxed);
        if h == 0 {
            return;
        }
        let at = |all: &[wins::Win]| all.iter().find(|w| w.hwnd == h).map(|w| w.monitor);
        if let (Some(a), Some(b)) = (at(&self.st.wins), at(list)) {
            if a != b {
                wins::DRAGGED.store(0, std::sync::atomic::Ordering::Relaxed);
                self.tip_counts(Tip::Across, "");
            }
        }
    }
    /// A download has come.
    pub fn tip_arrives(&mut self) {
        if self.tips_on() && self.tips.memory.may(Tip::Take, self.tips_now()) && self.st.tip.is_none() {
            self.later(Tick::Tips, SETTLED);
        }
    }
    /// It lies there, or the line over it was there for long enough.
    pub fn tip_turns(&mut self) {
        if self.st.tip == Some(Tip::Take) {
            return self.tip_over();
        }
        let free = self.shown.panel.is_none() && self.shown.menu.is_none() && self.shown.tip.is_none();
        let there = self.st.arrivals.on.is_some_and(|id| !self.in_the_bar(id)) && !self.st.arrivals.open && self.st.arrivals.newest().is_some();
        if free && there && self.st.tip.is_none() && self.tip_due(Tip::Take, "") {
            self.show_line(Tip::Take);
            self.later(Tick::Tips, STAYS);
            self.dirty |= topic::PLACES;
        }
    }
}

// What it looks like.

/// All of it in words, for whoever hears it.
pub fn said(tip: Tip) -> String {
    tr(tip.row().says[0]).replace("{}", &key(tip))
}
fn key(tip: Tip) -> String {
    match tip {
        Tip::Close => keys("Del"),
        Tip::Several => tr("Ctrl").into(),
        _ => String::new(),
    }
}
const SIZE: f32 = 12.0;
const AIR: f32 = 6.0;
/// What the hand does, as a sign before the words.
#[derive(Clone, Copy, PartialEq)]
enum Sign {
    Wheel,
    Right,
    Drag,
}
/// The first of the two sentences that has room.
struct Line {
    before: String,
    key: Option<(String, f32)>,
    after: String,
    sign: Option<Sign>,
    w: f32,
}
fn plan(measure: impl Fn(&str, f32, u16) -> f32, tip: Tip, room: f32) -> Option<Line> {
    let sign = match tip {
        Tip::Close | Tip::Several => None,
        Tip::Volume | Tip::Mixer => Some(Sign::Wheel),
        Tip::Faces | Tip::Mute => Some(Sign::Right),
        Tip::Take | Tip::Across => Some(Sign::Drag),
    };
    let wide = |s: &str| if s.is_empty() { 0.0 } else { measure(s, SIZE, 400).ceil() + 1.0 };
    tip.row().says.iter().find_map(|s| {
        let s = tr(s);
        let (before, after) = s.split_once("{}").unwrap_or(("", s));
        let (before, after) = (before.trim(), after.trim());
        let name = key(tip);
        let key = (!name.is_empty()).then(|| (measure(&name, 10.5, 600).ceil() + 13.0).max(19.0)).map(|w| (name, w));
        let mut w = wide(before) + wide(after) + key.as_ref().map_or(0.0, |k| k.1 + AIR) + if sign.is_some() { SIGN + AIR } else { 0.0 };
        if !before.is_empty() {
            w += AIR;
        }
        (w <= room).then(|| Line { before: before.into(), key, after: after.into(), sign, w })
    })
}
/// The line in `r`, in the middle of its height. Where neither sentence has room there is none. Says how wide it is.
pub fn line(ui: &mut Ui, tip: Tip, r: Rect, align: Align) -> Option<f32> {
    let l = plan(|s, size, weight| ui.p.measure(s, size, weight), tip, r.w);
    ui.st.tip_fits.set(l.is_some());
    let l = l?;
    let x = match align {
        Align::Left => r.x,
        Align::Right => r.right() - l.w,
        Align::Center => r.x + ((r.w - l.w) / 2.0).round(),
    };
    let at = rect(x, r.cy() - 10.0, l.w, 20.0);
    ui.part(("tip", tip), at, |ui| {
        let (c, mut a) = (ui.c, at);
        if let Some(s) = l.sign {
            sign(ui.p, a.cut_left(SIGN), s, c.dim, c.text);
            a.cut_left(AIR);
        }
        if !l.before.is_empty() {
            let w = ui.p.measure(&l.before, SIZE, 400).ceil() + 1.0;
            ui.text(&l.before, a.cut_left(w), SIZE, 400, c.dim);
            a.cut_left(AIR);
        }
        if let Some((name, w)) = &l.key {
            let k = a.cut_left(*w).center(*w, 19.0);
            ui.p.fill(k, 5.5, c.track);
            ui.p.stroke(k, 5.5, 1.0, c.line);
            ui.center(name, k, 10.5, 600, c.text);
            a.cut_left(AIR);
        }
        ui.text(&l.after, a, SIZE, 400, c.dim);
    });
    Some(l.w)
}
const SIGN: f32 = 14.0;
fn sign(p: &Painter, r: Rect, s: Sign, ink: Color, lit: Color) {
    if s == Sign::Drag {
        // Something that is carried by the pointer.
        let q = r.center(13.0, 13.0);
        p.stroke(rect(q.x + 0.5, q.y + 0.5, 8.0, 8.0), 2.2, 1.1, ink);
        let (x, y) = (q.x + 5.5, q.y + 5.0);
        p.area_of(&[(x, y), (x + 7.5, y + 3.0), (x + 4.2, y + 4.4), (x + 2.8, y + 7.8)], lit);
        return;
    }
    let body = r.center(11.0, 16.0);
    if s == Sign::Right {
        p.within(body, 5.5);
        p.fill(rect(body.cx(), body.y, 5.5, 7.0), 0.0, lit);
        p.out();
    } else {
        p.line((body.cx(), body.y + 4.0), (body.cx(), body.y + 7.0), 1.8, lit);
    }
    p.stroke(body, 5.5, 1.1, ink);
}
/// The two short lines in the empty corner of a round face, and which mouse button it is about. `lines`: how much room the circle leaves
/// each of them.
pub fn corner(p: &Painter, says: &(String, String), lines: [Rect; 2], (dim, text): (Color, Color)) {
    let put = |s: &str, r: Rect, weight, color| {
        let size = (SIZE * r.w / p.measure(s, SIZE, weight)).clamp(LEAST, SIZE);
        p.text(s, rect(r.x, r.y, r.w + 30.0, r.h), TextStyle { size, weight, align: Align::Left, color, wrap: false });
    };
    let [mut a, b] = lines;
    sign(p, a.cut_left(SIGN).offset(-2.0, 0.0), Sign::Right, dim, text);
    put(&says.0, a, 400, dim);
    put(&says.1, b, 600, text);
}
/// No letters are smaller than that, as in the other corners.
const LEAST: f32 = 11.0;

#[cfg(test)]
impl Tips {
    /// So many hours after the program began, whatever the time is.
    pub fn after(&mut self, hours: i64) {
        self.pretend = Some(self.pretend.unwrap_or_else(util::now) + hours * 3600);
    }
    pub fn knows(&self, tip: Tip) -> bool {
        !self.memory.open(tip)
    }
    pub fn unseen(&self, tip: Tip) -> bool {
        self.memory.first(tip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use smooth_core::config::Glass;
    use smooth_core::i18n::{offered, set_language};
    use smooth_platform::notify::Note;
    use windows::Win32::System::WinRT::*;
    use windows_core::{w, PCWSTR};

    windows_core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const u8, flags: u32, access: u32, security: *const u8) -> windows::Win32::Foundation::HANDLE);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desk: windows::Win32::Foundation::HANDLE) -> windows_core::BOOL);

    /// In every language one of the two sentences has room at each place, as narrow as it gets there.
    #[test]
    fn there_is_room_in_every_language() {
        // The language belongs to the whole process, and other tests read it meanwhile.
        if !crate::bench::aside(module_path!(), "there_is_room_in_every_language") {
            return;
        }
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = smooth_compose::Gfx::new().unwrap();
        for l in offered() {
            set_language(l.code);
            for (tip, room) in [(Tip::Close, 250.0), (Tip::Take, 180.0), (Tip::Volume, 228.0), (Tip::Mixer, 210.0), (Tip::Several, 400.0), (Tip::Across, 230.0), (Tip::Mute, 300.0)] {
                let l = l.code;
                assert!(plan(|s, size, weight| gfx.shared.measure(s, size, weight, None).0, tip, room).is_some(), "{l}: {} has no room", said(tip));
                assert!(!said(tip).contains("{}"), "{l}");
            }
            // And beside the face, where only the circle says how much there is.
            let all = rect(0.0, 0.0, crate::views::home::SHAPE * 318.0, 318.0);
            let circle = crate::clock::round::round(all, false);
            for (s, y, less, weight) in [("right click", 42.0, SIGN, 400), ("ten faces", 24.0, 0.0, 600)] {
                let (w, room) = (gfx.shared.measure(tr(s), LEAST, weight, None).0, crate::clock::round::free(circle, all.bottom() - y) - less);
                assert!(w <= room, "{}: {} is {w} wide, and there is {room}", l.code, tr(s));
            }
        }
        set_language("en");
    }

    /// The whole program on a desktop nobody sees, with a clock of its own.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell tips_come_and_go -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn tips_come_and_go() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            let desk = CreateDesktopW(w!("ButterSmoothTips"), PCWSTR::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null());
            assert!(!desk.is_invalid() && SetThreadDesktop(desk).as_bool());
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let screen = |id, x| util::Monitor { id, name: String::new(), x, y: -20000, w: 1600, h: 1000, scale: 1.0, primary: id == 1 };
        crate::bench::SCREENS.set(vec![screen(1, -30000), screen(2, -28400)]);
        let mut c = smooth_core::config::Config::default();
        (c.general.language, c.general.welcomed, c.general.updates, c.feeds.clipboard, c.look.glass) = ("en".into(), true, false, false, Glass::Solid);
        c.bar.pins = Some([r"C:\Windows\regedit.exe", r"C:\Windows\explorer.exe"].map(String::from).to_vec());
        c.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        a.run_for(1000);
        a.list = std::sync::mpsc::channel().0;
        // The key of an app stands with its name for good, counted along the main screen.
        for s in a.screens.iter() {
            let f = s.surface(crate::overlay::Slot::Bar(Island::Apps)).unwrap();
            let all: Vec<_> = f.page.out.spots.iter().filter_map(|s| if let Act::App(id) = &s.act { Some((id.clone(), s.tip.clone().unwrap())) } else { None }).collect();
            assert!(all.len() > 1);
            for (id, tip) in all {
                let n = a.st.tasks_on(a.st.main).iter().position(|t| t.id == id).unwrap();
                assert_eq!(tip, if n < 10 { format!("{}  Win+{}", a.st.app_name(&id), (n + 1) % 10) } else { a.st.app_name(&id) });
            }
        }
        a.st.in_use = Default::default();
        a.st.cfg.home.face = Face::Dial;
        let look = |a: &mut App, w: What, ms| {
            a.open(w, None, None);
            a.run_for(ms);
            a.st.tip
        };
        let main = What::Quick(Quick::Main);

        for _ in 0..4 {
            assert_eq!(look(&mut a, What::Home, 30), None, "a check has none");
            a.close(false);
        }
        a.tips.tally = Tally::default();
        a.tips.after(0);
        for _ in 0..4 {
            assert_eq!(look(&mut a, What::Home, 30), None, "quiet after the first start");
            a.close(false);
        }
        a.tips.tally = Tally::default();
        a.tips.after(5);
        for n in 1..=3 {
            assert_eq!(look(&mut a, What::Home, 60), (n == 3).then_some(Tip::Faces), "the third time");
            if n < 3 {
                a.close(false);
            }
        }
        a.close(false);
        assert!(a.st.tip.is_none() && a.tips.unseen(Tip::Faces), "too short to have been read");
        // Somebody plays, talks or wants no news.
        a.st.in_use.microphone = vec!["x".into()];
        assert_eq!(look(&mut a, What::Home, 30), None);
        a.st.in_use.microphone.clear();
        a.close(false);
        a.set(|c| c.alerts.do_not_disturb = true);
        assert_eq!(look(&mut a, What::Home, 30), None);
        a.close(false);
        a.set(|c| (c.alerts.do_not_disturb, c.general.tips) = (false, false));
        assert_eq!(look(&mut a, What::Home, 30), None, "switched off");
        a.close(false);
        a.set(|c| c.general.tips = true);
        assert_eq!(look(&mut a, What::Home, 1800), Some(Tip::Faces));
        assert!(!a.tips.unseen(Tip::Faces), "read");
        a.close(false);

        // One a day.
        let only_volume = |a: &mut App| {
            a.open(What::Quick(Quick::Main), None, None);
            a.run_for(30);
            a.slide_to(&Slide::Volume, 0.4);
            a.close(false);
        };
        (0..3).for_each(|_| only_volume(&mut a));
        assert_eq!(look(&mut a, main.clone(), 30), None, "not on the same day");
        a.close(false);
        a.tips.after(21);
        assert_eq!(look(&mut a, main.clone(), 60), Some(Tip::Volume));
        assert!(a.st.tip_fits.get());
        a.tip_known(Tip::Volume);
        a.run_for(100);
        assert!(a.st.tip.is_none() && a.tips.knows(Tip::Volume), "the wheel was turned over the bar");
        a.close(false);
        (0..4).for_each(|_| only_volume(&mut a));
        assert_eq!(look(&mut a, main.clone(), 30), None);
        a.close(false);

        // Something else was touched as well.
        a.tips.memory = Memory::default();
        a.tips.tally = Tally::default();
        for _ in 0..3 {
            a.open(main.clone(), None, None);
            a.slide_to(&Slide::Volume, 0.4);
            a.tip_pressed(&Act::Mixer);
            a.close(false);
        }
        assert_eq!(look(&mut a, main.clone(), 30), None);
        a.close(false);

        // Three from one app were put away, and one more is there.
        let note = |id: u32| Note { id, app: "Chat".into(), aumid: "Chat.App".into(), title: "Hello".into(), body: "You".into(), at: util::now(), face: None, link: None, launch: None, tray: None };
        a.st.notes = (1..=4).map(note).collect();
        (1..=3).for_each(|id| a.dismiss(id));
        a.st.notes = vec![note(4)];
        assert_eq!(look(&mut a, What::Notes, 60), Some(Tip::Mute));
        assert!(a.st.tip_fits.get());
        a.close(false);
        a.set(|c| c.alerts.muted.push("Chat.App".into()));
        assert!(a.tips.knows(Tip::Mute), "wherever it is done");

        // A window is taken across by its title, twice, and then its picture says how else.
        a.st.displays = vec![screen(1, 0), screen(2, 1600)];
        let win = |monitor| wins::Win { hwnd: 77, title: "Notes".into(), aumid: "Notes".into(), exe: String::new(), pid: 1, minimized: false, monitor, size: (1200.0, 800.0) };
        a.st.wins = vec![win(1)];
        a.st.owner.insert(77, "Notes".into());
        let dragged = |a: &mut App, to| {
            wins::DRAGGED.store(77, std::sync::atomic::Ordering::Relaxed);
            a.tip_moved(&[win(to)]);
            a.st.wins = vec![win(to)];
        };
        a.tip_moved(&[win(2)]);
        a.tip_moved(&[win(1)]);
        dragged(&mut a, 2);
        let over = What::Windows("Notes".into());
        assert_eq!(a.tip_for(&over, 1), None, "not when a program has done it, and not after one");
        dragged(&mut a, 1);
        assert_eq!(a.tip_for(&over, 1), Some(Tip::Across));
        a.st.displays.pop();
        assert_eq!(a.tip_for(&over, 1), None, "there is no other screen");

        // Three texts one by one, and the menu of the clock.
        (0..3).for_each(|_| a.tip_counts(Tip::Several, ""));
        a.st.clips = vec![1, 2, 3];
        assert_eq!(a.tip_for(&What::Clips, 1), Some(Tip::Several));
        a.st.picked = vec![1, 2];
        a.pick_clip(3);
        assert!(a.tips.knows(Tip::Several));
        a.open_menu(What::Menu(Menu::Face), a.st.monitor, 10.0, 10.0);
        assert!(a.tips.knows(Tip::Faces));

        // During the welcome, also while something else is open in its place, and when it has just ended.
        a.tips.memory = Memory::default();
        (0..3).for_each(|_| a.tip_counts(Tip::Volume, ""));
        assert_eq!(a.tip_for(&main, 1), Some(Tip::Volume));
        a.st.tour = Some(Default::default());
        assert_eq!(a.tip_for(&main, 1), None);
        a.act(crate::state::Act::Tour(crate::state::Go::Skip), a.keyboard());
        assert!(a.st.tour.is_none());
        (0..3).for_each(|_| a.tip_counts(Tip::Volume, ""));
        assert_eq!(a.tip_for(&main, 1), None);
        a.tips.after(4);
        assert_eq!(a.tip_for(&main, 1), Some(Tip::Volume));
        assert!(!file("tips.json").exists(), "a check writes nothing down");
    }
}
