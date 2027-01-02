// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! YouTube Music, by way of our extension in the browser: what it says goes into the panel and the bar, and what is
//! clicked there goes to the page. What travels is in `core/tube.rs`, how it does in `platform/tube.rs`.
//!
//! The extension tells by itself when something changes, so nothing is ever asked for again and again. While no tab with
//! YouTube Music is open, one thread waits at the pipe and that is all.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::{spotify, topic};
use smooth_core::music::{Link, Next, Word};
use smooth_core::sites;
use smooth_core::spotify::{Answer, Ask, Fault};
use smooth_core::stage::Says;
use smooth_core::tube::{self, Now, Play, Said};
use smooth_platform::image::Pixels;
use smooth_platform::media::{Button, Cmd, Repeat, Tab, Track, TAB};
use smooth_platform::tube::{Event, Listener};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

/// What somebody loads into the browser.
const FILES: [(&str, &[u8]); 11] = [
    ("manifest.json", include_bytes!("../../../extension/manifest.json")),
    ("worker.js", include_bytes!("../../../extension/worker.js")),
    ("link.js", include_bytes!("../../../extension/link.js")),
    ("page.js", include_bytes!("../../../extension/page.js")),
    ("_locales/en/messages.json", include_bytes!("../../../extension/_locales/en/messages.json")),
    ("_locales/fr/messages.json", include_bytes!("../../../extension/_locales/fr/messages.json")),
    ("_locales/pl/messages.json", include_bytes!("../../../extension/_locales/pl/messages.json")),
    ("icons/16.png", include_bytes!("../../../extension/icons/16.png")),
    ("icons/32.png", include_bytes!("../../../extension/icons/32.png")),
    ("icons/48.png", include_bytes!("../../../extension/icons/48.png")),
    ("icons/128.png", include_bytes!("../../../extension/icons/128.png")),
];
/// How long an answer may take, in milliseconds. The page itself gives up earlier.
const ANSWER: u64 = 12_000;
/// A page that loads again is back within that, and nobody has to see that it was gone.
const BACK: u64 = 5000;
/// The queue of the page and what the browser tells Windows change one after the other. So long one waits for the other.
const AGREE: u64 = 1500;

/// A cover that could not be had is asked for again when the page says something, but not all the time.
const ONCE_MORE: Duration = Duration::from_secs(15);

/// The cover of the song in the tab, as fine as it is shown anywhere.
#[derive(Default)]
struct Art {
    /// By what it is loaded, and since when that is waited for.
    key: String,
    asked: Option<Instant>,
    got: Option<Arc<Pixels>>,
    failed: bool,
}
/// The largest place for a cover is a panel that is 340 wide. Not more than a few sizes, so that Google has them ready.
fn side(scale: f32) -> u32 {
    let need = (340.0 * scale).ceil() as u32;
    [544, 720, 1080].into_iter().find(|s| *s >= need).unwrap_or(1080)
}

/// The line to the extension.
pub struct Line {
    listener: Listener,
    /// All that are open, one for each browser, with the version of the extension and whether music plays there.
    open: Vec<(u64, String, bool)>,
    /// The one that counts.
    at: Option<u64>,
    count: u64,
    asked: Vec<(u64, Ask, Instant)>,
    /// What the page says already, and Windows not yet.
    held: Option<Box<Now>>,
    art: Art,
    /// Our files are on the disk; an older extension was asked to load them.
    filed: bool,
    renewed: bool,
}

/// The version of the extension that comes with this program.
fn version() -> &'static str {
    let text = std::str::from_utf8(FILES[0].1).unwrap_or_default();
    text.split_once("\"version\": \"").and_then(|(_, r)| r.split_once('"')).map_or("", |(v, _)| v)
}
pub fn put_files() -> std::io::Result<()> {
    smooth_platform::tube::set_up(HKEY_CURRENT_USER, &std::env::current_exe()?, &FILES)
}
/// Take it all away again: the files, and what the browser finds in the registry.
pub fn undo() {
    smooth_platform::tube::undo(HKEY_CURRENT_USER);
}

