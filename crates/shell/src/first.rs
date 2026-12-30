// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The very first opening of the program, once and never again: the block melts over the taskbar of Windows and becomes the bar.
//! When which part of it begins is decided here; how it looks is in `overlay/pour.rs`, and what is heard in `core/score.rs`.
//!
//! Until it begins the taskbar stays as it was, and it only begins once the start of the program is over and the bar has been at rest
//! for a moment: then nothing else wants the processor. While it runs nothing is painted, so the bar under the butter stays as wide
//! as the butter is. What comes after it is one call, `first_card`.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::logo;
use crate::overlay::{Bed, Show};
use crate::win::{self, Ev};
use smooth_compose::Bitmap;
use smooth_core::config::Edge;
use smooth_core::i18n::tr;
use smooth_core::{pour, score};
use smooth_platform::chime::Chime;
use smooth_platform::taskbar::Place as StripAt;
use smooth_platform::trace;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The bar has to have been at rest for so long, and at the latest it begins so long after the start.
const REST: u64 = 350;
const PATIENCE: u64 = 4000;
/// If nothing has come of it by then, the bar comes without it.
const GIVES_UP: u64 = 9000;
/// From here on the bar may change again: all of it has come.
const HOLDS: f32 = score::START + 0.45;
/// When the pictures of the welcome are made, and how many milliseconds lie between two of them.
const WARMS: f32 = 3.0;
const EACH: u64 = 60;

/// What is worked out beforehand, on a thread of its own.
pub struct Poured {
    bed: Bed,
    sheet: pour::Sheet,
    /// Or why there is none.
    sound: Result<[Vec<f32>; 2], &'static str>,
}
#[derive(Default)]
enum Stage {
    /// The start of the program is still going on.
    #[default]
    Waits,
    /// Its pictures are being made for a bar like this.
    Makes,
    Runs(Instant),
    /// Somebody has seen enough.
    Skipped,
}
pub struct First {
    since: Instant,
    /// When the bar was painted last.
    painted: Instant,
    stage: Stage,
    /// Where Explorer is to make room, as long as it has not been asked.
    places: Option<Vec<StripAt>>,
    chime: Option<Chime>,
}

/// Whether the start is played through on a stage: nobody would see it, so only when a test asks for it.
pub fn played() -> bool {
    smooth_platform::stage::on() && std::env::var_os("SMOOTH_FIRST").is_some()
}
/// Whether nothing of this program has ever run here.
pub fn untouched() -> bool {
    !crate::update::memory_file().exists() && !crate::kept::is_there()
}

