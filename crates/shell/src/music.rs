// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Spotify: its panel, and connecting it. What to ask and when is decided in `core/music.rs`; while the
//! panel is closed only the covers of the next songs in the bar ask for something.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::icons::{COVER, MINE, PIN};
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::{connect, spotify, topic};
use crate::win;
use smooth_core::browse::{queues, Go};
use smooth_core::config::Player;
use smooth_core::edit::TextBox;
use smooth_core::i18n::{self, tr};
use smooth_core::library::Shelf;
use smooth_core::music::{is_spotify, Clock, Guide, Link, Music, Next, Step, Tab, Trouble, Word, SETTLE};
use smooth_core::sites::{self, Heard, TUBE};
use smooth_core::spotify::{client_id, pasted, Answer, Ask, Fault, Hit, Only, Pasted, Playlist, Thing, LIKED};
use smooth_core::train::SLOTS;
use smooth_platform::door::Page as Sheet;
use smooth_platform::media::Track;
use smooth_platform::spotify::{Event, Spotify};
use smooth_platform::wins::{self, Win};
use smooth_platform::{clipboard, util};
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How long somebody has to stop typing before a search is worth a request, in milliseconds.
const PAUSE: u64 = 400;

pub fn page(w: &Win) -> sites::Page<'_> {
    sites::Page { title: &w.title, app: &w.aumid, exe: &w.exe }
}

fn pin_key(p: &smooth_core::config::Pin) -> String {
    if p.uri == LIKED {
        return MINE.into();
    }
    format!("{PIN}{}|{}", p.uri, p.cover)
}

/// Where there is music, in the order they are looked for as long as nothing has played yet.
const PLAYERS: [&str; 10] = ["Spotify", "Apple Music", "Deezer", "TIDAL", "Amazon Music", "Qobuz", "YouTube Music", "foobar2000", "MusicBee", "AIMP"];

impl State {
    /// The app that leads to music while nothing plays. `None`: the page of YouTube Music.
    pub fn source(&self) -> Option<String> {
        let last = &self.cfg.music.source;
        if last == sites::TUBE {
            return None;
        }
        let there = self.apps.iter().find(|a| !last.is_empty() && a.id == *last);
        there.or_else(|| PLAYERS.iter().find_map(|p| self.apps.iter().find(|a| a.name.eq_ignore_ascii_case(p)))).map(|a| a.id.clone())
    }
    /// What it is called.
    pub fn source_name(&self) -> String {
        self.source().map_or_else(|| sites::TUBE.into(), |id| self.app_name(&id))
    }
}

impl App {
    fn spotify(&mut self) -> &Spotify {
        self.to.spotify.get_or_insert_with(|| Spotify::start(self.link.post(crate::jobs::Msg::Spotify)))
    }
    pub fn send(&mut self, asks: Vec<Ask>) {
        self.dirty |= topic::SONGS;
        if asks.is_empty() {
            return;
        }
        let client = self.st.cfg.music.spotify.clone();
        let line = self.spotify();
        for a in asks {
            line.ask(&client, a);
        }
    }
    fn songs_open(&self) -> bool {
        self.st.mini && self.st.web_guide.is_none() && !crate::views::sleeve::shown(&self.st) && self.panel() == Some(&What::Player)
    }

    // The next songs in the bar.

    /// The player says something. It is shown as it is meant: a song from a site with its own name and cover.
    pub fn track_told(&mut self, t: Option<Track>) -> Option<Track> {
        if self.run.hands_off {
            return t;
        }
        self.heard = t;
        self.find_sites();
        self.heard.as_ref().map(|t| self.st.dressed(t))
    }
    /// The windows may say more by now than when the song began.
    fn sites_again(&mut self) {
        if !self.find_sites() {
            return;
        }
        self.dirty |= topic::MEDIA;
        let Some(t) = self.heard.as_ref().filter(|t| !is_spotify(&t.app)) else { return };
        let mut t = self.st.dressed(t);
        if let Some(now) = &self.st.track {
            // The time may have been changed here a moment ago.
            (t.position, t.at, t.playing) = (now.position, now.at, now.playing);
            if now.same(&t) {
                return;
            }
        }
        self.track(Some(t));
    }
    /// Which sites play what is there? Whether anything about that is news.
    pub fn find_sites(&mut self) -> bool {
        let st = &mut self.st;
        let now = Instant::now();
        let mut found = HashMap::new();
        if let Some(t) = self.heard.as_ref().or(st.track.as_ref()) {
            self.pages.keep(now, |k| k == t.key || st.players.iter().any(|p| p.key == k) || t.others.iter().any(|o| o.key == k));
            let own = Heard { key: t.key, app: &t.app, title: &t.title, artist: &t.artist, album: !t.album.trim().is_empty(), playing: t.playing, at: Some((t.now(), t.duration)) };
            let others = t.others.iter().map(|o| Heard { key: o.key, app: &o.app, title: &o.title, artist: &o.artist, album: o.album, playing: o.playing, at: None });
            for h in std::iter::once(own).chain(others).filter(|h| !is_spotify(h.app)) {
                let site = self.pages.look(now, &h, st.wins.iter().map(page)).or_else(|| {
                    // Nobody has told anything, so what is there was put there.
                    self.heard.is_none().then(|| st.sites.get(&(h.app.into(), h.title.into())).copied()).flatten()
                });
                let Some(site) = site else { continue };
                // The tab speaks for itself, so what is left of its browser is another page.
                if site == TUBE && st.web_play.is_some() && sites::installed(h.app).is_none() {
                    continue;
                }
                if site == TUBE {
                    found.insert((h.app.to_string(), sites::song(h.title, h.artist).0), site);
                }
                found.insert((h.app.to_string(), h.title.to_string()), site);
            }
        }
        let news = found != st.sites;
        st.sites = found;
        news
    }