impl State {
    /// What the panel of the music is about: YouTube Music with our extension, or Spotify.
    pub fn songs(&self) -> &smooth_core::music::Music {
        if self.at_web {
            &self.web
        } else {
            &self.music
        }
    }
    pub fn songs_mut(&mut self) -> &mut smooth_core::music::Music {
        if self.at_web {
            &mut self.web
        } else {
            &mut self.music
        }
    }
    /// YouTube Music plays, and we know what comes next there.
    pub fn web_plays(&self) -> bool {
        self.web.link == Link::On && self.tube()
    }
    /// Whose next songs belong into the bar.
    pub fn bar_songs(&self) -> &smooth_core::music::Music {
        if self.web_plays() {
            &self.web
        } else {
            &self.music
        }
    }
    /// The song the panel is about, if it is what plays on this computer.
    pub fn here(&self) -> Option<&Track> {
        if self.at_web {
            self.track.as_ref().filter(|_| self.tube())
        } else {
            self.spotify()
        }
    }
    /// Which of its panels belongs to what plays.
    pub fn choose_panel(&mut self) {
        let spotify = self.track.as_ref().map_or(self.music.link == Link::On, |t| smooth_core::music::is_spotify(&t.app));
        self.at_web = self.web_plays() || self.track.is_none() && !spotify && self.web.link == Link::On;
        self.mini = spotify || self.at_web;
        self.large = self.tube() && !self.at_web;
    }
    /// What the browser does not tell Windows, and the page does.
    pub fn web_ways(&self, t: &mut Track) {
        let Some(n) = self.web_now.as_ref().filter(|_| self.web.link == Link::On) else { return };
        t.shuffle = n.shuffle;
        t.repeat = n.again.map(|a| [Repeat::Off, Repeat::All, Repeat::One][a.min(2) as usize]);
    }
}
/// What the page and Windows say is about the same song.
fn agree(n: &Now, t: &Track) -> bool {
    n.queue.now.as_ref().is_some_and(|q| sites::same_song(&q.title, &t.title))
}

