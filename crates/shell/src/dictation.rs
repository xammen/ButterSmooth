// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Dictation in the bar: the bar turns into it, and back when the text is where it belongs.
//!
//! The microphone is open only between a click on the tool and the next click, Escape, the lock of the
//! session, sleep, another program in front or a long silence. The
//! text goes into the window that had the keyboard at the click. If it cannot, it stays in the bar, and can be copied from there.
use crate::app::{App, Tick};
use crate::guise::Guise;
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use fetch::{Fetch, Step};
use smooth_core::dictation::{self, Deaf, Stays};
use smooth_core::i18n::{language_code, tr};
use smooth_platform::dictate::{Dictation, Tell};
use smooth_platform::landing::{Left, Target};
use smooth_platform::util::thread;
use smooth_platform::{clipboard, keys, wins, Post};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub mod fetch;
#[cfg(test)]
mod film;
pub mod line;
#[cfg(test)]
pub mod live;

/// What the bar shows of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Face {
    /// What it is, how large, and whether to fetch it.
    #[default]
    Offer,
    Fetch,
    /// It is all there.
    Ready,
    /// The words as they come, and as they stay when nobody listens any more.
    Talk,
    /// Why the text could not go where it was to go, or why it has come to an end; and the text.
    Kept,
    /// One sentence.
    Say,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speak {
    Fetch,
    /// The same for files that are damaged.
    Anew,
    /// It goes on being fetched, and the bar is a bar again.
    Hide,
    Begin,
    Write,
    Copy,
    /// The page of Windows on which programs are let near the microphone.
    Allow,
    /// Close the microphone and forget the text, or stop what is being fetched.
    Cancel,
    /// The files go.
    Delete,
}

/// As far as the bar and the settings have to know.
#[derive(Default)]
pub struct Voice {
    pub lang: &'static str,
    /// Millions of bytes still to be fetched.
    pub mb: u64,
    /// Being fetched, 0–1.
    pub part: Option<f32>,
    /// The microphone is open.
    pub live: bool,
    /// It has closed, and nobody has said yet what becomes of the text.
    pub over: bool,
    /// The last words are thought over, and then the text goes.
    pub writes: bool,
    pub text: String,
    /// So many characters of it will hardly change.
    pub sure: usize,
    pub why: String,
    /// What the button beside that does.
    pub then: Option<Speak>,
    /// What all files take on the disk.
    pub takes: u64,
    /// For a picture of it, where no compositor adds the words and the wave.
    pub portrait: bool,
}

/// What only the program itself has of it.
#[derive(Default)]
pub struct Speech {
    /// Every dictation has a number, and what is still on its way from another one is not heard.
    number: u64,
    talk: Option<Dictation>,
    target: Option<Target>,
    /// The text is on its way into the field. Only one at a time, and whoever sets this calls it back.
    way: Option<Arc<AtomicBool>>,
    /// It is known that this is another field, and "Write" means that one from now on.
    here: bool,
    /// The text may still appear where it was to go, so no key writes it once more.
    open: bool,
    fetch: Option<Fetch>,
    /// As every dictation, so has every download.
    fetches: u64,
    /// Why nothing is heard any more, if nobody has asked for that.
    deaf: Option<Deaf>,
}
impl Speech {
    /// The microphone closes, and nothing that is still on its way is written.
    fn shut(&mut self) {
        self.talk = None;
        if let Some(w) = self.way.take() {
            w.store(true, SeqCst);
        }
    }
}