    /// Before painting: what plays, and what the wide music widget can offer beside it.
    pub fn next_songs(&mut self) {
        self.sites_again();
        let st = &mut self.st;
        let song = st.track.as_ref().filter(|t| is_spotify(&t.app)).map(|t| (t.title.as_str(), t.artist.as_str()));
        st.music.plays(song);
        let web = st.web_plays();
        // What the page calls the song that plays is what its next songs come after.
        let name = st.web_now.as_ref().filter(|_| web).and_then(|n| n.queue.now.as_ref()).map(|t| t.title.clone());
        let title = name.or_else(|| st.track.as_ref().map(|t| t.title.clone()));
        let was = std::mem::take(&mut st.up_next);
        let (icons, looks) = (st.icons.borrow(), &st.looks);
        // The store of pictures is emptied now and then. One that is on show stays.
        let known = |uri: &str| was.iter().flatten().find(|n| n.uri == uri).and_then(|n| n.cover.clone());
        let find = |key: String| icons.get(&key).cloned().flatten().inspect(|i| look_at(looks, i));
        let going = if web { st.web.on_its_way() } else { st.music.on_its_way() };
        let pins = st.cfg.music.on_bar().filter(|_| st.music.link == Link::On);
        let (all, lists, stale): (Vec<Option<crate::state::Next>>, _, _) = if let Some(pins) = pins {
            st.train.set(title.as_deref(), &[]);
            let all = pins.iter().map(|p| {
                Some(crate::state::Next {
                    key: p.uri.clone(),
                    uri: p.uri.clone(),
                    title: if p.uri == LIKED { tr("Liked Songs").into() } else { p.name.clone() },
                    artist: String::new(),
                    cover: find(pin_key(p)).or_else(|| known(&p.uri)),
                    going: going == Some(&p.uri),
                    plays: song.is_some() && st.music.place.as_ref() == Some(&p.uri),
                    gone: st.music.gone.contains(&p.uri),
                })
            });
            (all.collect(), true, false)
        } else if let Some((next, live)) = if web { st.web.ahead.shown() } else { st.music.ahead.shown() } {
            let next = &next[..next.len().min(SLOTS)];
            let names: Vec<_> = next.iter().map(|t| (t.uri.as_str(), t.title.as_str())).collect();
            st.train.set(title.as_deref(), &names);
            let mut all: Vec<_> = next
                .iter()
                .zip(st.train.next())
                .map(|(t, ticket)| {
                    Some(crate::state::Next {
                        key: format!("song:{ticket}"),
                        uri: t.uri.clone(),
                        title: t.title.clone(),
                        artist: t.artist.clone(),
                        cover: t.cover.as_ref().and_then(|u| find(format!("{COVER}{u}"))).or_else(|| known(&t.uri)),
                        going: going == Some(&t.uri),
                        plays: false,
                        gone: false,
                    })
                })
                .collect();
            // Their places stay when there are fewer, so the widget is as wide as before.
            all.resize_with(SLOTS, || None);
            (all, false, !live)
        } else {
            st.train.set(title.as_deref(), &[]);
            (vec![], false, false)
        };
        let key = st.music.ahead.cover().filter(|_| song.is_some()).map(|u| format!("{COVER}{u}"));
        let own = key.and_then(|k| Some((find(k.clone())?, st.tints.get(&k).copied().flatten())));
        drop(icons);
        let face = |n: &Option<crate::state::Next>| n.as_ref().map(|n| (n.key.clone(), n.title.clone(), n.artist.clone(), n.cover.as_ref().map(std::rc::Rc::as_ptr), n.going, n.plays, n.gone));
        let shade = |c: &Option<(std::rc::Rc<smooth_compose::Bitmap>, Option<smooth_core::color::Color>)>| c.as_ref().map(|c| (std::rc::Rc::as_ptr(&c.0), c.1));
        if !all.iter().map(face).eq(was.iter().map(face)) || (lists, stale) != (st.lists, st.stale) || st.cover.is_none() && shade(&own) != shade(&st.song_cover) {
            self.dirty |= topic::MEDIA;
        }
        (st.up_next, st.lists, st.stale, st.song_cover) = (all, lists, stale, own);
    }
    /// After painting: ask for what is missing, if somebody can see it.
    pub fn next_wanted(&mut self) {
        if self.st.more.take() && self.songs_open() {
            let asks = self.st.songs_mut().more();
            if !asks.is_empty() {
                self.wish(asks);
            }
        }
        let on_show = self.music_on_show();
        let lists = self.st.lists;
        if on_show {
            let pins = self.st.cfg.music.pins.iter().filter(|p| lists && (!p.cover.is_empty() || p.uri == LIKED)).map(pin_key);
            let songs = self.st.bar_songs().ahead.covers().filter(|_| !lists).map(|u| format!("{COVER}{u}"));
            let missing: Vec<String> = pins.chain(songs).filter(|k| !self.st.icons.borrow().contains_key(k)).collect();
            for key in missing {
                self.st.icons.borrow_mut().insert(key.clone(), None);
                self.to.loader.load(key, None);
            }
        }
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        // An open panel asks by itself, and the bar hears the answer.
        match self.st.music.clock(on_show && playing && !(self.songs_open() && !lists), lists) {
            Clock::Stop => self.cancel(Tick::Ahead),
            Clock::Run => self.after(Tick::Ahead, SETTLE),
            Clock::Again => self.later(Tick::Ahead, SETTLE),
        }
    }
    pub fn look_ahead(&mut self) {
        let asks = self.st.music.look_ahead(self.st.lists);
        self.send(asks);
    }
    pub fn pin_list(&mut self, p: &Playlist) {
        self.set(|c| c.music.toggle_pin(p));
        crate::icons::tidy(&self.st.cfg.music.pins);
        self.dirty |= topic::VIEW | topic::SONGS;
        crate::uia::announce(self, if self.st.cfg.music.pinned(&p.uri) { tr("Pinned to the bar") } else { tr("Taken off the bar") });
    }

    // The panel.