impl App {
    /// It was switched on or off, or ButterSmooth starts.
    pub fn tube_switched(&mut self) {
        let on = (self.st.cfg.music.tube || self.st.web_wait) && !self.run.hands_off;
        if on && self.to.tube.is_none() {
            // The program may be somewhere else by now, or have a newer extension.
            crate::adding::file(&self.link);
            self.tube_listen();
        } else if !on && self.to.tube.is_some() {
            self.to.tube = None;
            self.tube_over();
        }
    }
    pub fn tube_listen(&mut self) {
        let listener = Listener::start(self.link.post(crate::jobs::Msg::Tube));
        self.to.tube = Some(Line { listener, open: vec![], at: None, count: 0, asked: vec![], held: None, art: Art::default(), filed: false, renewed: false });
    }
    pub fn tube_says(&mut self, e: Event) {
        let Some(l) = &mut self.to.tube else { return };
        match e {
            Event::Said(id, Said::Hello(v, fresh)) => {
                l.open.retain(|o| o.0 != id);
                self.st.web_new |= l.renewed && v == version();
                l.open.push((id, v, false));
                if l.at.is_none() {
                    self.tube_choose(id);
                }
                self.tube_renew();
                self.guide_hello(fresh);
            }
            Event::Said(id, Said::Now(n)) => {
                let Some(i) = l.open.iter().position(|o| o.0 == id) else { return };
                l.open[i].2 = n.playing;
                // Of two browsers the one with music in it counts.
                if l.at != Some(id) {
                    if l.at.is_some() && !n.playing || l.open.iter().any(|o| Some(o.0) == l.at && o.2) {
                        return;
                    }
                    self.tube_choose(id);
                }
                self.tube_now(n);
            }
            Event::Said(id, Said::Reply(n, r)) if l.at == Some(id) => {
                let Some(i) = l.asked.iter().position(|a| a.0 == n) else { return };
                let (_, a, _) = l.asked.remove(i);
                let r = r.and_then(|v| tube::answer(&a, &v).ok_or(Fault::Odd));
                self.tube_came(a, r);
            }
            Event::Said(id, Said::Loud(v)) if l.at == Some(id) => self.tab_loud(v),
            Event::Said(id, Said::Play(p)) if l.at == Some(id) => self.tab_plays(p, false),
            Event::Said(id, Said::Bye) => {
                l.open.iter_mut().filter(|o| o.0 == id).for_each(|o| o.2 = false);
                if l.at == Some(id) {
                    self.tab_plays(None, true);
                }
                self.tube_left(id);
            }
            Event::Said(..) => {}
            Event::Gone(id) => {
                l.open.retain(|o| o.0 != id);
                self.tube_left(id);
            }
        }
    }
    /// The browser with this line has no tab with YouTube Music any more. The line itself may still be there: right after the
    /// extension was added it stays for a while.
    fn tube_left(&mut self, id: u64) {
        let Some(l) = self.to.tube.as_mut().filter(|l| l.at == Some(id)) else { return };
        l.at = None;
        l.held = None;
        let lost: Vec<Ask> = l.asked.drain(..).map(|a| a.1).collect();
        // Said already if the tab was closed. Otherwise the browser may still play it, and then it is asked.
        self.tab_plays(None, false);
        let Some(l) = &mut self.to.tube else { return };
        match l.open.iter().filter(|o| o.0 != id).max_by_key(|o| o.2).map(|o| o.0) {
            Some(other) => self.tube_choose(other),
            None => self.later(Tick::Untied, BACK),
        }
        for a in lost {
            self.tube_came(a, Err(Fault::NoDevice));
        }
    }
    fn tube_choose(&mut self, id: u64) {
        let all = self.st.at_web && self.panel() == Some(&What::Player);
        self.tab_gone();
        let Some(l) = &mut self.to.tube else { return };
        l.at = Some(id);
        l.held = None;
        l.listener.send(id, &tube::watch(all));
        l.listener.send(id, &serde_json::json!({ "do": "again" }));
        let again = l.renewed;
        self.st.web_old = l.open.iter().any(|o| o.0 == id && o.1 != version() && (again || !tube::obeys(&o.1)));
        self.cancel(Tick::Untied);
        self.dirty |= topic::VIEW;
    }
    /// What the player in the tab does. It is a player of its own from here on, whatever its browser tells Windows.
    fn tab_plays(&mut self, p: Option<Box<Play>>, closed: bool) {
        if p.is_none() && self.st.web_play.is_none() {
            return;
        }
        self.st.web_play = p;
        let Some(p) = &self.st.web_play else {
            let _ = self.to.media.send(Cmd::Tab(None, closed));
            return;
        };
        let Some(l) = &mut self.to.tube else { return };
        let scale = self.screens.iter().map(|s| s.scale).fold(1.0, f32::max);
        let key = p.song.cover.as_ref().map_or(String::new(), |u| format!("{}{}|{u}", crate::icons::ART, side(scale)));
        let again = l.art.got.is_none() && l.art.asked.is_none_or(|t| t.elapsed() > ONCE_MORE);
        if l.art.key != key || again && !key.is_empty() {
            l.art = Art { key: key.clone(), asked: Some(Instant::now()), ..Default::default() };
            if !key.is_empty() {
                self.to.loader.load(key, None);
            }
        }
        let coming = self.to.tube.as_ref().is_some_and(|l| l.art.got.is_none() && !l.art.key.is_empty() && !l.art.failed);
        self.tell_media(coming);
    }
    /// The cover is there, or there is none to be had.
    pub fn art_came(&mut self, key: &str, p: Option<Pixels>) {
        let Some(l) = self.to.tube.as_mut().filter(|l| l.art.key == key) else { return };
        (l.art.failed, l.art.got) = (p.is_none(), p.map(Arc::new));
        self.tell_media(false);
    }
    /// The tab, as the others tell of themselves. `coming`: its cover is on its way.
    fn tell_media(&mut self, coming: bool) {
        let (Some(p), Some(l)) = (&self.st.web_play, &self.to.tube) else { return };
        let s = &p.song;
        // The bar has a small one of a song that was one of the next.
        let small = || {
            let icons = self.st.icons.borrow();
            let b = icons.get(&format!("{}{}", crate::icons::COVER, s.cover.as_ref()?))?.clone()?;
            Some(Arc::new(Pixels { w: b.w, h: b.h, bgra: b.bgra.clone() }))
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        let tab = Tab {
            says: Says { song: (s.title.clone(), s.artist.clone()), heard: p.heard.clone(), playing: p.playing },
            id: s.uri.clone(),
            album: s.on.clone(),
            cover: l.art.got.clone(),
            coming,
            small: if l.art.got.is_none() { small() } else { None },
            position: p.reached(now),
            at: Instant::now(),
            duration: p.lasts,
            rate: p.rate,
            live: p.live,
            can_next: p.next,
            can_prev: p.back,
            can_seek: p.seek,
        };
        let _ = self.to.media.send(Cmd::Tab(Some(Box::new(tab)), false));
    }
    /// A button, for whoever has to hear it: the tab itself if it is meant, or else whoever Windows knows. The browser would hand it
    /// to the page that has begun last, and that may be another one.
    pub fn press_player(&mut self, c: Cmd) {
        let on_tab = self.st.track.as_ref().is_some_and(|t| t.key == TAB);
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let q = match c {
            // Our own picture of it is ahead of the page.
            Cmd::Toggle if on_tab => tube::go(playing),
            Cmd::Next if on_tab => tube::skip(true),
            Cmd::Prev if on_tab => tube::skip(false),
            Cmd::Seek(to) if on_tab => tube::seek(to),
            Cmd::Preview(TAB, Button::Play) => tube::go(true),
            Cmd::Preview(TAB, Button::Pause) => tube::go(false),
            Cmd::Preview(TAB, Button::Next) => tube::skip(true),
            Cmd::Preview(TAB, Button::Previous) => tube::skip(false),
            c => {
                let _ = self.to.media.send(c);
                return;
            }
        };
        // A cover that comes in a moment must not bring back what was before the click.
        if let (Some(p), Some(t)) = (&mut self.st.web_play, self.st.track.as_ref().filter(|_| on_tab)) {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
            (p.playing, p.at, p.when) = (t.playing, t.now(), now);
        }
        self.tube_do(q);
    }
    /// If this is the tab: our copy that its browser has started, by which the browser is found.
    pub fn tab_browser(&self, t: &Track) -> Option<u32> {
        let l = self.to.tube.as_ref().filter(|_| t.key == TAB)?;
        l.listener.process(l.at?)
    }
    /// Every line hears it, also one of a browser that plays nothing.
    pub fn tube_all(&self, what: &serde_json::Value) {
        let Some(l) = &self.to.tube else { return };
        l.open.iter().for_each(|o| l.listener.send(o.0, what));
    }
    /// Can all that are there leave by themselves?
    pub fn tube_obeys(&self) -> bool {
        self.to.tube.as_ref().is_some_and(|l| !l.open.is_empty() && l.open.iter().all(|o| tube::obeys(&o.1)))
    }
    /// An older one loads itself again, once the new files are there. It is asked once: if it stays as it is, asking
    /// again would only stop it again and again.
    pub fn tube_renew(&mut self) {
        let Some(l) = &mut self.to.tube else { return };
        let old: Vec<u64> = l.open.iter().filter(|o| o.1 != version() && tube::obeys(&o.1)).map(|o| o.0).collect();
        if l.filed && !l.renewed && !old.is_empty() {
            l.renewed = true;
            old.iter().for_each(|id| l.listener.send(*id, &tube::reload()));
        }
    }
    pub fn tube_are_filed(&mut self) {
        if let Some(l) = &mut self.to.tube {
            l.filed = true;
        }
    }
    /// Whether all next songs are wanted.
    pub fn tube_watch(&mut self, all: bool) {
        if let Some((l, id)) = self.to.tube.as_ref().and_then(|l| Some((l, l.at?))) {
            l.listener.send(id, &tube::watch(all));
        }
    }
    fn tube_now(&mut self, n: Box<Now>) {
        let fits = self.st.track.as_ref().filter(|_| self.st.tube()).is_none_or(|t| agree(&n, t));
        let same = self.st.web_now.as_ref().is_some_and(|o| o.queue.now == n.queue.now);
        if fits || same || self.st.web.link != Link::On {
            self.cancel(Tick::Agree);
            return self.tube_known(n);
        }
        if let Some(l) = &mut self.to.tube {
            l.held = Some(n);
        }
        self.after(Tick::Agree, AGREE);
    }
    /// Another song is shown. What the page says of its queue may have waited for that.
    pub fn tube_fits(&mut self) {
        let held = self.to.tube.as_ref().and_then(|l| l.held.as_ref());
        if held.zip(self.st.track.as_ref()).is_some_and(|(n, t)| t.key == TAB && agree(n, t)) {
            self.cancel(Tick::Agree);
            self.tube_agreed();
        }
    }
    /// They have had their time to agree. While there is an advertisement they never do, and the page is right.
    pub fn tube_agreed(&mut self) {
        if let Some(n) = self.to.tube.as_mut().and_then(|l| l.held.take()) {
            self.tube_known(n);
        }
    }
    fn tube_known(&mut self, n: Box<Now>) {
        let first = self.st.web.link != Link::On;
        if first {
            self.st.web.link = Link::On;
            self.dirty |= topic::VIEW | topic::MEDIA;
        }
        if let Some(l) = &mut self.to.tube {
            l.held = None;
        }
        let st = &mut self.st;
        let song = n.queue.now.as_ref();
        // Something that was clicked a moment ago is newer than what the page knew then.
        let busy = self.to.tube.as_ref().is_some_and(|l| l.asked.iter().any(|a| matches!(a.1, Ask::Like(..))));
        if !busy {
            st.web.liked = song.zip(n.liked).map(|(s, on)| (s.uri.clone(), on));
        }
        st.web.plays(song.map(|s| (s.title.as_str(), s.artist.as_str())));
        // Only the words of the last click stay: this is news of the page, and no answer to anybody.
        let _ = st.web.came(&Ask::Queue, Ok(Answer::Queue(n.queue.clone())), None);
        let ways = |n: &Now| (n.shuffle, n.again);
        if st.web_now.as_ref().is_none_or(|o| ways(o) != ways(&n)) {
            self.dirty |= topic::MEDIA;
        }
        st.web_now = Some(n);
        if let Some(mut t) = st.track.take() {
            if st.site(&t.app, &t.title) == Some(sites::TUBE) {
                st.web_ways(&mut t);
            }
            st.track = Some(t);
        }
        self.dirty |= topic::SONGS;
        if first {
            self.tube_met();
        }
    }
    /// The extension is there for the first time since it was gone.
    fn tube_met(&mut self) {
        if self.panel() == Some(&What::Player) && self.st.large {
            self.open_songs();
        }
        self.guide_met(Met::Yes);
        self.tell_renewed();
    }
    /// The tab was closed and has not come back.
    pub fn tube_over(&mut self) {
        self.tab_gone();
        self.tab_plays(None, false);
        let st = &mut self.st;
        if st.web.link != Link::On {
            return;
        }
        let was = std::mem::replace(&mut st.web, smooth_core::music::Music::web());
        // They are in memory only, and still what somebody has looked for.
        st.web.browse.recent = was.browse.recent;
        st.web_now = None;
        if let Some(t) = &mut st.track {
            if !smooth_core::music::is_spotify(&t.app) {
                (t.shuffle, t.repeat) = (None, None);
            }
        }
        self.dirty |= topic::VIEW | topic::MEDIA | topic::SONGS;
        for t in [Tick::Agree, Tick::Unanswered] {
            self.cancel(t);
        }
        if self.st.at_web {
            if self.panel() == Some(&What::Player) && self.st.track.is_none() && self.st.web_guide.is_none() {
                self.close(true);
            }
            if self.panel() == Some(&What::Player) {
                self.set_field(None);
                self.open_songs();
            }
            self.st.at_web = false;
        }
    }

    // Asking.

    /// To whoever the panel is about.
    pub fn wish(&mut self, asks: Vec<Ask>) {
        if self.st.at_web {
            self.tube_send(asks)
        } else {
            self.send(asks)
        }
    }
    pub fn tube_send(&mut self, asks: Vec<Ask>) {
        self.dirty |= topic::SONGS;
        for a in asks {
            match &a {
                // The page has told already.
                Ask::Queue => {
                    if let Some(q) = self.st.web_now.as_ref().map(|n| n.queue.clone()) {
                        self.tube_came(a, Ok(Answer::Queue(q)));
                    }
                    continue;
                }
                // It says that along with the song.
                Ask::Liked(_) | Ask::Place | Ask::Named(_) => continue,
                _ => {}
            }
            let line = self.to.tube.as_mut().and_then(|l| Some((l.at?, l)));
            let (Some((id, l)), Some(mut q)) = (line, tube::question(&a)) else {
                self.tube_came(a, Err(Fault::NoDevice));
                continue;
            };
            l.count += 1;
            q["n"] = l.count.into();
            l.asked.push((l.count, a, Instant::now()));
            l.listener.send(id, &q);
            self.after(Tick::Unanswered, ANSWER);
        }
    }
    /// Something the player on the page does, or shows, without an answer.
    pub fn tube_do(&mut self, q: serde_json::Value) {
        if let Some((l, id)) = self.to.tube.as_ref().and_then(|l| Some((l, l.at?))) {
            l.listener.send(id, &q);
        }
    }
    pub fn tube_unanswered(&mut self) {
        let Some(l) = &mut self.to.tube else { return };
        let (old, rest): (Vec<_>, Vec<_>) = l.asked.drain(..).partition(|a| a.2.elapsed() >= Duration::from_millis(ANSWER));
        l.asked = rest;
        if let Some(left) = l.asked.iter().map(|a| ANSWER.saturating_sub(a.2.elapsed().as_millis() as u64)).min() {
            self.after(Tick::Unanswered, left + 10);
        }
        for (_, a, _) in old {
            self.tube_came(a, Err(Fault::Odd));
        }
    }
    fn tube_came(&mut self, a: Ask, r: Result<Answer, Fault>) {
        self.dirty |= topic::SONGS;
        // What was clicked is not in the queue any more: here is the one there is.
        let r = match (&a, r, &self.st.web_now) {
            (Ask::Jump(..), Err(Fault::Gone), Some(n)) => Ok(Answer::Moved(n.queue.clone())),
            (_, r, _) => r,
        };
        let was = self.st.web.word;
        let Next { asks, later } = self.st.web.came(&a, r, None);
        let seen = self.st.at_web && self.panel() == Some(&What::Player);
        if seen {
            self.tube_send(asks);
            if let Some(ms) = later {
                self.later(Tick::Queue, ms);
            }
            if self.st.web.word != was || !a.looks() {
                crate::uia::announce(self, &spotify::speech(&self.st));
            } else if matches!(a, Ask::Search(_) | Ask::Page(_)) {
                crate::uia::announce(self, &spotify::arrived(&self.st));
            }
        } else if let (Ask::Jump(..), Some(w)) = (&a, self.st.web.word) {
            // A click on a cover in the bar came to nothing, and nobody sees the panel.
            let (title, text) = spotify::word(w, true);
            self.say(title, &text);
        }
        self.cancel(Tick::Said);
        if self.st.web.word.is_some_and(|w| !matches!(w, Word::Fault(_) | Word::Moved)) {
            self.after(Tick::Said, 5000);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cover_is_as_fine_as_the_screen() {
        assert_eq!([1.0, 1.5, 1.6, 2.0, 3.0, 5.0].map(side), [544, 544, 544, 720, 1080, 1080]);
    }
    #[test]
    fn a_song_goes_by_two_names() {
        use sites::same_song;
        assert!(same_song("No One There (feat. Julian)", "No One There") && same_song("One [Live]", "one") && same_song("(What) a Day", "(What) a Day"));
        assert!(!same_song("One", "Two") && !same_song("Buy this now", "No One There (feat. Julian)"));
    }
    #[test]
    fn everything_the_extension_needs_goes_along() {
        assert_eq!(version(), "1.2.0");
        let m: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        let has = |n: &str| FILES.iter().any(|f| f.0 == n);
        assert!(has(m["background"]["service_worker"].as_str().unwrap()));
        for s in m["content_scripts"].as_array().unwrap() {
            assert!(has(s["js"][0].as_str().unwrap()));
        }
        for i in m["icons"].as_object().unwrap().values() {
            assert!(has(i.as_str().unwrap()));
        }
    }

    /// The whole way, from the panel to a page and back. `extension/test/run.mjs` brings the page, invented or real:
    /// `old` is the invented one with an extension from before 1.2, which says nothing of its player.
    /// `SMOOTH_HOME=<new folder> TUBE_PAGE=made cargo test -p smooth-shell from_the_panel -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop and a browser"]
    fn from_the_panel_to_the_page() {
        use crate::app::{file, Run};
        use smooth_core::config::{Config, Glass, Island, Width};
        use smooth_core::library::Shelf;
        use smooth_core::music::{Load, Tab};
        use smooth_core::spotify::{Card, Hit, Only};
        use smooth_platform::media::Cmd;
        use windows::Win32::System::WinRT::*;
        let (Some(home), Ok(page)) = (std::env::var_os("SMOOTH_HOME"), std::env::var("TUBE_PAGE")) else { return };
        let (home, made) = (std::path::PathBuf::from(home), page != "real");
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        (cfg.look.glass, cfg.music.tube) = (Glass::Solid, true);
        cfg.bar.order = vec![Island::Music, Island::Status];
        cfg.bar.resize(Island::Music, Width::Wide);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        // The players are chosen as ever, only that Windows is not asked for any: those belong to whoever sits here.
        let (tx, told) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        a.to.media = smooth_platform::media::listen(Arc::new(move |t| _ = tx.lock().unwrap().send(t)), Arc::new(|_| ()), false, false);
        let hear = |a: &mut App| {
            for t in told.try_iter() {
                a.heard = t.clone();
                let t = t.map(|t| a.st.dressed(&t));
                a.track(t);
            }
        };
        a.tube_listen();
        let begun = Instant::now();
        let mut last = Instant::now();
        let mut until = |a: &mut App, what: &str, done: &dyn Fn(&App) -> bool| {
            let end = Instant::now() + Duration::from_secs(if begun.elapsed() < Duration::from_secs(1) { 40 } else { 14 });
            last = Instant::now();
            while !done(a) {
                assert!(Instant::now() < end, "{what}: {:?} {:?}", a.st.web.word, a.st.web_now.as_ref().map(|n| (&n.queue.now, &n.heard)));
                a.run_for(10);
                hear(a);
            }
            println!("{what}: {} ms", last.elapsed().as_millis());
        };
        let now = |a: &App| a.st.web_now.as_ref().and_then(|n| n.queue.now.as_ref()).map(|t| t.uri.clone());
        until(&mut a, "connected", &|a| a.st.web.link == Link::On);
        // Nothing plays yet, and the panel opens all the same.
        a.act(Act::Toggle(What::Player), a.keyboard());
        a.run_for(300);
        assert!(a.st.at_web && a.st.mini && a.panel() == Some(&What::Player));
        let find = |a: &mut App, q: &str| a.walk(Walk::Find(q.into()));
        find(&mut a, "daft punk");
        until(&mut a, "found", &|a| matches!(a.st.web.browse.found, Load::Here(_)));
        let found = a.st.web.browse.found.here().unwrap().clone();
        assert!(!found.songs.is_empty() && !found.albums.is_empty() && found.best.is_some() && found.more.len() == 4, "{found:?}");
        let covers = |a: &App| a.st.icons.borrow().iter().filter(|(k, v)| k.starts_with(crate::icons::COVER) && v.is_some()).count();
        if !made {
            until(&mut a, "covers", &|a| covers(a) > 3);
        }
        // A song plays, and its next ones are there.
        let song = found.songs[0].clone();
        a.song(Act::Song(a.st.web.browse.play(Hit::Song(&song)).unwrap()));
        assert_eq!(a.st.web.going.as_ref(), Some(&song.uri));
        until(&mut a, "played", &|a| now(a).as_ref() == Some(&song.uri) && a.st.web.going.is_none());
        until(&mut a, "next songs", &|a| a.st.web.queue.here().is_some_and(|q| q.next.len() > 5));
        a.song(Act::SongTab(Tab::Next));
        // The browser tells Windows what it plays.
        let mut demo = crate::render::demo(true, None, None);
        crate::render::film(&mut demo);
        let sing = |a: &mut App| {
            a.run_for(700);
            hear(a);
            if a.st.web_play.is_some() {
                let t = a.st.track.as_ref().unwrap();
                assert_eq!((t.key, t.app.as_str(), &t.title), (TAB, sites::TUBE, &a.st.web_now.as_ref().unwrap().queue.now.as_ref().unwrap().title));
                return;
            }
            // An older one does not say what its player does, and then Windows is all there is.
            for _ in 0..200 {
                let n = a.st.web_now.as_ref().unwrap();
                if !n.heard.0.is_empty() {
                    break;
                }
                a.run_for(20);
            }
            let (title, artist) = a.st.web_now.as_ref().unwrap().heard.clone();
            let mut t = demo.track.clone().unwrap();
            (t.key, t.app, t.title, t.artist, t.position, t.duration, t.at) = (1, "Chrome".into(), title.clone(), artist, 5.0, 200.0, Instant::now());
            a.st.wins = vec![smooth_platform::wins::Win {
                hwnd: 9_000_001,
                title: format!("{title} | YouTube Music - Google Chrome"),
                aumid: "Chrome".into(),
                exe: r"C:\Chrome\chrome.exe".into(),
                pid: 1,
                minimized: false,
                monitor: 1,
                size: (800.0, 600.0),
            }];
            a.heard = Some(t.clone());
            let t = a.track_told(Some(t)).unwrap();
            a.track(Some(t));
            a.dirty |= topic::APPS;
            a.run_for(100);
        };
        a.run_for(400);
        sing(&mut a);
        assert_eq!(a.st.web_play.is_none(), page == "old");
        assert!(a.st.web_plays() && a.st.at_web, "{:?}", a.st.track.as_ref().map(|t| &t.title));
        until(&mut a, "in the bar", &|a| a.st.up_next.iter().flatten().count() == smooth_core::train::SLOTS);
        // Another page of the same browser plays a video. Nothing of it is seen here, and no button of ours gets there.
        if made && a.st.web_play.is_some() {
            let video = || std::fs::read_to_string(home.join("video.txt")).unwrap_or_default();
            let seen = |a: &App| a.st.track.as_ref().map(|t| (t.key, t.title.clone(), t.artist.clone(), t.playing)).unwrap();
            let was = seen(&a);
            assert!(was.3);
            std::fs::write(home.join("video"), "").unwrap();
            until(&mut a, "a video in another tab", &|_| video().starts_with("plays") && !video().ends_with(" 0"));
            until(&mut a, "a while later", &|a| a.st.track.as_ref().unwrap().now() > 8.0);
            assert_eq!((seen(&a), a.st.up_next.iter().flatten().count(), a.st.track.as_ref().unwrap().others.len()), (was.clone(), smooth_core::train::SLOTS, 0));
            let page = |a: &App| a.st.web_play.as_ref().map(|p| p.playing).unwrap();
            a.act(Act::Media(Cmd::Toggle), a.keyboard());
            assert!(!a.st.track.as_ref().unwrap().playing, "at once");
            // What was clicked is written down already, so the page itself has to say it.
            a.st.web_play.as_mut().unwrap().playing = true;
            until(&mut a, "paused", &|a| !page(a));
            a.run_for(900);
            hear(&mut a);
            assert!(!seen(&a).3 && video().starts_with("plays"), "only the music");
            a.act(Act::Media(Cmd::Toggle), a.keyboard());
            a.st.web_play.as_mut().unwrap().playing = false;
            until(&mut a, "goes on", &page);
            a.seek_to(120.0);
            a.st.web_play.as_mut().unwrap().at = 0.0;
            until(&mut a, "another place", &|a| (119.0..123.0).contains(&a.st.web_play.as_ref().unwrap().at));
            let next = a.st.web.queue.here().unwrap().next[0].uri.clone();
            a.act(Act::Media(Cmd::Next), a.keyboard());
            until(&mut a, "the next song", &|a| now(a).as_ref() == Some(&next) && a.st.track.as_ref().is_some_and(|t| t.now() < 5.0 && t.playing));
            // Once it is there as well, or it would be the last one that begins anew. A tab in the background has slow clocks.
            a.run_for(1600);
            // Early in a song this is the one before.
            a.act(Act::Media(Cmd::Prev), a.keyboard());
            until(&mut a, "and back", &|a| a.st.track.as_ref().is_some_and(|t| t.title == was.1));
            assert!(video().starts_with("plays"));
            until(&mut a, "its next songs", &|a| a.st.web.queue.here().is_some_and(|q| q.next.len() > 5));
            a.run_for(400);
        }
        // A click on the second next one.
        let to = a.st.web.queue.here().unwrap().next[1].clone();
        assert_eq!(a.st.up_next[1].as_ref().unwrap().uri, to.uri);
        a.song(Act::Song(Ask::Jump(to.uri.clone(), 1)));
        until(&mut a, "jumped", &|a| now(a).as_ref() == Some(&to.uri));
        a.run_for(300);
        sing(&mut a);
        // Another one behind it.
        let add = found.songs[1].clone();
        a.song(Act::Song(Ask::Enqueue(add.uri.clone())));
        until(&mut a, "queued", &|a| a.st.web.queue.here().is_some_and(|q| q.next.first().is_some_and(|t| t.uri == add.uri)));
        for want in [true, false] {
            a.act(Act::Media(Cmd::Shuffle), a.keyboard());
            until(&mut a, "shuffled", &|a| a.st.web_now.as_ref().unwrap().shuffle == Some(want));
        }
        a.act(Act::Media(Cmd::Repeat), a.keyboard());
        until(&mut a, "repeats", &|a| a.st.web_now.as_ref().unwrap().again == Some(1));
        // How loud it is: only this tab. It is told by itself, and nothing is asked of Windows for it.
        if page == "made" {
            use smooth_core::mixer::{Holder, Loud};
            let l = |volume, muted| Loud { volume, muted };
            until(&mut a, "how loud", &|a| a.st.tuned().is_some_and(|t| (t.holder, t.loud) == (Holder::Tab, l(0.6, false))));
            for want in [l(0.3, false), l(0.3, true), l(0.55, false)] {
                a.set_music(want);
                // Until the page itself has said it.
                a.st.tune.tab = Some(l(0.01, false));
                until(&mut a, "louder", &|a| a.st.tune.tab == Some(want));
            }
            // A finger: only some of it gets there, and the end of it does.
            for i in 0..40 {
                a.set_music(l(0.2 + i as f32 / 100.0, false));
                a.run_for(8);
            }
            a.run_for(900);
            assert_eq!(a.st.tune.tab, Some(l(0.59, false)));
        }
        // Liking.
        let playing = now(&a).unwrap();
        a.song(Act::Song(Ask::Like(playing.clone(), true)));
        if made {
            until(&mut a, "liked", &|a| a.st.web.word == Some(Word::Liked) && a.st.web_now.as_ref().unwrap().liked == Some(true));
            assert!(a.st.web.heart().is_some_and(|h| h.1));
            a.song(Act::Song(Ask::Like(playing, false)));
            until(&mut a, "not any more", &|a| a.st.web_now.as_ref().unwrap().liked == Some(false));
        } else {
            until(&mut a, "nobody is signed in", &|a| a.st.web.word == Some(Word::Fault(Fault::SignIn)));
        }
        // Pages, and playing them.
        for c in [found.albums[0].clone(), found.artists.first().cloned().unwrap_or_else(|| song.by[0].card().unwrap()), found.playlists[0].clone()] {
            a.walk(Walk::Open(c.clone()));
            until(&mut a, &format!("{:?}", c.kind), &|a| a.st.web.browse.page().is_some_and(|p| p.content.here().is_some_and(|c| !c.songs.is_empty())));
        }
        a.walk(Walk::Mix(found.playlists[0].uri.clone()));
        until(&mut a, "a playlist mixed", &|a| a.st.web.going.is_none());
        assert_eq!(a.st.web.word, None);
        a.walk(Walk::Only(Only::Albums));
        a.song(Act::Song(Ask::Play { context: found.albums[0].uri.clone(), from: None }));
        until(&mut a, "an album", &|a| a.st.web.going.is_none());
        assert_eq!(a.st.web.word, None);
        // The library.
        a.song(Act::SongTab(Tab::Playlists));
        if made {
            until(&mut a, "playlists", &|a| a.st.web.lists.rack().whole());
            assert_eq!(spotify::shown(&a.st).len(), 24);
            a.walk(Walk::Shelf(Shelf::Albums));
            until(&mut a, "albums", &|a| a.st.web.lists.rack().whole());
            a.walk(Walk::Open(Card::of(tube::LIKED, "Liked", None).unwrap()));
            until(&mut a, "the liked songs", &|a| a.st.web.browse.page().is_some_and(|p| p.content.here().is_some_and(|c| c.songs.len() == 100)));
            for n in [200, 250] {
                // As when the end of the list has been painted: the app looks after painting.
                a.st.more.set(true);
                a.dirty |= topic::SONGS;
                until(&mut a, "more of them", &|a| a.st.web.browse.page().unwrap().content.here().unwrap().songs.len() == n);
            }
            let t = a.st.web.browse.page().unwrap().content.here().unwrap().songs[7].clone();
            a.song(Act::Song(a.st.web.browse.play(Hit::Song(&t)).unwrap()));
            until(&mut a, "one of them", &|a| now(a).as_ref() == Some(&t.uri));
            until(&mut a, "200 next songs", &|a| a.st.web.queue.here().is_some_and(|q| q.next.len() >= 190));
        } else {
            until(&mut a, "only for those who are signed in", &|a| a.st.web.lists.rack().cards == Load::Failed(Fault::SignIn));
        }
        // What is not there any more.
        a.song(Act::Song(Ask::Jump("tube:track:nothing".into(), 0)));
        until(&mut a, "gone", &|a| a.st.web.word == Some(Word::Moved));
        // The tab is closed while the panel is open.
        a.run_for(500);
        sing(&mut a);
        if page == "old" {
            // In the first minute after it was added that one keeps its line, and does not say that the tab is gone.
            std::fs::write(home.join("end"), "").unwrap();
            return;
        }
        let told_of_itself = a.st.web_play.is_some();
        std::fs::write(home.join("close"), "").unwrap();
        until(&mut a, "the tab is gone", &|a| a.st.web.link == Link::Out);
        a.run_for(300);
        hear(&mut a);
        if told_of_itself {
            assert!(a.st.track.is_none() && a.st.web_play.is_none() && a.panel().is_none(), "nothing plays any more, and nothing is left of it");
        } else {
            assert!(a.st.large && !a.st.mini && a.panel() == Some(&What::Player), "the panel is about the song then");
        }
        assert!(a.st.up_next.is_empty());
        assert!(a.st.tuned().is_none_or(|t| t.holder != smooth_core::mixer::Holder::Tab), "nobody can turn a tab that is closed");
        std::fs::write(home.join("end"), "").unwrap();
    }
}