impl App {
    /// Whether this start is the one. Asked before the bar is built.
    pub fn is_first(&self) -> bool {
        let g = &self.st.cfg.general;
        self.run.first && self.run.show == Show::Full && self.run.elder.is_none() && !g.welcomed && g.replace_taskbar && !self.motion.reduced && self.st.cfg.bar.edge == Edge::Bottom
    }
    /// Everything is there and nothing of it is seen yet.
    pub fn first_waits(&mut self, places: Vec<StripAt>) {
        trace::late("the very first opening waits for its moment");
        let now = Instant::now();
        self.first = Some(First { since: now, painted: now, stage: Stage::Waits, places: Some(places), chime: None });
        // The taskbar of Windows is still there, and takes the clicks.
        self.screens.iter().for_each(|s| win::visible(s.input, false));
        self.after(Tick::Pour, REST);
    }
    /// Nothing is painted from the moment its pictures are made until all of the bar has come.
    pub fn first_holds(&self) -> bool {
        match self.first.as_ref().map(|f| &f.stage) {
            Some(Stage::Makes) => true,
            Some(Stage::Runs(t)) => t.elapsed().as_secs_f32() < HOLDS,
            _ => false,
        }
    }
    /// The welcome has to wait for it. Its last second is only the name, which stands where the page has it.
    pub fn first_covers(&self) -> bool {
        self.first.as_ref().is_some_and(|f| !matches!(f.stage, Stage::Runs(t) if t.elapsed().as_secs_f32() >= HOLDS))
    }
    pub fn first_painted(&mut self) {
        if let Some(f) = &mut self.first {
            f.painted = Instant::now();
        }
    }
    /// The bar on the main screen, and what the butter has to look like for it.
    fn first_bed(&self) -> Option<(usize, Bed)> {
        let n = self.screens.iter().position(|s| s.m.id == self.st.main)?;
        Some((n, self.screens[n].bed(&self.st)?))
    }
    /// The next moment of it has come.
    pub fn first_goes_on(&mut self) {
        let Some(f) = &self.first else { return self.first_card() };
        let waited = f.since.elapsed().as_millis() as u64;
        match f.stage {
            Stage::Waits => {
                let rests = f.painted.elapsed().as_millis() as u64 >= REST && !self.st.apps.is_empty();
                if !rests && waited < PATIENCE {
                    return self.later(Tick::Pour, 60);
                }
                let Some((_, bed)) = self.first_bed() else { return self.first_not() };
                self.first_makes(bed);
            }
            Stage::Makes => self.first_not(),
            Stage::Runs(t) => {
                let gone = t.elapsed().as_secs_f32();
                if gone >= pour::SINKS.0 {
                    self.first_takes_over(Duration::from_secs_f32(pour::SINKS.1 - pour::SINKS.0));
                }
                if !self.first_seen() {
                    // Something is full screen now, or the screen is gone.
                    return self.first_over();
                }
                if (WARMS..HOLDS).contains(&gone) && self.first_warms() {
                    // One thing in each turn, and time for everything else between two of them.
                    return self.later(Tick::Pour, EACH);
                }
                if gone >= HOLDS {
                    self.tour_goes_on();
                }
                match [pour::SINKS.0, WARMS, HOLDS, pour::OVER].into_iter().find(|t| *t > gone) {
                    Some(next) => self.later(Tick::Pour, ((next - gone) * 1000.0) as u64 + 1),
                    None => self.first_over(),
                }
            }
            Stage::Skipped => self.first_over(),
        }
    }
    /// What the welcome needs is made while the bar stands and nothing falls any more.
    fn first_warms(&mut self) -> bool {
        let main = self.st.main;
        self.screens.iter_mut().find(|s| s.m.id == main).is_some_and(|s| s.warms(&self.st))
    }
    fn first_seen(&self) -> bool {
        self.screens.iter().any(|s| s.pours() && s.side == crate::overlay::Side::Here)
    }
    fn first_makes(&mut self, bed: Bed) {
        // None over what is full screen, and none where nobody listens. A call is no reason: it comes once, and it is quiet.
        let hush = self.wants_silence();
        let ground = self.st.pal.solid;
        let send = self.link.post(Msg::Poured);
        if let Some(f) = &mut self.first {
            f.stage = Stage::Makes;
        }
        self.later(Tick::Pour, GIVES_UP);
        std::thread::spawn(move || {
            let sheet = pour::sheet(bed.bed, |c| if c == b'k' { Some(ground) } else { logo::butter(c as char) });
            send(Box::new(Poured { bed, sheet, sound: hush.map_or_else(|| Ok(score::play()), Err) }));
        });
    }
    /// Its pictures and its sound are ready.
    pub fn first_begins(&mut self, p: Poured) {
        if !matches!(self.first.as_ref().map(|f| &f.stage), Some(Stage::Makes)) {
            return;
        }
        let Some((n, bed)) = self.first_bed() else { return self.first_not() };
        if bed != p.bed {
            // The screen has another size by now.
            return self.first_makes(bed);
        }
        // Something may have become full screen while they were made.
        let chime = p.sound.and_then(|s| self.wants_silence().map_or_else(|| Ok(Chime::new(move || s)), Err));
        let sheet = Bitmap::new(p.sheet.w as u32, p.sheet.h as u32, p.sheet.bgra);
        if self.screens[n].pour(&self.st, self.motion, bed, &sheet, &p.sheet.at).is_err() {
            self.screens[n].poured(&self.st);
            return self.first_not();
        }
        trace::late("THE VERY FIRST OPENING BEGINS");
        win::visible(self.screens[n].input, true);
        match &chime {
            // It says by itself whether it can be heard.
            Ok(c) => c.play(),
            Err(why) => trace::late(&format!("without a sound: {why}")),
        }
        if let Some(f) = &mut self.first {
            (f.stage, f.chime) = (Stage::Runs(Instant::now()), chime.ok());
        }
        let main = self.screens[n].m.id;
        self.st.monitor = main;
        // For Escape. Whoever goes on in another window keeps it there: nothing here depends on it.
        self.take_keyboard(main);
        crate::uia::announce(self, tr("ButterSmooth is taking the place of the taskbar. Press Escape to skip."));
        self.later(Tick::Pour, (pour::SINKS.0 * 1000.0) as u64);
    }
    /// The taskbar of Windows goes, and the bars on the other screens come.
    fn first_takes_over(&mut self, time: Duration) {
        if let Some(places) = self.first.as_mut().and_then(|f| f.places.take()) {
            self.begin_to_come(places, Some(time));
        }
    }
    /// It cannot be shown: the bar comes to light as it does otherwise.
    fn first_not(&mut self) {
        trace::late("the bar comes without the very first opening");
        self.first_takes_over(self.motion.soft());
        self.first = None;
        self.cancel(Tick::Pour);
        self.later(Tick::Pour, 900);
    }
    /// Somebody has seen enough. Says whether there was something to skip.
    pub fn first_skip(&mut self) -> bool {
        match self.first.as_ref().map(|f| &f.stage) {
            Some(Stage::Runs(_)) => {}
            Some(Stage::Skipped) => return true,
            Some(_) => {
                self.first_not();
                return true;
            }
            None => return false,
        }
        trace::late("the very first opening is skipped");
        let time = Duration::from_secs_f32(pour::SKIPS);
        for s in &mut self.screens {
            let _ = s.stop_pouring(time);
        }
        self.first_takes_over(time);
        if let Some(f) = &mut self.first {
            if let Some(c) = &f.chime {
                c.cut();
            }
            f.stage = Stage::Skipped;
        }
        self.later(Tick::Pour, time.as_millis() as u64 + 10);
        true
    }
    fn first_over(&mut self) {
        self.first_takes_over(Duration::from_secs_f32(pour::SKIPS));
        for s in &mut self.screens {
            s.poured(&self.st);
        }
        self.first = None;
        self.cancel(Tick::Pour);
        trace::late("the very first opening is over");
        self.first_card();
    }
    /// The bar has come for the first time, with or without all that. This is where whoever is new gets to know it.
    fn first_card(&mut self) {
        if !self.st.cfg.general.welcomed && !self.on_tour() {
            self.later(Tick::Tour, 250);
        }
    }