    /// Who plays, for the time when nobody does. A browser is no place for music, except for the page that is one.
    pub fn note_source(&mut self) {
        let Some(t) = &self.st.track else { return };
        let now = if self.st.tube() {
            sites::TUBE.to_string()
        } else {
            let browser = |id: &str| sites::is_browser(&sites::Page { title: "", app: id, exe: id });
            let Some(id) = self.st.player_app(&t.app).filter(|id| !browser(id) && !browser(&t.app)) else { return };
            id
        };
        if self.st.cfg.music.source != now {
            self.set(|c| c.music.source = now);
        }
    }
    /// The button in the bar while nothing plays: the lists where there are any, or else whoever played last.
    pub fn put_music_on(&mut self) {
        if self.st.music.link == Link::On || self.st.web.link == Link::On {
            let at = self.keyboard();
            return self.act(Act::Toggle(What::Player), at);
        }
        match self.st.source() {
            Some(id) => self.show(&id),
            None => {
                let at = self.keyboard();
                self.act(Act::Url(sites::HOME.into()), at);
            }
        }
    }
    /// A click on the music in the bar. The panel is about Spotify or YouTube Music; whoever else plays comes to the front
    /// themselves, if they are to be found.
    pub fn raise_player(&mut self) -> bool {
        let Some(t) = self.st.track.as_ref().filter(|t| !is_spotify(&t.app) && !self.st.tube()) else { return false };
        let Some(id) = self.st.player_app(&t.app) else { return false };
        self.show(&id);
        true
    }
    /// "Open YouTube Music": its window, and the tab in it.
    fn show_page(&mut self) {
        let Some(t) = self.heard.as_ref().or(self.st.track.as_ref()).filter(|_| self.st.tube()) else {
            self.raise_player();
            return;
        };
        let title = t.title.clone();
        // What plays under the name of the browser is in one of its windows, and what was installed in its own.
        let own: Vec<&Win> = self.st.wins.iter().filter(|w| sites::may_be(&t.app, &page(w))).collect();
        let named = |w: &&&Win| sites::site(&title, &w.title) == Some(TUBE);
        let there = own.iter().find(|w| w.aumid.eq_ignore_ascii_case(&t.app) && sites::installed(&w.aumid).is_some());
        let there = there.or_else(|| own.iter().find(named)).or_else(|| own.iter().find(|w| sites::shown(&page(w)) == Some(TUBE)));
        let there = there.map(|w| w.hwnd);
        let mut rest: Vec<isize> = own.iter().filter(|w| sites::is_browser(&page(w)) && sites::installed(&w.aumid).is_none()).map(|w| w.hwnd).collect();
        rest.sort_by_key(|h| *h != self.st.active);
        if there.is_none() && rest.is_empty() {
            let at = self.keyboard();
            return self.act(Act::Url(sites::HOME.into()), at);
        }
        self.close(false);
        let Some(h) = there else {
            // It is in a tab behind another one. Browsers take a moment to say which tabs they have.
            util::thread("tabs", move || smooth_platform::tabs::bring(&rest, |name| sites::tab(&title, name)));
            return;
        };
        if let Some(id) = self.st.owner.get(&h).cloned() {
            self.poke(&id, Poke::Hop(STEP));
        }
        wins::activate(h);
    }
    pub fn open_songs(&mut self) {
        self.st.choose_panel();
        // A face needs nothing but the song. The lists are asked for when somebody goes there.
        self.st.face = self.st.cfg.look.player != Player::Plain && self.st.track.is_some();
        if self.st.face {
            return;
        }
        self.open_lists();
    }
    fn open_lists(&mut self) {
        self.tube_watch(self.st.at_web);
        if !self.st.mini {
            return;
        }
        self.st.drafts.remove(&Field::Song);
        self.st.drafts.remove(&Field::Lists);
        // What could not be loaded may be there by now.
        self.st.icons.borrow_mut().retain(|k, i| i.is_some() || !k.starts_with(COVER));
        let now = self.st.now;
        let asks = self.st.songs_mut().open(now);
        self.wish(asks);
        self.lists_seen();
        if let Some(f) = self.song_field() {
            self.set_field(Some(f));
        }
        self.tell_renewed();
    }
    /// What the playlists are called now that Spotify does not list.
    fn lists_seen(&mut self) {
        if self.st.at_web {
            return;
        }
        let m = &mut self.st.music;
        let added = self.st.cfg.music.added.iter().map(|p| p.uri.clone()).filter(|u| !m.lists.has(u)).collect::<Vec<_>>();
        let asks = m.renew(self.st.now, added.iter().map(String::as_str));
        self.send(asks);
    }
    pub fn lists_typed(&mut self) {
        self.st.songs_mut().lists.begin();
        self.dirty |= topic::VIEW | topic::SONGS;
    }
    pub fn close_songs(&mut self) {
        for t in [Tick::Queue, Tick::Song, Tick::Said] {
            self.cancel(t);
        }
        if self.st.at_web {
            self.tube_watch(false);
        }
        if let Some(line) = &self.to.spotify {
            line.quiet(self.st.music.awaited());
        }
    }
    /// Something else plays now: what was the song before?
    pub fn song_changed(&mut self, old: Option<(String, String)>) {
        if self.panel() != Some(&What::Player) {
            return;
        }
        // The page says by itself what comes next now.
        if self.st.at_web {
            return;
        }
        if crate::views::sleeve::shown(&self.st) {
            // It is about the song, whoever plays it.
            self.st.choose_panel();
            self.dirty |= topic::VIEW;
            return;
        }
        if !self.st.mini || self.st.music.link != Link::On {
            match &self.st.track {
                None => self.close(true),
                // The panel is about what plays: another player brings its own.
                Some(t) if !self.st.mini && !self.st.lyrics.open && (is_spotify(&t.app) && self.st.large || self.st.tube() && !self.st.large) => {
                    self.dirty |= topic::VIEW;
                    self.open_songs();
                }
                _ => {}
            }
            return;
        }
        let ours = |t: Option<(&str, &str)>| t.filter(|(app, _)| is_spotify(app)).map(|t| t.1.to_string());
        let now = ours(self.st.track.as_ref().map(|t| (t.app.as_str(), t.title.as_str())));
        if now != ours(old.as_ref().map(|t| (t.0.as_str(), t.1.as_str()))) {
            self.st.music.song();
            self.later(Tick::Queue, SETTLE);
            self.dirty |= topic::SONGS;
        }
    }
    pub fn look_at_queue(&mut self) {
        if self.songs_open() {
            let asks = self.st.songs_mut().look();
            self.wish(asks);
        }
    }
    pub fn song_typed(&mut self) {
        self.later(Tick::Song, PAUSE);
    }
    pub fn search_songs(&mut self) {
        if self.songs_open() {
            let q = self.st.draft(Field::Song).to_string();
            let asks = self.st.songs_mut().typed(&q);
            self.wish(asks);
        }
    }
    /// Enter before there is an answer: do not wait for a pause in the typing.
    pub fn first_song(&mut self) {
        self.cancel(Tick::Song);
        self.search_songs();
    }
    /// The field that can be seen, so letters belong to it.
    pub fn song_field(&self) -> Option<Field> {
        let m = self.st.songs();
        if !self.st.mini || self.st.face || m.link != Link::On || m.browse.depth() > 0 || self.st.lyrics.open {
            return None;
        }
        match m.tab {
            Tab::Next => None,
            Tab::Playlists => Some(Field::Lists),
            Tab::Search => Some(Field::Song),
        }
    }
    /// The panel, wherever it is.
    fn song_page(&self) -> Option<&crate::surface::Surface> {
        let id = self.shown.panel.as_ref()?.monitor;
        let s = self.screens.iter().find(|s| s.m.id == id)?;
        [Slot::Sheet, Slot::Pop, Slot::Bar(smooth_core::config::Island::Music)].into_iter().filter_map(|x| s.surface(x)).find(|s| s.what == What::Player)
    }
    /// Keys in the panel, as long as no single control has the keyboard. `false`: it is for somebody else.
    pub fn songs_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        if !self.songs_open() || self.shown.menu.is_some() || self.st.songs().link != Link::On || self.st.lyrics.open {
            return false;
        }
        let paged = self.st.songs().browse.depth() > 0;
        let alt = win::held(VK_MENU);
        match k {
            VK_ESCAPE | VK_BROWSER_BACK if paged => {
                self.walk(Walk::Back);
                return true;
            }
            VK_LEFT if alt => {
                if paged {
                    self.walk(Walk::Back);
                }
                return true;
            }
            _ => {}
        }
        let opens = shift && k == VK_RETURN || alt && k == VK_RIGHT;
        if let Some((w, slot, p)) = self.focus {
            // What the menu of a control is about is what the control is about.
            let spot = self.screens.iter().find(|s| s.input == w).and_then(|s| s.spot(slot, p));
            let Some(Act::Open(What::Menu(Menu::Music(t)))) = spot.map(|(s, _)| s.alt.clone()) else { return false };
            if !opens && !(ctrl && k == VK_RETURN) {
                return false;
            }
            self.pick(t, opens);
            return true;
        }
        if !paged && self.st.songs().tab == Tab::Playlists {
            return self.lists_key(k, ctrl, shift, opens);
        }
        if !paged && !(self.st.songs().tab == Tab::Search && self.st.songs().browse.found_for(self.st.draft(Field::Song))) {
            return false;
        }
        let go = match k {
            VK_UP => Go::By(-1),
            VK_DOWN => Go::By(1),
            VK_PRIOR => Go::By(-5),
            VK_NEXT => Go::By(5),
            VK_HOME if ctrl || paged => Go::First,
            VK_END if ctrl || paged => Go::Last,
            _ => {
                let b = &self.st.songs().browse;
                let chosen = b.chosen().map(|h| h.owned());
                match (k, chosen) {
                    (VK_RETURN, Some(t)) if opens || ctrl => self.pick(t, opens),
                    (VK_RETURN, Some(t)) => {
                        if let Some(a) = b.play(t.hit()) {
                            self.song(Act::Song(a));
                        }
                    }
                    // Nothing is chosen on a page: then it is about the page.
                    (VK_RETURN, None) if paged && !shift && !ctrl => {
                        if let Some(a) = b.page().and_then(|p| b.play(Hit::Card(&p.card))) {
                            self.song(Act::Song(a));
                        }
                    }
                    (VK_RIGHT, Some(t)) if opens => self.pick(t, true),
                    (VK_APPS, Some(t)) => self.song_menu(t),
                    (VK_F10, Some(t)) if shift => self.song_menu(t),
                    _ => return false,
                }
                return true;
            }
        };
        self.st.songs_mut().browse.go(go);
        self.reveal = true;
        self.dirty |= topic::SONGS;
        crate::uia::announce(self, &spotify::chosen(&self.st));
        true
    }
    /// The same in the library. Up and down go by rows. Left and right go from tile to tile, unless they have to do with
    /// the words in the field.
    fn lists_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool, opens: bool) -> bool {
        let st = &self.st;
        if let (VK_RETURN, Some(u)) = (k, spotify::link(st)) {
            self.walk(Walk::Keep(u));
            return true;
        }
        let typed = spotify::sought(st);
        let end = st.drafts.get(&Field::Lists).is_none_or(|t| t.caret == t.len() && t.anchor == t.caret);
        let (n, chosen) = {
            let all = spotify::shown(st);
            (all.len(), st.songs().lists.at(all.len(), typed).map(|i| (i, all[i].clone().into_owned())))
        };
        let row = if st.songs().lists.shelf == Shelf::Playlists { spotify::COLS as isize } else { 1 };
        let across = row > 1 && !ctrl && !shift && !opens;
        let go = match k {
            VK_UP => Go::By(-row),
            VK_DOWN => Go::By(row),
            VK_PRIOR => Go::By(if row > 1 { -2 * row } else { -5 }),
            VK_NEXT => Go::By(if row > 1 { 2 * row } else { 5 }),
            VK_HOME if ctrl => Go::First,
            VK_END if ctrl => Go::Last,
            VK_LEFT if across && chosen.as_ref().is_some_and(|c| c.0 > 0) => Go::By(-1),
            VK_RIGHT if across && end && (chosen.is_some() || !typed) => Go::By(1),
            _ => {
                let Some((_, c)) = chosen else { return false };
                match k {
                    VK_RETURN if opens || ctrl => self.pick(Thing::Card(c), opens),
                    VK_RETURN => self.song(Act::Song(Ask::Play { context: c.uri, from: None })),
                    VK_RIGHT if opens => self.pick(Thing::Card(c), true),
                    VK_APPS => self.song_menu(Thing::Card(c)),
                    VK_F10 if shift => self.song_menu(Thing::Card(c)),
                    _ => return false,
                }
                return true;
            }
        };
        self.st.songs_mut().lists.go(go, n, typed);
        self.reveal = true;
        self.dirty |= topic::SONGS;
        crate::uia::announce(self, &spotify::chosen(&self.st));
        true
    }
    /// Open what the keyboard is on, or put it into the queue.
    fn pick(&mut self, t: Thing, opens: bool) {
        if opens {
            let card = match &t {
                Thing::Song(t) => t.record(),
                Thing::Card(c) => Some(c.clone()),
            };
            if let Some(c) = card {
                self.walk(Walk::Open(c));
            }
        } else if let Some(a) = queues(t.hit()) {
            self.song(Act::Song(a));
        } else if matches!(t, Thing::Card(_)) {
            self.st.songs_mut().word = Some(Word::OneByOne);
            self.dirty |= topic::SONGS;
            crate::uia::announce(self, &spotify::speech(&self.st));
            self.later(Tick::Said, 5000);
        }
    }
    fn song_menu(&mut self, t: Thing) {
        let Some((r, at)) = self.song_page().and_then(|s| Some((s.page.chosen()?.offset(s.rect.x, s.rect.y), s.rect))) else { return };
        // It may be scrolled out of sight.
        let y = r.bottom().clamp(at.y, at.bottom());
        self.act(Act::Open(What::Menu(Menu::Music(t))), At { from: r, x: r.x + 60.0, y, ..self.keyboard() });
    }
    /// Look around.
    pub fn walk(&mut self, w: Walk) {
        self.dirty |= topic::VIEW | topic::SONGS;
        match w {
            Walk::Open(card) => {
                let from = self.song_page().map_or(0.0, |s| s.page.scrolled());
                let now = self.st.now;
                let asks = self.st.songs_mut().show(card, from, now);
                self.set_field(None);
                self.wish(asks);
                crate::uia::announce(self, &spotify::arrived(&self.st));
            }
            Walk::Back => {
                self.st.songs_mut().browse.back();
                self.st.songs_mut().word = None;
                if let Some(f) = self.song_field() {
                    self.show_focus(None);
                    self.set_field(Some(f));
                }
                crate::uia::announce(self, &spotify::arrived(&self.st));
            }
            Walk::Only(o) => self.st.songs_mut().browse.show(o),
            Walk::Find(words) => {
                self.cancel(Tick::Song);
                let now = self.st.now;
                let mut asks = self.st.songs_mut().turn(Tab::Search, now);
                // Songs of an artist were asked for, not the artist once more.
                self.st.songs_mut().browse.show(if words.starts_with("artist:") { Only::Songs } else { Only::All });
                self.st.drafts.insert(Field::Song, TextBox::new(&words));
                self.show_focus(None);
                self.set_field(Some(Field::Song));
                asks.extend(self.st.songs_mut().typed(&words));
                self.dirty |= topic::EDIT;
                self.wish(asks);
            }
            Walk::Shelf(s) => {
                let now = self.st.now;
                let asks = self.st.songs_mut().shelf(s, now);
                self.set_field(Some(Field::Lists));
                self.wish(asks);
            }
            Walk::Keep(uri) => {
                let asks = self.st.music.add(&uri);
                self.send(asks);
            }
            Walk::Drop(uri) => {
                self.set(|c| c.music.drop_added(&uri));
                crate::uia::announce(self, tr("Removed from this list"));
            }
            Walk::Paste => {
                self.ask_clipboard(clipboard::read_text, |a, text| a.link_pasted(&text.unwrap_or_default()));
            }
            Walk::Forget => self.st.songs_mut().browse.recent.clear(),
            Walk::Mix(uri) => {
                let luck = util::random::<8>().map_or(0, u64::from_le_bytes);
                let asks = self.st.songs_mut().mix(&uri, luck);
                self.wish(asks);
            }
        }
    }
    /// A link to a playlist was copied, or was it?
    fn link_pasted(&mut self, text: &str) {
        match pasted(text) {
            Some(Pasted::Playlist(_)) => {
                self.st.drafts.insert(Field::Lists, TextBox::new(text.trim()));
                self.lists_typed();
                self.show_focus(None);
                self.set_field(Some(Field::Lists));
                self.dirty |= topic::EDIT;
                if let Some(u) = spotify::link(&self.st) {
                    self.walk(Walk::Keep(u));
                }
            }
            _ => {
                self.st.music.word = Some(Word::NoLink);
                crate::uia::announce(self, &spotify::speech(&self.st));
                self.later(Tick::Said, 9000);
            }
        }
    }
    pub fn song(&mut self, a: Act) {
        match a {
            // From the panel or from the bar: what it is about knows whose it is.
            Act::Song(a) if a.of_tube() == Some(true) => {
                let asks = self.st.web.click(a);
                self.tube_send(asks);
            }
            Act::Song(a) => {
                let starts = matches!(a, Ask::Play { .. } | Ask::One(_) | Ask::Jump(..));
                let asks = self.st.music.click(a);
                if starts && !asks.is_empty() {
                    let _ = self.to.media.send(smooth_platform::media::Cmd::Ours);
                }
                self.send(asks);
            }
            Act::Face => {
                self.set_field(None);
                self.close_songs();
                self.open_songs();
                self.dirty |= topic::VIEW;
            }
            Act::SongTab(t) => {
                if std::mem::take(&mut self.st.face) {
                    self.st.songs_mut().tab = t;
                    self.dirty |= topic::VIEW;
                    return self.open_lists();
                }
                self.set_field(None);
                let now = self.st.now;
                let asks = self.st.songs_mut().turn(t, now);
                self.wish(asks);
                self.lists_seen();
                if let Some(f) = self.song_field() {
                    self.set_field(Some(f));
                }
                self.dirty |= topic::VIEW;
            }
            Act::Walk(w) => self.walk(w),
            Act::SongAgain => {
                let now = self.st.now;
                let asks = self.st.songs_mut().retry(now);
                self.wish(asks);
            }
            // Only what looked like the address of a song, an album or a playlist gets this far.
            Act::SongShow(uri) if smooth_core::tube::ours(&uri) => {
                self.tube_do(smooth_core::tube::show(&uri));
                self.show_page();
            }
            Act::SongShow(uri) => {
                let at = self.keyboard();
                self.act(Act::Url(uri), at);
            }
            Act::ShowPlayer if !self.st.mini || self.st.at_web || self.st.tube() => self.show_page(),
            Act::ShowPlayer => {
                let app = self.st.spotify().map(|t| t.app.clone());
                let known = app.and_then(|a| self.st.player_app(&a)).or_else(|| self.st.apps.iter().find(|a| is_spotify(&a.id) || a.name == "Spotify").map(|a| a.id.clone()));
                match known {
                    Some(id) => self.show(&id),
                    None => {
                        let at = self.keyboard();
                        self.act(Act::Url("spotify:".into()), at);
                    }
                }
            }
            _ => {}
        }
    }

    // What it says.

    pub fn tell_spotify(&mut self, a: Ask) {
        // A test answers by itself.
        if self.run.hands_off {
            return;
        }
        let client = self.st.cfg.music.spotify.clone();
        self.spotify().ask(&client, a);
    }
    pub fn spotify_says(&mut self, e: Event) {
        if matches!(&e, Event::Answer(a, r) if self.tune_answered(a, r)) {
            return;
        }
        self.dirty |= topic::SONGS;
        match e {
            Event::Page(url) => {
                if self.st.music.link == Link::Waiting {
                    self.st.sign_in = Some(url);
                    self.connecting(Connecting::Reopen);
                }
            }
            Event::Signed(r) => {
                let missed = r == Err(Trouble::TimedOut);
                self.signed(r);
                // They are in the browser, and done there. After five minutes they may be anywhere.
                if missed {
                    if self.settings_page() == Some(Page::Music) {
                        self.step_moved();
                    }
                } else {
                    self.open(What::Settings(Page::Music), None, None);
                    self.step_moved();
                }
            }
            Event::Answer(a, r) => {
                let title = self.st.spotify().map(|t| t.title.clone());
                let was = (self.st.music.word, self.st.music.link);
                let failed = r.as_ref().err().copied();
                let part = match r.as_deref() {
                    Ok(Answer::Part(p)) => p.cards.iter().filter_map(|c| c.list()).collect(),
                    _ => vec![],
                };
                let Next { asks, later } = self.st.music.came(&a, r.map(|a| *a), title.as_deref());
                if failed.is_some() && matches!(a, Ask::Jump(..)) {
                    // It will not get to that song: what is heard now is what plays.
                    self.stayed();
                }
                // Their names and pictures are new for the bar too.
                let fresh = match &a {
                    Ask::Playlists(_) => Some(part),
                    Ask::Page(u) => self.st.music.browse.page().filter(|p| p.card.uri == *u && p.content.here().is_some()).and_then(|p| Some(vec![p.card.list()?])),
                    _ => None,
                };
                if let Some(l) = fresh {
                    self.set(|c| _ = c.music.refresh_pins(&l));
                }
                if let Some((l, add)) = self.st.music.named.take().and_then(|(c, add)| Some((c.list()?, add))) {
                    if add {
                        self.set(|c| c.music.add(&l));
                        self.st.drafts.insert(Field::Lists, TextBox::default());
                        self.lists_typed();
                        self.dirty |= topic::EDIT;
                    } else {
                        self.set(|c| _ = c.music.refresh_pins(&[l]));
                    }
                }
                if self.songs_open() {
                    self.send(asks);
                    if let Some(ms) = later {
                        self.later(Tick::Queue, ms);
                    }
                    let now = (self.st.music.word, self.st.music.link);
                    if now != was || !a.looks() {
                        crate::uia::announce(self, &spotify::speech(&self.st));
                    } else if matches!(a, Ask::Search(_) | Ask::Page(_)) {
                        crate::uia::announce(self, &spotify::arrived(&self.st));
                    }
                } else if let (Ask::Jump(..) | Ask::Play { .. } | Ask::Mine { .. }, Some(w)) = (&a, self.st.music.word) {
                    // A click on a cover in the bar came to nothing. Nobody sees the panel, so it is said here.
                    let (title, mut text) = spotify::word(w, false);
                    if let (Ask::Play { context, .. }, Some(Fault::Gone)) = (&a, failed) {
                        if self.st.cfg.music.pinned(context) {
                            text = tr("Spotify cannot find this playlist. Right-click its place in the bar to unpin it.").into();
                        }
                    }
                    self.say(title, &text);
                }
                self.cancel(Tick::Said);
                if matches!(self.st.music.word, Some(Word::Liked | Word::Unliked | Word::Queued | Word::Saved | Word::Unsaved | Word::OneByOne | Word::Added | Word::NoSongs)) {
                    self.after(Tick::Said, 5000);
                }
            }
            Event::Shared(on) => {
                self.st.music.shared = Some(on);
                self.dirty |= topic::VIEW;
            }
            Event::Forgotten(true) => {}
            Event::Forgotten(false) => self.say(tr("That did not work"), tr("Windows Credential Manager still has the key. Remove the entry “ButterSmooth/Spotify” there.")),
        }
    }
    fn signed(&mut self, r: Result<String, Trouble>) {
        self.st.sign_in = None;
        let m = &mut self.st.music;
        match r {
            Ok(client) => {
                let guide = m.guide.take();
                *m = Music::new(Link::On);
                m.guide = guide;
                let old = self.st.cfg.music.spotify.clone();
                if !old.is_empty() && old != client {
                    self.spotify().forget(old);
                }
                self.st.drafts.remove(&Field::SpotifyId);
                self.set(|c| c.music.spotify = client);
            }
            Err(t) => m.link = Link::Stopped(t),
        }
    }

    // Connecting.

    pub fn connecting(&mut self, c: Connecting) {
        match c {
            Connecting::Start => {
                let id = self.st.cfg.music.spotify.clone();
                let step = match self.st.music.link {
                    _ if id.is_empty() => Step::About,
                    Link::Stopped(t) => t.step(),
                    _ => Step::Allow,
                };
                if !id.is_empty() {
                    self.st.drafts.insert(Field::SpotifyId, TextBox::new(&id));
                }
                // Somebody who has begun goes on where they were.
                let begun = self.st.music.guide.is_some() && self.st.music.link != Link::On;
                if !begun {
                    self.st.music.guide = Some(Guide::at(step));
                }
                self.open(What::Settings(Page::Music), None, None);
                self.step_moved();
            }
            Connecting::Step(s) => self.step_to(s),
            Connecting::Next => {
                if let Some(s) = self.st.music.guide.as_ref().and_then(Guide::next) {
                    self.step_to(s);
                }
            }
            Connecting::Leave => {
                self.stop_waiting();
                self.st.music.guide = None;
                self.set_field(None);
                self.step_moved();
            }
            Connecting::Page(url) => {
                if let Some(g) = &mut self.st.music.guide {
                    g.opened = true;
                }
                let at = self.keyboard();
                self.act(Act::Url(url.into()), at);
            }
            Connecting::Copy(s) => {
                if self.copy(s) {
                    if let Some(g) = &mut self.st.music.guide {
                        g.copied = Some(s);
                    }
                    self.dirty |= topic::VIEW;
                    crate::uia::announce(self, tr("Copied"));
                }
            }
            Connecting::Allow => {
                let Some(id) = client_id(self.st.draft(Field::SpotifyId)) else { return self.step_to(Step::ClientId) };
                self.st.music.guide.get_or_insert_with(|| Guide::at(Step::Allow)).step = Step::Allow;
                self.st.music.link = Link::Waiting;
                self.st.sign_in = None;
                let page = Sheet {
                    language: i18n::language_code(),
                    good: (tr("Spotify is connected"), tr("You can close this page and go back to ButterSmooth.")),
                    bad: (tr("Spotify is not connected"), tr("Go back to ButterSmooth: it says what to do next. You can close this page.")),
                };
                self.spotify().sign_in(id, page);
                self.step_moved();
            }
            Connecting::Reopen => {
                if let Some(url) = self.st.sign_in.clone() {
                    let at = self.keyboard();
                    self.act(Act::Url(url), at);
                }
            }
            Connecting::Cancel => {
                self.stop_waiting();
                self.step_to(Step::Allow);
            }
            Connecting::Disconnect => {
                let id = self.st.cfg.music.spotify.clone();
                self.set(|c| c.music.spotify.clear());
                self.st.music = Music::default();
                self.st.sign_in = None;
                self.st.drafts.remove(&Field::SpotifyId);
                self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(COVER) && !k.starts_with(PIN));
                crate::icons::tidy(&[]);
                if !id.is_empty() {
                    self.spotify().forget(id);
                }
                self.dirty |= topic::VIEW | topic::SONGS;
                crate::uia::announce(self, tr("Spotify is not connected"));
            }
        }
    }
    fn stop_waiting(&mut self) {
        self.st.sign_in = None;
        if let Some(line) = &self.to.spotify {
            line.give_up();
        }
        if matches!(self.st.music.link, Link::Waiting | Link::Stopped(_)) {
            self.st.music.link = Link::Out;
        }
    }
    fn step_to(&mut self, s: Step) {
        self.set_field(None);
        self.stop_waiting();
        self.st.music.guide = Some(Guide::at(s));
        self.step_moved();
    }
    /// The Client ID was entered.
    pub fn spotify_id(&mut self) {
        match client_id(self.st.draft(Field::SpotifyId)) {
            Some(id) => {
                self.st.drafts.insert(Field::SpotifyId, TextBox::new(&id));
                self.step_to(Step::Allow);
            }
            None => {
                if let Some(g) = &mut self.st.music.guide {
                    g.trouble = Some(Trouble::NotAnId);
                }
                self.step_moved();
            }
        }
    }
    /// Another step is on show: say it, and let the keyboard go on from there.
    fn step_moved(&mut self) {
        self.dirty |= topic::VIEW;
        self.st.unfolded.clear();
        self.focus_mail = self.focus.is_some();
        let steps = matches!(self.st.music.link, Link::Out | Link::Stopped(_));
        if steps && self.st.music.guide.as_ref().is_some_and(|g| g.step == Step::ClientId) && connect::stand(&self.st) == connect::Stand::Steps {
            self.focus_mail = false;
            self.window_field(Field::SpotifyId);
        }
        crate::uia::announce(self, &connect::speech(&self.st));
    }
}