fn is_deaf(d: Deaf) -> &'static str {
    match d {
        Deaf::None => tr("No microphone is connected."),
        Deaf::Refused => tr("Windows does not let ButterSmooth use the microphone."),
        Deaf::Unplugged => tr("The microphone was unplugged."),
        Deaf::Busy => tr("The microphone does not answer. Another app may be using it."),
        Deaf::Engine => tr("Dictation could not start."),
        Deaf::Files => tr("The dictation files are damaged and have to be downloaded again."),
        Deaf::Slow => tr("This PC could not keep up, so dictation stopped."),
    }
}
fn stays(s: Stays) -> &'static str {
    match s {
        Stays::Changed => tr("This may be another text field. Write here anyway?"),
        Stays::Keys => tr("A key is still held down."),
        Stays::Halfway => tr("Only the beginning was written. The rest is still here."),
        Stays::Elsewhere => tr("The window you were writing in is gone."),
        Stays::NoField => tr("There is no text field here."),
        Stays::Password => tr("This is a password field, so nothing was written."),
        Stays::Rights => tr("This app runs as administrator, so Windows lets nobody write in it."),
        Stays::Open => tr("The app has not taken the text yet. It may still appear there."),
    }
}
/// So long one can read a sentence, in milliseconds.
const READS: u64 = 7000;
/// The bar goes back so long after the letters have lifted off.
pub(crate) const LIFTS: u64 = 250;