    /// While it runs, all there is to do is to skip it. Says whether this was for it.
    pub fn first_input(&mut self, e: &Ev) -> bool {
        let Some(f) = &self.first else { return false };
        if self.on_tour() {
            // The panel is there already. A key that was meant for the opening does not end the welcome.
            return matches!(*e, Ev::Key(_) | Ev::Char(_));
        }
        let runs = matches!(f.stage, Stage::Runs(_));
        let main = |a: &App, h: isize| a.screens.of_window(h).filter(|n| a.screens[*n].pours());
        match *e {
            Ev::Move(h, x, y) => {
                let Some(n) = main(self, h) else { return false };
                let (x, y) = self.screens[n].desktop_point(x, y);
                let on = runs && self.screens[n].on_skip(x, y);
                self.screens[n].point_skip(on, self.motion);
                true
            }
            Ev::Leave(h) => {
                let Some(n) = main(self, h) else { return false };
                self.screens[n].point_skip(false, self.motion);
                true
            }
            Ev::Press(h, ..) if main(self, h).is_some() => self.first_skip(),
            Ev::Release(h, ..) | Ev::Wheel(h, ..) | Ev::Aside(h, ..) => main(self, h).is_some(),
            Ev::Key(k) => {
                if matches!(VIRTUAL_KEY(k), VK_ESCAPE | VK_RETURN | VK_SPACE) {
                    self.first_skip();
                }
                true
            }
            Ev::Char(_) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod live;