/// What the wait means in words: seconds, minutes or hours, rounded up.
pub fn span(s: u64) -> String {
    let (n, one, many) = match s {
        0..=90 => (s.max(1), "second", "seconds"),
        91..=5400 => (s.div_ceil(60), "minute", "minutes"),
        _ => (s.div_ceil(3600), "hour", "hours"),
    };
    i18n::plural(n, one, many)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wait_is_told_in_words() {
        assert_eq!([0, 1, 40, 600, 7000].map(span), ["1 second", "1 second", "40 seconds", "10 minutes", "2 hours"].map(String::from));
    }

    /// The whole program with a browser that is made up. `SMOOTH_HOME=<new folder> cargo test -p smooth-shell
    /// a_site_is_a_player -- --ignored`.
    #[test]
    #[ignore = "needs a desktop"]
    fn a_site_is_a_player_of_its_own() {
        use crate::app::{file, Run};
        use smooth_core::config::{Config, Glass, Island};
        use smooth_platform::media::Cmd;
        use windows::Win32::System::WinRT::*;
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Music, Island::Status];
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (tx, _told) = std::sync::mpsc::channel();
        a.to.media = tx;
        a.run_for(300);
        let window =
            |title: &str| Win { hwnd: 9_000_001, title: title.into(), aumid: "Chrome".into(), exe: r"C:\Chrome\chrome.exe".into(), pid: 1, minimized: false, monitor: 1, size: (800.0, 600.0) };
        // As the thread for the media hands it over.
        let mut made = crate::render::demo(true, None, None);
        crate::render::film(&mut made);
        let raw = |title: &str, at: f64| {
            let mut t = made.track.clone().unwrap();
            let p = t.cover.clone().unwrap();
            t.square = Some(std::sync::Arc::new(p.crop(smooth_core::thumb::middle(p.w, p.h))));
            (t.key, t.app, t.title, t.artist, t.position, t.duration, t.at) = (1, "Chrome".into(), title.into(), "AdaVEVO".into(), at, 200.0, Instant::now());
            t
        };
        let say = |a: &mut App, t: Track| {
            // As `track_told` does, which leaves tests alone.
            a.heard = Some(t.clone());
            a.find_sites();
            let t = a.st.dressed(&t);
            a.track(Some(t));
            a.run_for(60);
        };
        a.st.wins = vec![window("One | YouTube Music - Google Chrome")];
        say(&mut a, raw("One (Official Video)", 5.0));
        assert!(!a.st.tube() && a.st.film(), "the window does not say so yet");
        a.st.wins[0].title = "One (Official Video) | YouTube Music - Google Chrome".into();
        a.dirty |= topic::APPS;
        a.run_for(60);
        let t = a.st.track.clone().unwrap();
        assert!(a.st.tube() && !a.st.film() && (t.title.as_str(), t.artist.as_str()) == ("One", "Ada"));
        assert_eq!((a.st.player_name(&t.app, &t.title).as_str(), a.st.player_icon(&t.app, &t.title).as_str()), (TUBE, crate::icons::TUBE));
        // Another page is in front, and somebody wants the next song.
        a.st.wins[0].title = "Mail - Google Chrome".into();
        a.act(Act::Media(Cmd::Next), a.keyboard());
        say(&mut a, raw("Two [Official Audio]", 0.0));
        assert!(a.st.tube() && a.st.track.as_ref().unwrap().title == "Two");
        // The cover opens the panel, as with Spotify, and the browser stays where it is.
        a.act(Act::Toggle(What::Player), a.keyboard());
        a.run_for(400);
        assert!(a.panel() == Some(&What::Player) && a.st.large && !a.st.mini);
        // A key on the keyboard, and the browser tells the next song in pieces: nothing changes its kind meanwhile.
        let stays = |a: &mut App, title: &str, playing: bool, at: f64| {
            let mut t = raw(title, at);
            t.playing = playing;
            say(a, t);
            let t = a.st.track.clone().unwrap();
            assert_eq!((a.st.player_name(&t.app, &t.title).as_str(), a.panel(), a.st.large, a.st.film()), (TUBE, Some(&What::Player), true, false), "{title}");
        };
        stays(&mut a, "Three", false, 30.0);
        stays(&mut a, "Three", false, 0.0);
        stays(&mut a, "Three", true, 0.0);
        for title in ["Four", "Five", "Six"] {
            stays(&mut a, title, false, 1.0);
            stays(&mut a, title, true, 0.0);
        }
        a.act(Act::Lyrics(Lyric::Open(true)), a.keyboard());
        a.run_for(300);
        a.act(Act::Lyrics(Lyric::Open(false)), a.keyboard());
        a.run_for(300);
        assert!(a.st.large);
        // Nothing but its line goes on while it plays.
        a.act(Act::Toggle(What::Player), a.keyboard());
        a.run_for(1500);
        assert!(a.panel().is_none());
        let before = smooth_compose::tally::sums();
        a.run_for(4000);
        let painted = smooth_compose::tally::sums()[0] - before[0];
        println!("closed, and a song plays: {painted} layers painted in 4 s");
        // A video of the same browser is one, with its wide picture, and has no panel of its own.
        a.st.wins[0].title = "A Film - YouTube - Google Chrome".into();
        say(&mut a, raw("A Film", 0.0));
        assert!(!a.st.tube() && a.st.film() && !a.st.dressed(&raw("A Film", 0.0)).title.is_empty());
        // Spotify takes over while the panel is open: it brings its own.
        a.st.wins[0].title = "Seven | YouTube Music - Google Chrome".into();
        say(&mut a, raw("Seven", 0.0));
        a.act(Act::Toggle(What::Player), a.keyboard());
        a.run_for(300);
        assert!(a.st.large);
        let mut s = raw("Song", 0.0);
        (s.key, s.app, s.square) = (2, "Spotify.exe".into(), None);
        say(&mut a, s);
        assert!(a.st.mini && !a.st.large && a.panel() == Some(&What::Player));
    }
}