impl App {
    fn voice_lang(&self) -> &'static str {
        dictation::lang(&self.st.cfg.dictation.language, language_code())
    }
    fn voice_face(&self) -> Option<(isize, Face)> {
        match self.st.guise {
            Some((m, Guise::Dictate(f))) => Some((m, f)),
            _ => None,
        }
    }
    /// Somebody talks, or has said something that is still nowhere else.
    pub fn dictates(&self) -> bool {
        matches!(self.voice_face(), Some((_, Face::Talk | Face::Kept)))
    }
    fn face(&mut self, monitor: isize, f: Face) {
        self.cancel(Tick::Voice);
        self.turn_into(monitor, Some(Guise::Dictate(f)));
        self.dirty |= topic::VIEW;
        self.voice_keys();
    }
    /// Escape is ours as long as the bar is this, whoever has the keyboard.
    fn voice_keys(&self) {
        keys::ESCAPE.store(self.voice_face().is_some(), Relaxed);
        self.take_keys();
    }
    /// A click on the tool.
    pub fn begin_dictation(&mut self, monitor: isize) {
        // A screenshot is being taken or touched up.
        if matches!(self.st.guise, Some((_, Guise::Pick | Guise::Edit))) || self.work.opening {
            return;
        }
        // Whoever opened the toolbox gave the keyboard to the bar. It goes back to where the text is to go.
        let front = wins::foreground();
        let ours = self.screens.iter().any(|s| s.input == front);
        self.speech.target = Target::of(if ours { self.before } else { front });
        self.return_keyboard();
        self.before = 0;
        self.st.voice.lang = self.voice_lang();
        if self.speech.fetch.is_some() {
            return self.face(monitor, Face::Fetch);
        }
        let missing = fetch::missing(&fetch::folder(), self.st.voice.lang);
        self.st.voice.mb = (missing as f64 / 1e6).round().max(1.0) as u64;
        if missing > 0 {
            self.face(monitor, Face::Offer);
        } else {
            self.listen(monitor);
        }
    }
    fn listen(&mut self, monitor: isize) {
        // Whoever has just fetched it may be somewhere else by now.
        let front = wins::foreground();
        let known = self.speech.target.as_ref().is_some_and(|t| t.window() == front);
        if front != 0 && !known && !self.screens.iter().any(|s| s.input == front) {
            self.speech.target = Target::of(front);
        }
        let s = &mut self.speech;
        s.shut();
        s.number += 1;
        (s.deaf, s.here, s.open) = (None, false, false);
        if let Some(t) = &s.target {
            t.remember();
        }
        let lang = self.st.voice.lang;
        self.st.voice = Voice { lang, takes: self.st.voice.takes, ..Default::default() };
        let tell = self.voice_post(Msg::Dictation);
        self.speech.talk = Some(Dictation::begin(fetch::model(&fetch::folder(), lang), lang, tell));
        self.face(monitor, Face::Talk);
    }
    fn voice_post<T: 'static>(&self, wrap: fn(u64, T) -> Msg) -> Post<T> {
        let (n, link) = (self.speech.number, Mutex::new(self.link.clone()));
        Arc::new(move |t| link.lock().unwrap_or_else(|e| e.into_inner()).send(wrap(n, t)))
    }
    pub fn speak(&mut self, s: Speak, monitor: isize) {
        match s {
            Speak::Fetch | Speak::Anew => {
                self.speech.fetches += 1;
                let n = self.speech.fetches;
                let say = Mutex::new(self.link.clone());
                self.st.voice.part = Some(0.0);
                let say: Post<Step> = Arc::new(move |s| say.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Voice(n, s)));
                self.speech.fetch = Some(fetch::begin(fetch::folder(), self.st.voice.lang, say));
                self.face(monitor, Face::Fetch);
            }
            Speak::Hide => self.end_dictation(),
            Speak::Begin => self.listen(monitor),
            Speak::Write if self.speech.talk.is_some() => {
                if !std::mem::replace(&mut self.st.voice.writes, true) {
                    self.speech.talk.as_ref().unwrap().finish();
                    self.dirty |= topic::VIEW;
                }
            }
            Speak::Write => self.voice_lands(),
            // It is being written this moment.
            Speak::Copy if self.speech.way.is_some() => {}
            Speak::Copy => {
                let done = self.voice_post(|n, ok| Msg::Then(Box::new(move |a: &mut App| a.voice_copied(n, ok))));
                // Automatic checks leave the user's clipboard alone.
                if self.run.hands_off && !smooth_platform::screen::pretends() {
                    return done(true);
                }
                // The clipboard history of Windows may send what it keeps to other computers, and this never leaves this one by itself.
                let on_its_way = clipboard::write_secret(self.link_host(), &self.st.voice.text);
                thread("copying", move || done(on_its_way.wait()));
            }
            Speak::Allow => {
                self.end_dictation();
                thread("open", || {
                    smooth_platform::util::open("ms-settings:privacy-microphone");
                });
            }
            Speak::Cancel => {
                if matches!(self.voice_face(), Some((_, Face::Fetch))) {
                    (self.speech.fetch, self.st.voice.part) = (None, None);
                }
                self.end_dictation();
            }
            Speak::Delete => {
                if self.speech.talk.is_none() {
                    (self.speech.fetch, self.st.voice.part) = (None, None);
                    fetch::delete(fetch::folder(), self.link.post(|()| Msg::VoiceFiles));
                }
            }
        }
    }
    /// All of it is over: the microphone closes if it was open, what was said is forgotten, and the bar is itself again.
    pub fn end_dictation(&mut self) {
        let Some((m, _)) = self.voice_face() else { return };
        self.turn_into(m, None);
    }
    /// What `turn_into` does when the bar is no dictation any more.
    pub fn forget_dictation(&mut self) {
        self.cancel(Tick::Voice);
        self.speech.number += 1;
        self.speech.shut();
        (self.speech.target, self.speech.here) = (None, false);
        // What is still seen of it fades as a picture.
        let v = &mut self.st.voice;
        (v.live, v.over, v.writes, v.why, v.then) = (false, false, false, String::new(), None);
        (v.text, v.sure) = (String::new(), 0);
        // Whoever measured it to draw it has kept it as well.
        self.gfx.shared.forget_texts();
        self.voice_keys();
    }
    /// The clipboard has it, or it did not take it. Only then is it said, and only what is copied is forgotten.
    pub fn voice_copied(&mut self, n: u64, ok: bool) {
        if n != self.speech.number || !matches!(self.voice_face(), Some((_, Face::Kept))) {
            return;
        }
        if ok {
            (self.st.voice.text, self.st.voice.sure) = (String::new(), 0);
            self.voice_says(tr("Text copied"), None, 1800);
        } else {
            self.voice_kept(tr("Not copied"), Speak::Copy);
        }
    }
    /// Another window is in front. Whoever has gone to another program does not talk to this one any more; the words stay, and
    /// "Write" still brings them where they were meant for.
    pub fn voice_front(&mut self, front: isize) {
        let ours = front == 0 || self.screens.iter().any(|s| s.input == front) || self.speech.target.as_ref().is_some_and(|t| t.is_of(front));
        if self.speech.talk.is_some() && !ours {
            self.stop_listening();
        }
    }
    /// The session is locked, the screen or the PC goes to sleep, a game or another program comes to the front: nobody listens any more, but nothing is lost.
    pub fn stop_listening(&mut self) {
        match self.voice_face() {
            Some((_, Face::Talk)) => {
                if let Some(t) = &self.speech.talk {
                    t.finish();
                }
            }
            Some((_, Face::Kept)) | None => {}
            Some(_) => self.end_dictation(),
        }
    }
    fn voice_says(&mut self, why: &str, then: Option<Speak>, ms: u64) {
        let Some((m, _)) = self.voice_face() else { return };
        (self.st.voice.why, self.st.voice.then) = (why.into(), then);
        self.face(m, Face::Say);
        self.after(Tick::Voice, ms);
    }
    fn voice_kept(&mut self, why: &str, then: Speak) {
        let Some((m, _)) = self.voice_face() else { return };
        (self.st.voice.why, self.st.voice.then, self.st.voice.writes) = (why.into(), Some(then), false);
        self.face(m, Face::Kept);
    }
    /// A sentence has been there for long enough, or the letters are gone.
    pub fn voice_due(&mut self) {
        self.end_dictation();
    }
    pub fn voice_heard(&mut self, n: u64, t: Tell) {
        let Some((m, _)) = self.voice_face().filter(|_| n == self.speech.number) else { return };
        let now = Instant::now();
        match t {
            Tell::Listens => {
                self.st.voice.live = true;
                self.dirty |= topic::VIEW;
            }
            Tell::Loud(l) => {
                if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == m) {
                    let _ = s.voice_loud(l, now);
                }
            }
            Tell::Text(text, sure) => self.words(m, text, sure),
            Tell::Closed(why) => {
                (self.st.voice.live, self.st.voice.over) = (false, !self.st.voice.writes);
                self.speech.deaf = why;
                self.dirty |= topic::VIEW;
                // The engine says nothing more. What was heard until then is known.
                if matches!(why, Some(Deaf::Engine | Deaf::Files)) {
                    self.voice_ended();
                }
            }
            Tell::Done(text) => {
                let all = text.chars().count();
                self.words(m, text, all);
                self.voice_ended();
            }
        }
    }
    fn words(&mut self, m: isize, text: String, sure: usize) {
        let was = self.st.voice.text.is_empty();
        (self.st.voice.text, self.st.voice.sure) = (text, sure);
        if was != self.st.voice.text.is_empty() {
            self.dirty |= topic::VIEW;
        }
        if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == m) {
            let _ = s.voice_words(&self.st, Instant::now());
        }
    }
    /// That was all of it.
    fn voice_ended(&mut self) {
        self.speech.talk = None;
        let empty = self.st.voice.text.trim().is_empty();
        match self.speech.deaf.take() {
            Some(Deaf::Files) if empty => self.voice_says(is_deaf(Deaf::Files), Some(Speak::Anew), 3 * READS),
            Some(d) if empty => self.voice_says(is_deaf(d), (d == Deaf::Refused).then_some(Speak::Allow), READS),
            // Whoever has said "write" meant all that was heard.
            _ if self.st.voice.writes && !empty => self.voice_lands(),
            Some(d) => self.voice_kept(is_deaf(d), Speak::Write),
            None if empty => self.end_dictation(),
            // It stays there until somebody says what becomes of it.
            None => self.dirty |= topic::VIEW,
        }
    }
    fn voice_lands(&mut self) {
        // However often somebody presses the key.
        if self.speech.way.is_some() || self.speech.open || !self.dictates() || self.st.voice.text.trim().is_empty() {
            return;
        }
        let Some(target) = self.speech.target.clone() else { return self.voice_kept(stays(Stays::NoField), Speak::Copy) };
        self.st.voice.writes = true;
        self.dirty |= topic::VIEW;
        let (text, here, stop) = (self.st.voice.text.clone(), std::mem::take(&mut self.speech.here), Arc::new(AtomicBool::new(false)));
        self.speech.way = Some(stop.clone());
        let done = self.voice_post(Msg::Landed);
        thread("landing", move || {
            if let Some(d) = target.write(&text, here, &stop) {
                done(d);
            }
        });
    }
    pub fn voice_landed(&mut self, n: u64, done: Result<(), Left>) {
        let Some((m, f)) = self.voice_face().filter(|_| n == self.speech.number) else { return };
        // While its letters lift off, it is still the same text: no key writes it once more.
        if done.is_err() {
            self.speech.way = None;
        }
        match done {
            Ok(()) if f == Face::Talk => {
                if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == m) {
                    let _ = s.voice_lifts(Instant::now());
                }
                self.after(Tick::Voice, LIFTS);
            }
            Ok(()) => self.end_dictation(),
            Err(l) => {
                // What is written already is not written again.
                (self.st.voice.sure, self.st.voice.text) = (l.rest.chars().count(), l.rest);
                (self.speech.here, self.speech.open) = (l.why == Stays::Changed, l.why == Stays::Open);
                let again = matches!(l.why, Stays::Changed | Stays::Keys | Stays::Halfway);
                self.voice_kept(stays(l.why), if again { Speak::Write } else { Speak::Copy });
            }
        }
    }
    /// The program ends or makes way for another copy of itself: that comes before everything else.
    pub fn close_microphone(&mut self) {
        self.speech.shut();
        // The last words may be on their way to us already.
        self.speech.number += 1;
    }
    pub fn voice_step(&mut self, n: u64, s: Step) {
        // What was stopped may still have had something to say, and the next one may have begun by then.
        if self.speech.fetch.is_none() || n != self.speech.fetches {
            return;
        }
        let at = self.voice_face().filter(|f| f.1 == Face::Fetch).map(|f| f.0);
        match s {
            Step::Part(p) => self.st.voice.part = Some(p),
            Step::Here => {
                (self.speech.fetch, self.st.voice.part) = (None, None);
                self.voice_files();
                if let Some(m) = at {
                    self.face(m, Face::Ready);
                }
            }
            Step::Failed(t) => {
                (self.speech.fetch, self.st.voice.part) = (None, None);
                self.voice_files();
                if at.is_some() {
                    self.voice_says(&fetch::says(&t), Some(Speak::Fetch), 3 * READS);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    /// How much room the files take, for the settings.
    pub fn voice_files(&mut self) {
        let takes = fetch::takes(&fetch::folder());
        if takes != std::mem::replace(&mut self.st.voice.takes, takes) {
            self.dirty |= topic::VIEW;
        }
    }
    /// The screen it was on is gone.
    pub fn voice_moves(&mut self) {
        if self.voice_face().is_some_and(|(m, _)| self.screen(m).is_none()) {
            self.end_dictation();
        }
    }
}

/// One of the things the bar can say of it, for a picture.
pub fn pick(st: &mut State, name: &str) -> Option<What> {
    let said = "On arrive plutôt vers 17 h. Tu peux prendre du pain ?";
    let base = Voice { mb: 34, portrait: true, ..Default::default() };
    let say = |why: &str, then| (Face::Say, Voice { why: why.into(), then, ..Default::default() });
    let (f, v) = match name {
        "offer" => (Face::Offer, Voice::default()),
        "fetch" => (Face::Fetch, Voice { part: Some(0.42), ..Default::default() }),
        "ready" => (Face::Ready, Voice::default()),
        "starts" => (Face::Talk, Voice::default()),
        "talk" => (Face::Talk, Voice { live: true, text: "On arrive plutôt vers 17 h. tu peux prendre du".into(), sure: 36, ..Default::default() }),
        "over" => (Face::Talk, Voice { over: true, text: said.into(), sure: 99, ..Default::default() }),
        "kept" => (Face::Kept, Voice { why: stays(Stays::Password).into(), then: Some(Speak::Copy), text: said.into(), ..Default::default() }),
        "unplugged" => (Face::Kept, Voice { why: is_deaf(Deaf::Unplugged).into(), then: Some(Speak::Write), text: said.into(), ..Default::default() }),
        "copied" => say(tr("Text copied"), None),
        "none" => say(is_deaf(Deaf::None), None),
        "refused" => say(is_deaf(Deaf::Refused), Some(Speak::Allow)),
        "lost" => say(&fetch::says(&smooth_core::release::Trouble::Silence), Some(Speak::Fetch)),
        _ => return None,
    };
    st.voice = Voice { mb: base.mb, portrait: base.portrait, ..v };
    Some(What::Guise(Guise::Dictate(f)))
}
