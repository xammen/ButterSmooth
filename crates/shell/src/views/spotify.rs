// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The panel behind the cover in the bar, for Spotify: what comes next, playlists, a search, the pages of albums,
//! artists and playlists, and liking a song.
//!
//! Spotify has rules for how its things are shown, which is why some look different from the rest of ButterSmooth: its logo
//! is always there, covers are whole, with corners of 4 and nothing on top of them, no list has more than 20 things
//! (all songs of an album or a playlist may be shown, though), and liking is a plus. See https://developer.spotify.com/documentation/design
use super::bar::music_color;
use super::{home, player, tube};
use crate::icons::{COVER, MARK, MINE};
use crate::logo::{still, Still, STILL_SIZE};
use crate::music::span;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::mark as name_of;
use smooth_compose::{Align, TextStyle};
use smooth_core::browse::Page as Sheet;
use smooth_core::date::countdown;
use smooth_core::i18n::{colon, plural, tr};
use smooth_core::library::Shelf;
use smooth_core::music::{Link, Load, Tab, Word};
use smooth_core::spotify::{pasted, Ask, Card, Fault, Hit, Kind as Sort, Off, Only, Pasted, Playlist, Thing, Track, LIKED, RUN};
use smooth_core::tube::LIKED as OURS;
use smooth_core::{outer, rect, Rect};
use std::borrow::Cow;

pub const W: f32 = 420.0;
const PAD: f32 = 18.0;
const ROW: f32 = 54.0;
pub const COLS: usize = 3;
const GAP: f32 = 12.0;
const NAME: f32 = 30.0;
pub const CORNER: f32 = ART;
/// The best match, and the top of a page with the buttons under it.
const BEST: f32 = 88.0;
const TOP: f32 = 172.0;
const COVER_BIG: f32 = 104.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    match (st.mini, st.songs().link) {
        (false, _) if st.large => super::player::size(st, ctx),
        (false, _) => (home::PLAYER.0, home::PLAYER.1 + super::tune::last(st)),
        (_, Link::On) => (W, 600f32.min(ctx.h - 24.0)),
        _ => (W, 348.0 + super::tune::high(st)),
    }
}
pub fn key(st: &State) -> (String, String) {
    let m = &st.songs();
    let content = match (m.browse.page(), m.tab) {
        (Some(p), _) => format!("{}{}{}", m.browse.depth(), p.card.uri, p.content.here().is_some()),
        (_, Tab::Next) => format!("n{}", m.queue.here().is_some()),
        (_, Tab::Playlists) => format!("p{:?}{}{}", m.lists.shelf, m.lists.rack().cards.here().is_some(), st.draft(Field::Lists).trim()),
        (_, Tab::Search) => format!("s{}{:?}{}", m.browse.found.here().is_some(), m.browse.only, m.browse.turn),
    };
    (format!("player{}{}{}{}", st.at_web, st.mini, st.large, m.link == Link::On), content)
}

/// What went wrong, and what to do about it.
fn fault(f: Fault, web: bool) -> (&'static str, String) {
    if web {
        let (title, text) = tube::fault(f);
        return (title, text.into());
    }
    let (title, text) = match f {
        Fault::Offline => (tr("No connection"), tr("Check your internet connection, then try again.")),
        Fault::Premium => (tr("This needs Spotify Premium"), tr("Without it Spotify lets no other program choose the music. The buttons in the bar work all the same.")),
        Fault::Refused => (tr("Spotify does not allow this"), tr("Whoever made the app needs Spotify Premium. If you have only just got it, it can take a few hours. If the app is somebody else's, they also have to add your account in their dashboard, under “User Management”.")),
        Fault::NoDevice => (tr("Spotify is not playing"), tr("Start any song in Spotify, then try again here.")),
        Fault::Gone => (tr("Not there any more"), tr("Spotify cannot find it. It may have been removed.")),
        Fault::Busy(s) => return (tr("Spotify asks you to wait a moment"), tr("ButterSmooth sent too many requests at once. You can go on in {}.").replace("{}", &span(s))),
        Fault::Quota(Some(s)) => return (tr("The limit of your app is reached"), tr("Spotify limits how many requests an app may send. You can go on in {}.").replace("{}", &span(s))),
        Fault::Quota(None) => (tr("The limit of your app is reached"), tr("Spotify limits how many requests an app may send. Try again later.")),
        Fault::Server => (tr("Spotify has a problem"), tr("It is not your fault. Try again in a moment.")),
        Fault::SignIn | Fault::Client | Fault::Odd => (tr("Spotify gave an unexpected answer"), tr("Try again. If it stays that way, look for a new version of ButterSmooth.")),
    };
    (title, text.into())
}
pub fn word(w: Word, web: bool) -> (&'static str, String) {
    if let Some(title) = tube::word(w).filter(|_| web) {
        return (title, String::new());
    }
    let title = match w {
        Word::Liked => tr("Added to Liked Songs"),
        Word::Unliked => tr("Removed from Liked Songs"),
        Word::Queued => tr("Added to the queue"),
        Word::Saved => tr("Added to your library"),
        Word::Unsaved => tr("Removed from your library"),
        Word::OneByOne => return (tr("Only single songs can be queued"), tr("Open the album or playlist to choose songs, or play all of it.").into()),
        Word::Added => tr("Added to this list"),
        Word::NoLink => return (tr("You have not copied a link to a playlist"), tr("In Spotify, right-click the playlist and choose Share, then Copy link to playlist.").into()),
        Word::Renewed => return (tr("Extension up to date"), tr("You have nothing to do.").into()),
        Word::NoSongs => return (tr("You have no liked songs yet"), tr("Click the + beside a song to add it.").into()),
        Word::Moved => return (tr("The queue has changed"), tr("Nothing was skipped. Choose again.").into()),
        Word::Fault(f) => return fault(f, web),
    };
    (title, String::new())
}
/// What is new, for those who cannot see it.
pub fn speech(st: &State) -> String {
    match (st.songs().word.map(|w| word(w, st.at_web)), broken(st).map(|f| fault(f, st.at_web))) {
        (Some((title, text)), _) | (None, Some((title, text))) => format!("{title}. {text}"),
        _ => String::new(),
    }
}
/// What went wrong with the list on show.
fn broken(st: &State) -> Option<Fault> {
    let m = &st.songs();
    match (m.browse.page(), m.tab) {
        (Some(p), _) => failure(&p.content),
        (_, Tab::Next) => failure(&m.queue),
        (_, Tab::Playlists) => failure(&m.lists.rack().cards),
        (_, Tab::Search) => failure(&m.browse.found),
    }
}
/// What came, for those who cannot see it: a page, or the best of what was found.
pub fn arrived(st: &State) -> String {
    let m = &st.songs();
    match m.browse.page() {
        Some(p) => label(Hit::Card(&p.card)) + &p.content.here().filter(|c| c.total > 0 && c.albums.is_empty()).map_or(String::new(), |c| format!(", {}", songs(c.total))),
        None if m.tab == Tab::Search && m.browse.found.here().is_some() => match m.browse.chosen() {
            Some(h) => format!("{}{}{}", tr("Best match"), colon(), label(h)),
            None => tr("Nothing found").into(),
        },
        None => String::new(),
    }
}
/// What the keys have got to.
pub fn chosen(st: &State) -> String {
    if st.songs().tab == Tab::Playlists && st.songs().browse.depth() == 0 {
        let all = shown(st);
        return st.songs().lists.at(all.len(), sought(st)).map(|i| label(Hit::Card(&all[i]))).unwrap_or_default();
    }
    st.songs().browse.chosen().map(label).unwrap_or_default()
}
fn failure<T>(l: &Load<T>) -> Option<Fault> {
    match l {
        Load::Failed(f) => Some(*f),
        _ => None,
    }
}

// Words for things.

fn kept(n: u32) -> String {
    tr("Spotify does not show {}").replace("{}", &plural(n.into(), "playlist", "playlists"))
}
fn songs(n: u32) -> String {
    plural(n.into(), "song", "songs")
}
fn sort(k: Sort) -> &'static str {
    match k {
        Sort::Album => tr("Album"),
        Sort::Single => tr("Single"),
        Sort::Compilation => tr("Compilation"),
        Sort::Artist => tr("Artist"),
        Sort::Playlist => tr("Playlist"),
        Sort::Liked => tr("Your library"),
    }
}
fn only(o: Only) -> &'static str {
    match o {
        Only::All => tr("All"),
        Only::Songs => tr("Songs"),
        Only::Albums => tr("Albums"),
        Only::Artists => tr("Artists"),
        Only::Playlists => tr("Playlists"),
    }
}
/// What stands under a name. `all`: also what it is, where no heading says so.
fn about(h: Hit, all: bool) -> String {
    let (kind, by, year) = match h {
        Hit::Song(t) => (all.then(|| if t.song() { tr("Song") } else { tr("Episode") }), t.artist.clone(), ""),
        Hit::Card(c) => ((all || matches!(c.kind, Sort::Single | Sort::Compilation)).then(|| sort(c.kind)), c.makers(), c.year.as_str()),
    };
    let parts = [kind.unwrap_or_default(), by.as_str(), year];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
}
fn name(h: Hit<'_>) -> &str {
    match h {
        Hit::Song(t) => &t.title,
        Hit::Card(c) => called(c),
    }
}
/// Even if Spotify does not say what it is called.
fn called(c: &Card) -> &str {
    if c.name.is_empty() {
        tr("Playlist without a name")
    } else {
        &c.name
    }
}
/// The address of its picture. The liked songs have one of ours.
fn face(c: &Card) -> Option<&str> {
    if c.kind == Sort::Liked {
        Some(MINE)
    } else {
        c.cover.as_deref()
    }
}
fn label(h: Hit) -> String {
    let explicit = matches!(h, Hit::Song(t) if t.explicit);
    format!("{}, {}{}", name(h), about(h, true).replace(" · ", ", "), if explicit { format!(", {}", tr("Explicit")) } else { String::new() })
}
/// The menu of a song, an album, an artist or a playlist.
pub fn choices(st: &State, t: &Thing) -> Vec<Option<(char, String, Act)>> {
    let mut v: Vec<Option<(char, String, Act)>> = vec![];
    let open = |c: Card| Act::Walk(Walk::Open(c));
    let here = st.songs().browse.page().map(|p| p.card.uri.as_str());
    let (web, signed) = (st.at_web, st.web_now.as_ref().is_some_and(|n| n.signed));
    let save = |uri: &str, on: bool, add: &str, take: &str| Some((if on { g::CLOSE } else { g::ADD }, if on { take } else { add }.to_string(), Act::Song(Ask::Like(uri.into(), !on))));
    let by = match t {
        Thing::Song(t) => {
            if t.off.is_none() {
                v.push(Some((g::QUEUE, tr("Add to the queue").into(), Act::Song(Ask::Enqueue(t.uri.clone())))));
            }
            if t.song() && (!web || signed) {
                // Only of the song that plays it is known whether it is there. To ask for each one costs a request each.
                let on = here == Some(LIKED) || here == Some(OURS) || st.songs().heart().is_some_and(|(n, on)| on && n.uri == t.uri);
                let (add, take) = if web { (tr("Add to your liked music"), tr("Remove from your liked music")) } else { (tr("Add to Liked Songs"), tr("Remove from Liked Songs")) };
                v.push(save(&t.uri, on, add, take));
            }
            v.push(None);
            if let Some(c) = t.record().filter(|c| Some(c.uri.as_str()) != here) {
                v.push(Some((g::MUSIC, tr("Go to the album").into(), open(c))));
            }
            &t.by
        }
        Thing::Card(c) => {
            v.push(Some((g::PLAY, tr("Play").into(), Act::Song(Ask::Play { context: c.uri.clone(), from: None }))));
            if Some(c.uri.as_str()) != here {
                v.push(Some((g::RIGHT, tr("Open").into(), open(c.clone()))));
            } else if c.saves() && !web {
                let on = st.songs().browse.page().and_then(|p| p.saved).unwrap_or(false);
                v.push(save(&c.uri, on, tr("Add to your library"), tr("Remove from your library")));
            }
            if let Some(l) = c.list().filter(|_| !web) {
                let m = &st.cfg.music;
                v.push(Some(match (m.pinned(&l.uri), m.room()) {
                    (true, _) => (g::UNPIN, tr("Unpin from the bar").into(), Act::PinList(l)),
                    (_, true) => (g::PIN, tr("Pin to the bar").into(), Act::PinList(l)),
                    _ => (g::PIN, tr("Three are pinned already").into(), Act::None),
                }));
                if m.has_added(&c.uri) && !st.songs().lists.has(&c.uri) {
                    v.push(Some((g::CLOSE, tr("Remove from this list").into(), Act::Walk(Walk::Drop(c.uri.clone())))));
                }
            }
            v.push(None);
            &c.by
        }
    };
    for a in by.iter().filter_map(|n| n.card()).filter(|c| Some(c.uri.as_str()) != here).take(3) {
        v.push(Some((g::PERSON, tr("Go to {}").replace("{}", &a.name), open(a))));
    }
    let uri = match t {
        // There a song has no page of its own.
        Thing::Song(_) if web => {
            while v.last().is_some_and(|l| l.is_none()) {
                v.pop();
            }
            return v;
        }
        Thing::Song(t) => &t.uri,
        Thing::Card(c) => &c.uri,
    };
    if v.last().is_some_and(|l| l.is_some()) {
        v.push(None);
    }
    v.push(Some((g::LINK, open_in(st).into(), Act::SongShow(uri.clone()))));
    v
}
fn open_in(st: &State) -> &'static str {
    if st.at_web {
        tr("Open in YouTube Music")
    } else {
        tr("Open in Spotify")
    }
}
fn menu(h: Hit) -> Act {
    if h.uri().is_empty() {
        return Act::None;
    }
    Act::Open(What::Menu(Menu::Music(h.owned())))
}

type Way = (&'static str, Kind, Act);

/// Something to say instead of a list, and a way on.
/// What stands above the words: a sign where something is wrong or asked for, a picture where there is simply nothing.
pub enum Sign {
    Glyph(char),
    Rest(Still),
    /// A note at the end of a list has none: half of one peeking over the foot looks like something that is loading.
    Nothing,
}
impl From<char> for Sign {
    fn from(g: char) -> Sign {
        Sign::Glyph(g)
    }
}
impl From<Still> for Sign {
    fn from(s: Still) -> Sign {
        Sign::Rest(s)
    }
}
pub fn notice(ui: &mut Ui, a: Rect, sign: impl Into<Sign>, title: &str, text: &str, ways: Vec<Way>) {
    let c = ui.c;
    let w = a.w.min(330.0);
    let h = ui.p.height(text, 12.5, 400, w).ceil();
    let sign = sign.into();
    let all = notice_height(ui, a.w, text, !ways.is_empty()) - if matches!(sign, Sign::Nothing) { SIGN_HIGH } else { 0.0 };
    let mut q = a.center(w, all.min(a.h));
    ui.begin(("notice", title), q);
    let top = q.cut_top(if matches!(sign, Sign::Nothing) { 0.0 } else { STILL_SIZE.1 });
    match sign {
        Sign::Glyph(g) => ui.p.icon(g, top, 24.0, c.faint),
        Sign::Rest(s) => still(ui.p, s, top.center(STILL_SIZE.0, STILL_SIZE.1)),
        Sign::Nothing => {}
    }
    q.cut_top(if top.h > 0.0 { 12.0 } else { 0.0 });
    ui.center(title, q.cut_top(20.0), 14.0, 600, c.text);
    q.cut_top(5.0);
    ui.p.text(text, rect(q.x, q.y, q.w, h + 1.0), TextStyle { size: 12.5, weight: 400, align: Align::Center, color: c.dim, wrap: true });
    q.cut_top(h + 16.0);
    let widths: Vec<f32> = ways.iter().map(|b| ui.p.measure(b.0, 13.0, 600) + 34.0).collect();
    let mut row = q.cut_top(34.0).center(widths.iter().sum::<f32>() + 8.0 * widths.len().saturating_sub(1) as f32, 34.0);
    for (i, ((label, kind, act), w)) in ways.into_iter().zip(widths).enumerate() {
        let s = ui.button(row.cut_left(w), None, label, kind, act);
        if i == 0 {
            s.detail = format!("{title}. {text}");
        }
        row.cut_left(8.0);
    }
    ui.end();
}

/// A sign and the room below it.
const SIGN_HIGH: f32 = STILL_SIZE.1 + 12.0;
fn notice_height(ui: &Ui, w: f32, text: &str, ways: bool) -> f32 {
    SIGN_HIGH + 20.0 + 5.0 + ui.p.height(text, 12.5, 400, w.min(330.0)).ceil() + if ways { 16.0 + 34.0 } else { 0.0 }
}

fn mark(ui: &Ui, name: &str, r: Rect) {
    if let Some(b) = ui.st.icon(&format!("{MARK}{name}{}", if ui.c.dark { "-white" } else { "-black" })) {
        ui.p.image_fit(&b, r, 1.0);
    }
}
/// A cover as it is, whole and with nothing on it. It appears softly once it is there.
fn art(ui: &mut Ui, url: Option<&str>, r: Rect, glyph: char) {
    ui.part("cover", r, |ui| picture(ui, url, r, glyph));
}
fn picture(ui: &Ui, url: Option<&str>, r: Rect, glyph: char) {
    if !ui.p.sees(r) {
        return;
    }
    match url.and_then(|u| if u == MINE { ui.st.icon(u) } else { ui.st.icon(&format!("{COVER}{u}")) }) {
        Some(b) if b.w == b.h => ui.p.image(&b, r, CORNER, 1.0),
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => {
            ui.p.fill(r, CORNER, ui.c.track);
            ui.p.icon(glyph, r, (r.h * 0.3).min(26.0), ui.c.faint);
        }
    }
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let all = ui.p.area();
    let tint = music_color(st);
    ui.p.fill_gradient(rect(all.x, all.y, all.w, 130.0), PANEL, &[(0.0, tint.alpha(0.16)), (1.0, tint.alpha(0.0))], false);
    let b = &st.songs().browse;
    // The tabs lie side by side, the sorts of results to the right of the last one, and pages on top of all.
    let sort = Only::ALL.iter().position(|o| *o == b.only).unwrap_or(0) as i32;
    ui.out.place.0 = match (b.depth(), st.songs().tab) {
        (0, Tab::Next) => 0,
        (0, Tab::Playlists) => 1 + st.songs().lists.shelf as i32,
        (0, Tab::Search) => 3 + sort,
        (n, _) => 100 + n as i32,
    };
    ui.out.brisk = typing(st);
    let mut a = all.inset(PAD, PAD);
    head(ui, a.cut_top(56.0));
    a.cut_top(14.0);
    let foot = a.cut_bottom(30.0);
    let row = a.cut_bottom(super::tune::high(st));
    super::tune::row(ui, row);
    a.cut_bottom(12.0);
    footer(ui, foot);
    if st.songs().link != Link::On {
        return unconnected(ui, a);
    }
    ui.out.begin = st.songs().browse.top;
    if let Some(p) = st.songs().browse.page() {
        return sheet(ui, a, p);
    }
    let tab = st.songs().tab;
    let tabs = [(tr("Up next"), Tab::Next), (tr("Playlists"), Tab::Playlists), (tr("Search"), Tab::Search)].map(|(n, t)| (n.to_string(), t == tab, Act::SongTab(t)));
    ui.segments(a.cut_top(36.0), &tabs);
    a.cut_top(12.0);
    if tab == Tab::Search {
        ui.field(a.cut_top(38.0), Field::Song, tr("Find a song, an album, an artist or a playlist"), Some(g::SEARCH), 13.5);
        a.cut_top(10.0);
        if st.songs().browse.found.here().is_some_and(|f| f.count() > 0) {
            chips(ui, a.cut_top(28.0));
            a.cut_top(8.0);
        }
    }
    if tab == Tab::Playlists {
        shelves(ui, a.cut_top(36.0));
        a.cut_top(12.0);
    }
    news(ui, &mut a);
    match tab {
        Tab::Next => match &st.songs().queue {
            Load::Here(q) if q.next.is_empty() => {
                let nothing = if st.at_web { tr("Nothing is playing") } else { tr("Spotify is not playing") };
                let ways = vec![(tr("Playlists"), Kind::Normal, Act::SongTab(Tab::Playlists)), (tr("Search"), Kind::Normal, Act::SongTab(Tab::Search))];
                let (left, title) = if q.now.is_some() { (Still::Dish, tr("Nothing comes next")) } else { (Still::Whole, nothing) };
                notice(ui, a, left, title, tr("Choose a playlist, or search for a song."), ways)
            }
            Load::Here(q) => ui.out.body = Some((a, q.next.len() as f32 * ROW)),
            l => wait(ui, a, failure(l), false),
        },
        Tab::Playlists => library(ui, a),
        Tab::Search => match &st.songs().browse.found {
            Load::No if st.songs().browse.recent.is_empty() => {
                notice(ui, a, g::SEARCH, tr("What would you like to hear?"), tr("Enter plays the best match. Shift+Enter opens it, Ctrl+Enter adds a song to the queue."), vec![])
            }
            Load::Here(_) if st.songs().browse.hits().is_empty() => notice(ui, a, g::SEARCH, tr("Nothing found"), tr("Try other words, or fewer."), vec![]),
            Load::No | Load::Here(_) => ui.out.body = Some((a, tall(&lines(st)))),
            l => wait(ui, a, failure(l), false),
        },
    }
}

/// Somebody is looking for something: what is found is there as fast as they type.
fn typing(st: &State) -> bool {
    let f = match st.songs().tab {
        Tab::Search => Field::Song,
        Tab::Playlists => Field::Lists,
        Tab::Next => return false,
    };
    st.songs().browse.depth() == 0 && st.field == Some(f) && !st.draft(f).trim().is_empty()
}

// The library.

/// Whether the library is narrowed down by some words.
pub fn sought(st: &State) -> bool {
    !st.draft(Field::Lists).trim().is_empty()
}
/// What of the library is on show.
pub fn shown(st: &State) -> Vec<Cow<'_, Card>> {
    let words = st.draft(Field::Lists);
    let of = |words| st.songs().lists.shown(if st.at_web { (OURS, tr("Liked music")) } else { (LIKED, tr("Liked Songs")) }, if st.at_web { &[] } else { &st.cfg.music.added }, words);
    match pasted(words).filter(|_| !st.at_web) {
        // It is there already: here it is.
        Some(Pasted::Playlist(u)) => of("").into_iter().filter(|c| c.uri == u).collect(),
        Some(Pasted::Other) => vec![],
        None => of(words),
    }
}
/// The playlist of the link in the field, if it is not in the library yet.
pub fn link(st: &State) -> Option<String> {
    match pasted(st.draft(Field::Lists)).filter(|_| !st.at_web)? {
        Pasted::Playlist(u) if !st.songs().lists.has(&u) && !st.cfg.music.has_added(&u) => Some(u),
        _ => None,
    }
}
/// Playlists or albums, and a field that finds one of them.
fn shelves(ui: &mut Ui, mut r: Rect) {
    let c = ui.c;
    let on = ui.st.songs().lists.shelf;
    for s in Shelf::ALL {
        let name = match s {
            Shelf::Playlists => tr("Playlists"),
            Shelf::Albums => tr("Albums"),
        };
        let w = ui.p.measure(name, 12.5, 600) + 22.0;
        let q = r.cut_left(w).center(w, 28.0);
        r.cut_left(6.0);
        ui.plate(("shelf", name), q, 14.0, if on == s { c.chosen } else { c.track });
        ui.part(("shelf", name), q, |ui| ui.center(name, q, 12.5, 600, if on == s { c.on_chosen } else { c.dim }));
        ui.spot(q, name, 14.0, Act::Walk(Walk::Shelf(s))).role = Role::Radio(on == s);
    }
    r.cut_left(6.0);
    ui.field(r, Field::Lists, if on == Shelf::Playlists && !ui.st.at_web { tr("Filter or paste a link") } else { tr("Filter") }, Some(g::SEARCH), 13.0);
}
fn library(ui: &mut Ui, a: Rect) {
    let st = ui.st;
    let l = &st.songs().lists;
    if let Some(u) = link(st) {
        let label = if st.songs().adding.is_some() { tr("On its way") } else { tr("Add to this list") };
        let text = tr("It stays here, even if Spotify does not tell other programs about it.");
        return notice(ui, a, g::LINK, tr("Add this playlist?"), text, vec![(label, Kind::Primary, Act::Walk(Walk::Keep(u)))]);
    }
    if l.rack().cards.here().is_none() {
        return wait(ui, a, failure(&l.rack().cards), l.shelf == Shelf::Playlists);
    }
    if shown(st).is_empty() && !l.goes_on() {
        let other = !st.at_web && pasted(st.draft(Field::Lists)).is_some();
        let (title, text, ways) = match l.shelf {
            _ if other => (tr("This is not a link to a playlist"), tr("In Spotify, right-click the playlist and choose Share, then Copy link to playlist."), vec![]),
            Shelf::Albums if !sought(st) => {
                (tr("No albums yet"), if st.at_web { tr("The albums you add to your library appear here.") } else { tr("The albums you save in Spotify appear here.") }, vec![])
            }
            _ => {
                let words = st.draft(Field::Lists).trim().to_string();
                (
                    tr("Nothing found"),
                    tr("Nothing in your library goes by that name."),
                    vec![(if st.at_web { tr("Search in YouTube Music") } else { tr("Search in Spotify") }, Kind::Normal, Act::Walk(Walk::Find(words)))],
                )
            }
        };
        return notice(ui, a, if sought(st) { g::SEARCH } else { g::MUSIC }, title, text, ways);
    }
    let all: f32 = stock(ui, a.w).iter().map(|l| l.1).sum();
    ui.out.body = Some((rect(a.x - RIM, a.y - RIM, a.w + 2.0 * RIM, a.h + RIM), all + RIM));
}
/// Room for the ring around a cover at the edge.
const RIM: f32 = 6.0;
/// A line of the library.
enum Stock<'a> {
    /// What plays is not among them.
    Stranger(String),
    Tiles(usize, Vec<Cow<'a, Card>>),
    Album(usize, Cow<'a, Card>),
    Soon,
    Broken(Fault),
    Rest,
    /// What Spotify keeps to itself, and what to do about it.
    End(String, String, Vec<Way>),
}
fn stock<'a>(ui: &Ui<'a, '_>, w: f32) -> Vec<(Stock<'a>, f32)> {
    let st = ui.st;
    let l = &st.songs().lists;
    let (all, lists, words) = (shown(st), l.shelf == Shelf::Playlists, sought(st));
    let mut v = vec![];
    if let Some(u) = st.songs().stranger(|u| st.cfg.music.has_added(u)).filter(|_| !words) {
        v.push((Stock::Stranger(u.into()), 58.0));
    }
    let none = lists && all.len() == 1 && !words;
    let mut all = all.into_iter().enumerate().peekable();
    while let Some((i, c)) = all.next() {
        if lists {
            let mut row = vec![c];
            while row.len() < COLS && all.peek().is_some() {
                row.extend(all.next().map(|c| c.1));
            }
            v.push((Stock::Tiles(i, row), cell(w)));
        } else {
            v.push((Stock::Album(i, c), ROW));
        }
    }
    let r = l.rack();
    match r.rest {
        Load::Failed(f) => v.push((Stock::Broken(f), 56.0)),
        _ if l.goes_on() => v.push((Stock::Soon, ROW)),
        _ if r.cut && !words => v.push((Stock::Rest, 52.0)),
        _ if lists && !words && !st.at_web => {
            let mut text = tr("Spotify does not show other programs the playlists it makes for you, like Discover Weekly. To add one, copy its link in Spotify and paste it here.").to_string();
            let mut ways = vec![(tr("Paste a link"), Kind::Normal, Act::Walk(Walk::Paste))];
            let title = match r.hidden() {
                0 if none => tr("No playlists yet").to_string(),
                0 => tr("Is a playlist missing?").into(),
                n => {
                    ways.push((tr("Open Spotify"), Kind::Quiet, Act::ShowPlayer));
                    kept(n)
                }
            };
            if st.songs().shared == Some(false) {
                text += " ";
                text += tr("Playlists you make with others may be missing until you allow ButterSmooth to see them.");
                ways.push((tr("Allow"), Kind::Quiet, Act::Connecting(Connecting::Start)));
            }
            let h = 12.0 + notice_height(ui, w, &text, true) - SIGN_HIGH + 20.0;
            v.push((Stock::End(title, text, ways), h));
        }
        _ => {}
    }
    v
}

/// How the last click went. What the whole panel says already is not said twice.
fn news(ui: &mut Ui, a: &mut Rect) {
    let broken = broken(ui.st);
    if let Some(w) = ui.st.songs().word.filter(|w| !matches!((w, broken), (Word::Fault(a), Some(b)) if *a == b)) {
        said(ui, a, w);
    }
}

/// Which sort of result to show.
fn chips(ui: &mut Ui, mut r: Rect) {
    const GAP: f32 = 6.0;
    let c = ui.c;
    let widths = Only::ALL.map(|o| ui.p.measure(only(o), 12.5, 600));
    let free = r.w - widths.iter().sum::<f32>() - GAP * (widths.len() - 1) as f32;
    let pad = (free / widths.len() as f32).min(24.0);
    for (o, w) in Only::ALL.into_iter().zip(widths) {
        let q = r.cut_left(w + pad);
        r.cut_left(GAP);
        let on = ui.st.songs().browse.only == o;
        ui.plate(("sort", only(o)), q, 14.0, if on { c.chosen } else { c.track });
        ui.part(("sort", only(o)), q, |ui| ui.center(only(o), q, 12.5, 600, if on { c.on_chosen } else { c.dim }));
        ui.spot(q, only(o), 14.0, Act::Walk(Walk::Only(o))).role = Role::Radio(on);
    }
}

/// A page on top of the tabs: the way back, and what it is.
fn sheet(ui: &mut Ui, mut a: Rect, p: &Sheet) {
    let c = ui.c;
    let mut r = a.cut_top(36.0);
    ui.back(r.cut_left(34.0), tr("Back"), Act::Walk(Walk::Back)).tip = Some(tr("Back (Alt+←)").into());
    let way = open_in(ui.st);
    let s = ui.icon_button(r.cut_right(36.0).center(34.0, 34.0), g::LINK, way, Act::SongShow(p.card.uri.clone()));
    s.tip = Some(way.into());
    s.detail.clone_from(&p.card.name);
    ui.part("kind", r, |ui| ui.text(sort(p.card.kind), r, TITLE, 600, c.text));
    a.cut_top(8.0);
    news(ui, &mut a);
    ui.out.body = Some((a, tall(&lines(ui.st))));
}

/// A line of the search or of a page. The numbers count what can be chosen with the keyboard.
enum Line<'a> {
    /// The top of a page.
    Top(&'a Sheet),
    /// A heading, and what shows all of its sort.
    Head(String, Option<Only>),
    Best(Hit<'a>),
    Row(usize, Hit<'a>),
    /// A song of an album or a playlist.
    Song(usize, &'a Track, &'a Sheet),
    /// There is more, and it comes when this can be seen.
    Soon,
    /// It did not come.
    Broken(Fault),
    /// The rest is only in Spotify.
    Rest(&'a Sheet),
    /// Spotify starts no more of them at once.
    Some,
    /// Nothing is there yet, or nothing at all.
    Wait(Option<Fault>),
    Closed,
    Empty,
    /// Earlier searches.
    Recent,
    Old(&'a str),
    Note(&'static str),
}
fn tall(l: &[(Line, f32)]) -> f32 {
    l.iter().map(|l| l.1).sum()
}
fn lines(st: &State) -> Vec<(Line<'_>, f32)> {
    let b = &st.songs().browse;
    let mut v = vec![];
    if let Some(p) = b.page() {
        v.push((Line::Top(p), TOP));
        let Load::Here(all) = &p.content else {
            let f = failure(&p.content);
            v.push((Line::Wait(f), if f.is_some() { 190.0 } else { ROW * 4.0 }));
            return v;
        };
        if p.card.uri == LIKED && all.total as usize > RUN {
            v.push((Line::Some, 46.0));
        }
        if all.closed {
            v.push((Line::Closed, 150.0));
        } else if all.songs.is_empty() && all.albums.is_empty() && p.next().is_none() {
            v.push((Line::Empty, 130.0));
        }
        // An album by one artist needs one line for each song.
        let makers = p.card.makers();
        let h = if matches!(p.card.kind, Sort::Playlist | Sort::Liked) || all.songs.iter().any(|t| t.artist != makers || t.off.is_some()) { 48.0 } else { 40.0 };
        if p.card.kind == Sort::Artist && !all.songs.is_empty() {
            v.push((Line::Head(tr("Songs").into(), None), 34.0));
        }
        let mut disc = if all.songs.iter().any(|t| t.disc > 1) { 0 } else { u32::MAX };
        for (i, t) in all.songs.iter().enumerate() {
            if disc != u32::MAX && t.disc != disc {
                disc = t.disc;
                v.push((Line::Head(tr("Disc {}").replace("{}", &disc.to_string()), None), 34.0));
            }
            v.push((Line::Song(i, t, p), h));
        }
        let mut group = None;
        for (i, c) in all.albums.iter().enumerate() {
            let single = c.kind == Sort::Single;
            if group != Some(single) {
                group = Some(single);
                v.push((Line::Head(if single { tr("Singles and EPs") } else { tr("Albums") }.into(), None), 34.0));
            }
            v.push((Line::Row(all.songs.len() + i, Hit::Card(c)), ROW));
        }
        match (&p.more, p.next()) {
            (Load::Failed(f), _) => v.push((Line::Broken(*f), 56.0)),
            (_, Some(_)) => v.push((Line::Soon, ROW)),
            _ if p.cut() => v.push((Line::Rest(p), 52.0)),
            _ => {}
        }
        return v;
    }
    if b.found.here().is_none() {
        v.push((Line::Recent, 34.0));
        v.extend(b.recent.iter().map(|q| (Line::Old(q), 40.0)));
        v.push((Line::Note(tr("They are never saved, and gone when ButterSmooth closes.")), 40.0));
        return v;
    }
    let mut i = 0;
    for s in b.sections() {
        if s.only != Only::All && b.only == Only::All {
            v.push((Line::Head(only(s.only).into(), s.cut.then_some(s.only)), 34.0));
        }
        for h in s.hits {
            v.push(if s.only == Only::All { (Line::Best(h), BEST) } else { (Line::Row(i, h), ROW) });
            i += 1;
        }
    }
    if b.goes_on() {
        v.push((Line::Soon, ROW));
    }
    v
}
/// What a line is called: by what it is about, so that it finds its place in another list.
fn title(l: &Line) -> u64 {
    match l {
        Line::Head(t, _) => name_of(("head", t)),
        Line::Row(_, h) => name_of(("row", h.uri())),
        Line::Song(_, t, _) => name_of(("song", &t.uri, t.number)),
        Line::Old(q) => name_of(("old", q)),
        l => name_of(std::mem::discriminant(l)),
    }
}
fn line(ui: &mut Ui, r: Rect, l: Line) {
    // These have several parts, each with a life of its own.
    if matches!(l, Line::Top(_) | Line::Closed | Line::Empty | Line::Wait(Some(_)) | Line::Rest(_)) {
        return write(ui, r, l);
    }
    ui.part(title(&l), r, |ui| write(ui, r, l));
}
fn write(ui: &mut Ui, r: Rect, l: Line) {
    let (st, c) = (ui.st, ui.c);
    // In the search the keys work while the field has them; a page has no field.
    let b = &st.songs().browse;
    let keys = b.depth() > 0 || st.field == Some(Field::Song) && b.found_for(st.draft(Field::Song));
    let at = b.at().filter(|_| keys);
    match l {
        Line::Top(p) => top(ui, r, p),
        Line::Head(title, all) => {
            let mut q = rect(r.x + 6.0, r.y + 8.0, r.w - 6.0, 22.0);
            if let Some(o) = all {
                let more = tr("See all");
                let w = ui.p.measure(more, 12.0, 600) + 20.0;
                let b = q.cut_right(w);
                ui.center(more, b, 12.0, 600, c.accent);
                ui.spot(b, more, 11.0, Act::Walk(Walk::Only(o))).detail.clone_from(&title);
            }
            ui.text(&title, q, 13.0, 600, c.dim);
        }
        Line::Best(h) => best(ui, r, h, at == Some(0)),
        Line::Row(i, Hit::Song(t)) => song(ui, r, t, b.play(Hit::Song(t)), true, at == Some(i)),
        Line::Row(i, Hit::Card(h)) => card(ui, r, h, at == Some(i)),
        Line::Song(i, t, p) => entry(ui, r, t, p, at == Some(i)),
        Line::Soon => coming(ui, r, b.goes_on()),
        Line::Broken(f) => broke(ui, r, f),
        Line::Some => {
            let text = tr("Spotify lets no other program start this list. ButterSmooth hands it up to {} songs, from the one you choose on.").replace("{}", &RUN.to_string());
            ui.para(&text, rect(r.x + 6.0, r.y, r.w - 12.0, r.h - 8.0), 12.0, c.dim);
        }
        Line::Rest(p) => {
            let label = if st.at_web { tr("See the rest in YouTube Music") } else { tr("See the rest in Spotify") };
            let w = ui.p.measure(label, 13.0, 600) + 54.0;
            ui.button(r.center(w, 34.0), Some(g::LINK), label, Kind::Normal, Act::SongShow(p.card.uri.clone()));
        }
        Line::Wait(None) if ui.st.songs().browse.page().is_some_and(|p| p.card.kind != Sort::Artist) => soon(ui, r),
        Line::Wait(f) => wait(ui, r, f, false),
        Line::Closed => notice(ui, r, g::LOCK, tr("Spotify does not show the songs of this list"), tr("It does not tell other programs which songs are in here. You can still play it."), vec![]),
        Line::Empty => notice(ui, r, g::MUSIC, tr("This list is still empty"), "", vec![]),
        Line::Recent => {
            let mut q = rect(r.x + 6.0, r.y + 6.0, r.w - 6.0, 24.0);
            let clear = tr("Clear everything");
            let w = ui.p.measure(clear, 12.0, 600) + 20.0;
            let b = q.cut_right(w);
            ui.center(clear, b, 12.0, 600, c.dim);
            ui.spot(b, clear, 12.0, Act::Walk(Walk::Forget)).detail = tr("Recent searches").into();
            ui.text(tr("Recent searches"), q, 13.0, 600, c.dim);
        }
        Line::Old(q) => {
            let mut a = r.inset(6.0, 1.5);
            ui.p.icon(g::CLOCK, a.cut_left(26.0).offset(0.0, 1.5), 14.0, c.dim);
            a.cut_left(8.0);
            ui.text(q, a, 13.5, 400, c.text);
            ui.spot(r.inset(0.0, 1.5), q, 10.0, Act::Walk(Walk::Find(q.into()))).detail = tr("Search").into();
        }
        Line::Note(t) => ui.text(t, rect(r.x + 6.0, r.y + 6.0, r.w - 6.0, 18.0), 12.0, 400, c.faint),
    }
}

/// There is more, and it is asked for once this can be seen.
fn coming(ui: &mut Ui, r: Rect, more: bool) {
    if ui.p.sees(r) {
        if more {
            ui.st.more.set(true);
        }
        ui.p.icon(g::MORE, r, 18.0, ui.c.faint);
    }
}
fn broke(ui: &mut Ui, r: Rect, f: Fault) {
    let c = ui.c;
    let label = tr("Try again");
    let mut q = r.inset(6.0, 8.0);
    let w = ui.p.measure(label, 13.0, 600) + 28.0;
    if !matches!(f, Fault::Quota(_)) {
        ui.button(q.cut_right(w).center(w, 34.0), None, label, Kind::Normal, Act::SongAgain).detail = tr("The rest of the list could not be loaded").into();
        q.cut_right(8.0);
    }
    ui.text(tr("The rest of the list could not be loaded"), rect(q.x, q.y + 1.0, q.w, 20.0), 13.0, 600, c.text);
    ui.text(fault(f, ui.st.at_web).0, rect(q.x, q.y + 20.0, q.w, 18.0), 12.0, 400, c.dim);
}

/// The top of a page: the cover, what it is called, and what to do with it.
fn top(ui: &mut Ui, r: Rect, p: &Sheet) {
    let (st, c) = (ui.st, ui.c);
    let k = &p.card;
    let glyph = if k.kind == Sort::Artist { g::PERSON } else { g::MUSIC };
    art(ui, face(k), rect(r.x, r.y, COVER_BIG, COVER_BIG), glyph);
    let x = r.x + COVER_BIG + 16.0;
    let w = r.right() - x;
    let (two, whole) = (ui.p.measure(&k.name, 18.0, 600) > w, ui.p.height(&k.name, 18.0, 600, w));
    let by = k.makers();
    let count = p.content.here().filter(|a| a.total > 0 && k.kind != Sort::Artist).map(|a| songs(a.total));
    let facts = [k.year.clone(), count.unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let h = if two { 50.0 } else { 26.0 };
    let all = h + if by.is_empty() { 0.0 } else { 24.0 } + if facts.is_empty() { 0.0 } else { 20.0 };
    let mut y = r.y + (COVER_BIG - all) / 2.0;
    let title = rect(x, y, w, h);
    ui.begin("name", rect(x, y, w, all.max(h)));
    ui.p.text(&k.name, title, TextStyle { size: 18.0, weight: 600, align: Align::Left, color: c.text, wrap: two });
    if whole > h + 4.0 {
        let s = ui.spot(title, &k.name, 6.0, Act::SongShow(k.uri.clone()));
        s.tip = Some(k.name.clone());
        s.detail = open_in(st).into();
    }
    y += h + 2.0;
    if !by.is_empty() {
        let wide = ui.p.measure(&by, 13.0, 600);
        let q = rect(x, y, wide.min(w - 6.0), 20.0);
        let first = k.by.iter().find_map(|n| n.card());
        ui.text(&by, q, 13.0, if first.is_some() { 600 } else { 400 }, c.dim);
        if first.is_some() || wide > q.w {
            let act = first.as_ref().map_or(Act::None, |a| Act::Walk(Walk::Open(a.clone())));
            let s = ui.spot(rect(q.x - 6.0, q.y - 1.0, q.w + 12.0, 22.0), &by, 8.0, act);
            s.alt = menu(Hit::Card(k));
            s.tip = Some(if wide > q.w { by.clone() } else { tr("Go to the artist").into() });
            s.detail = first.map_or(String::new(), |_| tr("Go to the artist").into());
        }
        y += 22.0;
    }
    let q = rect(x, y, w, 18.0);
    ui.part("facts", q, |ui| ui.text(&facts, q, 12.5, 400, c.dim));
    ui.end();
    // Playing it is the main thing here.
    let mut q = rect(r.x, r.y + COVER_BIG + 14.0, r.w, 36.0);
    let going = st.songs().going.as_deref();
    let here = going == Some(&k.uri);
    let mut button = |ui: &mut Ui, glyph, label: &str, kind, act| {
        let w = ui.p.measure(label, 13.0, 600) + 50.0;
        let b = q.cut_left(w);
        q.cut_left(8.0);
        let s = ui.button(b, Some(glyph), label, kind, act);
        s.detail.clone_from(&k.name);
        s.off = going.is_some();
    };
    button(ui, if here { g::MORE } else { g::PLAY }, if here { tr("On its way") } else { tr("Play") }, Kind::Primary, Act::Song(Ask::Play { context: k.uri.clone(), from: None }));
    button(ui, g::SHUFFLE, tr("Shuffle"), Kind::Normal, Act::Walk(Walk::Mix(k.uri.clone())));
    if k.kind == Sort::Artist && !st.at_web {
        let words = format!("artist:\"{}\"", k.name.replace('"', " "));
        button(ui, g::SEARCH, tr("Songs"), Kind::Normal, Act::Walk(Walk::Find(words)));
    }
    if let Some(l) = k.list().filter(|_| !st.at_web) {
        let b = q.cut_left(36.0);
        let look = pins(ui, b, &l);
        let (col, much) = look.paint(&c);
        ui.p.icon(g::PIN, b, 15.0, col.alpha(col.a * much));
    }
    if k.saves() && !st.at_web {
        let b = q.cut_left(36.0);
        match p.saved {
            Some(on) => plus(ui, b, &k.uri, &k.name, on, if on { tr("Remove from your library") } else { tr("Add to your library") }),
            None if p.unsure => {}
            None => ui.part("like", b, |ui| ui.p.circle(b.cx(), b.cy(), 11.0, c.track)),
        }
    }
}
/// What Spotify wants instead of a heart.
fn plus(ui: &mut Ui, b: Rect, uri: &str, title: &str, on: bool, name: &str) {
    if ui.st.at_web {
        tube::thumb(ui, b, on);
        let s = ui.spot(b, name, soft(b.w.min(b.h)), Act::Song(Ask::Like(uri.into(), !on)));
        (s.role, s.detail, s.tip) = (Role::Toggle(on), title.into(), Some(name.into()));
        return;
    }
    ui.begin("like", b);
    if !on {
        mark(ui, "like", b.center(22.0, 22.0));
    } else if let Some(i) = ui.st.icon(&format!("{MARK}liked")) {
        ui.p.image_fit(&i, b.center(22.0, 22.0), 1.0);
    }
    ui.end();
    let s = ui.spot(b, name, soft(b.w.min(b.h)), Act::Song(Ask::Like(uri.into(), !on)));
    s.role = Role::Toggle(on);
    s.detail = title.into();
    s.tip = Some(name.into());
}
/// Not for every ear.
fn explicit(ui: &Ui, r: Rect) {
    let q = r.center(15.0, 15.0);
    ui.p.fill(q, 3.5, ui.c.track);
    ui.center("E", q, 10.0, 600, ui.c.dim);
}
/// A button at the end of a row that plays it.
fn starts(ui: &mut Ui, b: Rect, k: &Card) {
    let going = ui.st.songs().going.as_deref();
    let here = going == Some(&k.uri);
    let s = ui.icon_button(b, if here { g::MORE } else { g::PLAY }, if here { tr("On its way") } else { tr("Play") }, Act::Song(Ask::Play { context: k.uri.clone(), from: None }));
    s.detail.clone_from(&k.name);
    s.off = going.is_some();
    s.tip = Some(tr("Play (Enter)").into());
}

/// What Spotify thinks was meant.
fn best(ui: &mut Ui, r: Rect, h: Hit, on: bool) {
    let c = ui.c;
    let q = rect(r.x, r.y + 2.0, r.w, r.h - 6.0);
    ui.row_card(h.uri(), q, 12.0, c.card);
    if on {
        ui.out.ring = Some((q.inset(1.0, 1.0), 12.0));
    }
    let b = rect(q.right() - 46.0, q.y, 38.0, q.h).center(36.0, 36.0);
    let words = rect(q.x + 82.0, q.y, b.x - q.x - 88.0, q.h);
    let sub = about(h, true);
    let cut = ui.p.measure(name(h), 16.0, 600) > words.w || ui.p.measure(&sub, 12.5, 400) > words.w;
    let going = ui.st.songs().going.is_some();
    let act = match h {
        Hit::Song(t) if t.off.is_some() => Act::None,
        Hit::Song(t) => Act::Song(Ask::play(t)),
        Hit::Card(k) => Act::Walk(Walk::Open(k.clone())),
    };
    let s = ui.spot(q, &label(h), 12.0, act);
    s.alt = menu(h);
    s.off = matches!(h, Hit::Song(t) if t.off.is_some() || going);
    s.detail = tr("Best match").into();
    s.tip = cut.then(|| format!("{} – {sub}", name(h)));
    let (cover, glyph) = match h {
        Hit::Song(t) => {
            let s = ui.icon_button(b, g::QUEUE, tr("Add to the queue"), Act::Song(Ask::Enqueue(t.uri.clone())));
            s.detail.clone_from(&t.title);
            s.tip = Some(tr("Add to the queue (Ctrl+Enter)").into());
            (&t.cover, g::MUSIC)
        }
        Hit::Card(k) => {
            starts(ui, b, k);
            (&k.cover, if k.kind == Sort::Artist { g::PERSON } else { g::MUSIC })
        }
    };
    art(ui, cover.as_deref(), rect(q.x + 9.0, q.cy() - 32.0, 64.0, 64.0), glyph);
    ui.text(name(h), rect(words.x, q.cy() - 23.0, words.w, 24.0), 16.0, 600, c.text);
    ui.text(&sub, rect(words.x, q.cy() + 2.0, words.w, 19.0), 12.5, 400, c.dim);
}

/// An album, an artist or a playlist among others. A click opens its page, the button plays it.
fn card(ui: &mut Ui, r: Rect, k: &Card, on: bool) {
    let c = ui.c;
    let mut q = r.inset(0.0, 1.5);
    if on {
        ui.out.ring = Some((q.inset(2.0, 0.0), 10.0));
    }
    let all = q;
    let b = q.cut_right(40.0).center(34.0, 34.0);
    let words = rect(q.x + 60.0, q.y, q.w - 66.0, q.h);
    // Under the name of an artist there is nothing to say about the artist.
    let own = matches!(ui.st.songs().browse.page(), Some(p) if p.card.kind == Sort::Artist);
    let makers = if k.by.len() > 1 { k.makers() } else { String::new() };
    let sub = if own { [k.year.as_str(), &makers].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ") } else { about(Hit::Card(k), false) };
    let cut = ui.p.measure(&k.name, 13.5, 600) > words.w || ui.p.measure(&sub, 12.0, 400) > words.w;
    let s = ui.spot(all, &label(Hit::Card(k)), 10.0, Act::Walk(Walk::Open(k.clone())));
    s.alt = menu(Hit::Card(k));
    s.detail = tr("Open").into();
    s.tip = cut.then(|| if sub.is_empty() { k.name.clone() } else { format!("{} – {sub}", k.name) });
    starts(ui, b, k);
    if !ui.p.sees(r) {
        return;
    }
    art(ui, k.cover.as_deref(), rect(q.x + 6.0, q.cy() - 21.0, 42.0, 42.0), if k.kind == Sort::Artist { g::PERSON } else { g::MUSIC });
    let y = if sub.is_empty() { q.cy() - 10.0 } else { q.y + 6.0 };
    ui.text(&k.name, rect(words.x, y, words.w, 20.0), 13.5, 600, c.text);
    ui.text(&sub, rect(words.x, q.y + 26.0, words.w, 18.0), 12.0, 400, c.dim);
}

/// A song on the page of an album or a playlist: its number, and how long it is.
fn entry(ui: &mut Ui, r: Rect, t: &Track, p: &Sheet, on: bool) {
    let (st, c) = (ui.st, ui.c);
    let mut q = r.inset(0.0, 1.0);
    let all = q;
    if on {
        ui.out.ring = Some((all.inset(2.0, 0.0), 10.0));
    }
    let going = st.songs().going.as_deref();
    let here = t.off.is_none() && going == Some(&t.uri);
    let plays = t.off.is_none() && st.songs().now().is_some_and(|n| n.uri == t.uri);
    let sub = match t.off {
        Some(Off::Local) => tr("Your own file: only Spotify itself can play it").to_string(),
        Some(Off::Unavailable) => tr("Not available at the moment").into(),
        None if r.h > 44.0 => t.artist.clone(),
        None => String::new(),
    };
    let queue = q.cut_right(38.0).center(34.0, 34.0);
    let time = q.cut_right(if t.lasts >= 3600 { 54.0 } else { 40.0 });
    let badge = if t.explicit { q.cut_right(22.0) } else { Rect::default() };
    let number = q.cut_left(30.0);
    q.cut_left(10.0);
    q.cut_right(6.0);
    // To measure hundreds of names takes time, and short ones always fit.
    let long = |s: &str, size, weight| s.chars().count() > 20 && ui.p.measure(s, size, weight) > q.w;
    let cut = long(&t.title, 13.5, 600) || long(&sub, 12.0, 400);
    let s = ui.spot(all, &format!("{}. {}, {}", t.number, label(Hit::Song(t)), countdown(t.lasts)), 10.0, if t.off.is_some() { Act::None } else { Act::Song(p.play(t)) });
    s.alt = menu(Hit::Song(t));
    s.off = t.off.is_some() || going.is_some();
    s.tip = cut.then(|| if t.artist.is_empty() { t.title.clone() } else { format!("{} – {}", t.title, t.artist) });
    if t.off.is_some() {
        s.detail.clone_from(&sub);
    } else if plays {
        s.detail = tr("Now playing").into();
    }
    if here {
        s.detail = tr("On its way").into();
        ui.plate("going", all, 10.0, c.accent.alpha(0.14));
    }
    if t.off.is_none() {
        let s = ui.spot(queue, tr("Add to the queue"), soft(queue.w.min(queue.h)), Act::Song(Ask::Enqueue(t.uri.clone())));
        s.detail.clone_from(&t.title);
        s.tip = Some(tr("Add to the queue (Ctrl+Enter)").into());
        ui.p.icon(g::QUEUE, queue, 15.0, c.dim);
    }
    if !ui.p.sees(r) {
        return;
    }
    ui.part("number", number, |ui| {
        if here {
            ui.p.icon(g::MORE, number, 15.0, c.accent);
        } else {
            ui.right(&t.number.to_string(), number, 12.5, 400, if plays { c.accent } else { c.faint });
        }
    });
    let (strong, weak) = if t.off.is_some() { (c.faint, c.faint) } else { (if plays { c.accent } else { c.text }, c.dim) };
    if sub.is_empty() {
        ui.text(&t.title, q, 13.5, 600, strong);
    } else {
        ui.text(&t.title, rect(q.x, q.y + 4.0, q.w, 20.0), 13.5, 600, strong);
        ui.text(&sub, rect(q.x, q.y + 23.0, q.w, 18.0), 12.0, 400, weak);
    }
    if t.explicit {
        explicit(ui, badge);
    }
    if t.lasts > 0 {
        ui.right(&countdown(t.lasts), time, 12.5, 400, weak);
    }
}

/// The song, and whether it is liked.
pub fn head(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let m = &st.songs();
    let here = st.here();
    // It may play on a phone, while something else is paused here. Once Spotify is sure, it is right.
    let there = m.now().filter(|t| here.is_none() || m.settled && here.is_some_and(|h| h.title != t.title));
    let r = a.cut_left(56.0);
    a.cut_left(14.0);
    let (title, artist) = match (there, here) {
        (Some(t), _) => {
            art(ui, t.cover.as_deref(), r, g::MUSIC);
            (t.title.as_str(), t.artist.as_str())
        }
        (None, Some(t)) => {
            match &st.cover {
                Some(k) => ui.part("cover", r, |ui| {
                    if k.1.w != k.1.h {
                        return ui.p.image_fit(&k.1, r, 1.0);
                    }
                    ui.solid();
                    ui.p.image(&k.1, r, CORNER, 1.0);
                }),
                None => art(ui, None, r, g::MUSIC),
            }
            (t.title.as_str(), t.artist.as_str())
        }
        _ => {
            art(ui, None, r, g::MUSIC);
            (tr("Nothing is playing"), "")
        }
    };
    if here.is_some_and(|t| !t.others.is_empty()) {
        let b = a.cut_right(36.0).center(32.0, 32.0);
        ui.icon_button(b, g::CAST, tr("Choose another player"), Act::Media(smooth_platform::media::Cmd::Other));
    }
    if m.link == Link::On {
        let b = a.cut_right(40.0).center(36.0, 36.0);
        match m.heart() {
            Some((t, on)) if st.at_web => plus(ui, b, &t.uri, &t.title, on, if on { tr("Remove from your liked music") } else { tr("Add to your liked music") }),
            Some((t, on)) => plus(ui, b, &t.uri, &t.title, on, if on { tr("Remove from Liked Songs") } else { tr("Add to Liked Songs") }),
            // Its place is kept while it is on its way, so nothing moves when it comes.
            None if m.heart_coming() && !st.at_web => ui.part("like", b, |ui| ui.p.circle(b.cx(), b.cy(), 11.0, c.track)),
            None => {}
        }
    }
    a.cut_right(8.0);
    let two = !artist.is_empty();
    ui.begin("names", a);
    ui.text(title, rect(a.x, a.y + if two { 8.0 } else { 17.0 }, a.w, 21.0), 15.0, 600, c.text);
    ui.text(artist, rect(a.x, a.y + 30.0, a.w, 18.0), 12.5, 400, c.dim);
    ui.end();
    // Once Spotify has said what this is, both lines lead somewhere.
    if let Some(t) = m.now().filter(|t| m.link == Link::On && t.title == title) {
        let ways = [
            (title, 15.0, 600, rect(a.x, a.y + if two { 6.0 } else { 15.0 }, 0.0, 24.0), t.record(), tr("Go to the album")),
            (artist, 12.5, 400, rect(a.x, a.y + 29.0, 0.0, 21.0), t.by.iter().find_map(|n| n.card()), tr("Go to the artist")),
        ];
        for (s, size, weight, r, to, what) in ways {
            let wide = ui.p.measure(s, size, weight);
            let Some(to) = to else { continue };
            let s = ui.spot(rect(r.x - 6.0, r.y, wide.min(a.w) + 12.0, r.h), s, 8.0, Act::Walk(Walk::Open(to)));
            s.alt = menu(Hit::Song(t));
            s.tip = Some(if wide > a.w { s.label.clone() } else { what.into() });
            s.detail = what.into();
        }
        if t.record().is_some() {
            return;
        }
    }
    if ui.p.measure(title, 15.0, 600) > a.w || ui.p.measure(artist, 12.5, 400) > a.w {
        let full = format!("{title} – {artist}");
        let way = opens(st);
        let s = ui.spot(a, &full, 8.0, Act::ShowPlayer);
        s.tip = Some(full);
        s.detail = way;
    }
}
fn opens(st: &State) -> String {
    if st.at_web {
        player::open(st)
    } else {
        tr("Open Spotify").into()
    }
}
/// Where all of this comes from, and the way there.
pub fn footer(ui: &mut Ui, mut a: Rect) {
    super::sleeve::back(ui, &mut a);
    let label = if ui.st.at_web {
        let r = a.cut_left(24.0).center(24.0, 24.0);
        ui.part("web", r, |ui| crate::services::draw(ui, crate::services::Mark::YoutubeMusic, r));
        a.cut_left(8.0);
        tube::ways(ui, a.cut_left(64.0));
        let whole = tr("Open YouTube Music");
        // With long words in both it is the shorter one.
        if ui.p.measure(whole, 13.0, 600) + 28.0 + super::lyrics::door_width(ui) + 8.0 > a.w {
            tr("Open the player")
        } else {
            whole
        }
    } else {
        let r = a.cut_left(80.0);
        ui.part("logo", r, |ui| mark(ui, "logo", r.center(80.0, 22.0)));
        tr("Open Spotify")
    };
    let w = ui.p.measure(label, 13.0, 600) + 28.0;
    ui.button(a.cut_right(w), None, label, Kind::Quiet, Act::ShowPlayer);
    a.cut_right(4.0);
    let w = super::lyrics::door_width(ui);
    super::lyrics::door(ui, a.cut_right(w), true);
}

fn unconnected(ui: &mut Ui, a: Rect) {
    let st = ui.st;
    let start = |label| vec![(label, Kind::Primary, Act::Connecting(Connecting::Start))];
    match st.music.link {
        Link::Waiting => notice(ui, a, g::MORE, tr("Waiting for Spotify"), tr("Agree in your browser to finish connecting."), start(tr("Show the guide"))),
        Link::Stopped(t) => {
            let (title, text) = super::connect::complaint(t);
            notice(ui, a, g::INFO, title, text, start(if st.cfg.music.spotify.is_empty() { tr("Show the guide") } else { tr("Connect again") }))
        }
        _ => notice(
            ui,
            a,
            g::MUSIC,
            tr("Find your Spotify music here"),
            tr("Connect your account to see the next songs, start your playlists and find a song. ButterSmooth guides you step by step."),
            start(if st.music.guide.is_some() { tr("Go on connecting") } else { tr("Connect Spotify") }),
        ),
    }
}

/// How the last click went.
fn said(ui: &mut Ui, a: &mut Rect, w: Word) {
    let c = ui.c;
    let (title, text) = word(w, ui.st.at_web);
    let (glyph, colour) = match w {
        Word::Fault(_) => (g::INFO, c.warn),
        Word::Moved | Word::NoLink | Word::NoSongs => (g::INFO, c.accent),
        _ => (g::CHECK, c.good),
    };
    let wide = a.w - 12.0 - 26.0 - 12.0;
    let h = if text.is_empty() { 0.0 } else { ui.p.height(&text, 12.0, 400, wide).ceil() + 2.0 };
    let mut r = a.cut_top(h + 34.0);
    a.cut_top(10.0);
    ui.plate("said", r, CARD, colour.alpha(0.12));
    ui.begin("said", r);
    r = r.inset(12.0, 8.0);
    ui.p.icon(glyph, r.cut_left(26.0).cut_top(18.0).center(26.0, 18.0).offset(-5.0, 0.0), 14.0, colour);
    ui.text(title, r.cut_top(18.0), 12.5, 600, c.text);
    if h > 0.0 {
        ui.para(&text, rect(r.x, r.y + 2.0, r.w, h), 12.0, c.dim);
    }
    ui.end();
}

/// Nothing to show yet, or nothing at all.
fn wait(ui: &mut Ui, a: Rect, f: Option<Fault>, tiles: bool) {
    if let Some(f) = f {
        let (title, text) = fault(f, ui.st.at_web);
        let mut ways = vec![(tr("Try again"), Kind::Primary, Act::SongAgain)];
        if matches!(f, Fault::Quota(_)) {
            ways.clear();
        }
        if ui.st.at_web && matches!(f, Fault::SignIn | Fault::NoDevice) {
            ways.push((tr("Open YouTube Music"), Kind::Normal, Act::ShowPlayer));
        }
        let glyph = if f == Fault::Offline { g::OFFLINE } else { g::INFO };
        return notice(ui, a, glyph, title, &text, ways);
    }
    // The shape of what is coming, fainter towards the end.
    let track = ui.c.track;
    let faint = |i: usize| track.alpha(track.a * (0.8 - i as f32 * 0.13).max(0.0));
    let mut a = a;
    ui.begin("wait", a);
    if tiles {
        for i in 0..2 {
            for r in a.cut_top(cell(a.w)).columns(COLS, GAP) {
                ui.p.fill(rect(r.x, r.y, r.w, r.w), CORNER, faint(i * 2));
                ui.p.fill(rect(r.x, r.y + r.w + 9.0, r.w * 0.7, 9.0), 4.5, faint(i * 2));
            }
        }
        ui.end();
        return;
    }
    for i in 0..6 {
        let r = a.cut_top(ROW);
        if r.bottom() > ui.p.area().bottom() - 60.0 {
            break;
        }
        ui.p.fill(rect(r.x + 6.0, r.y + 6.0, 42.0, 42.0), CORNER, faint(i));
        ui.p.fill(rect(r.x + 60.0, r.y + 14.0, r.w * [0.5, 0.36, 0.58, 0.42, 0.5, 0.3][i], 10.0), 5.0, faint(i));
        ui.p.fill(rect(r.x + 60.0, r.y + 32.0, r.w * [0.24, 0.3, 0.2, 0.26, 0.18, 0.2][i], 8.0), 4.0, faint(i));
    }
    ui.end();
}

/// The shape of the songs that are coming: they have a number and a length, and no cover.
fn soon(ui: &mut Ui, mut a: Rect) {
    for i in 0..5 {
        let r = a.cut_top(40.0);
        let faint = ui.c.track.alpha(ui.c.track.a * (0.8 - i as f32 * 0.14));
        ui.p.fill(rect(r.x + 20.0, r.cy() - 5.0, 10.0, 10.0), 5.0, faint);
        ui.p.fill(rect(r.x + 40.0, r.cy() - 5.0, r.w * [0.4, 0.28, 0.48, 0.34, 0.42][i], 10.0), 5.0, faint);
        ui.p.fill(rect(r.right() - 66.0, r.cy() - 4.0, 28.0, 8.0), 4.0, faint);
    }
}

/// How wide the button is that opens a playlist.
const DOOR: f32 = 24.0;
/// The height of a playlist with its name, and what separates it from the next.
fn cell(w: f32) -> f32 {
    (w - GAP * (COLS - 1) as f32) / COLS as f32 + NAME + 10.0
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    ui.out.brisk = typing(st);
    match st.songs().tab {
        _ if !st.mini => {}
        _ if st.songs().browse.depth() > 0 => {
            // The same song in two lists is in two places.
            let was = ui.enter(st.songs().browse.page().map(|p| &p.card.uri));
            for (l, h) in lines(st) {
                line(ui, a.cut_top(h), l);
            }
            ui.leave(was);
        }
        Tab::Next => {
            for (i, t) in st.songs().queue.here().iter().flat_map(|q| &q.next).enumerate() {
                let r = a.cut_top(ROW);
                ui.part(("next", &t.uri), r, |ui| song(ui, r, t, Some(Ask::Jump(t.uri.clone(), i)), false, false));
            }
        }
        Tab::Search => {
            for (l, h) in lines(st) {
                line(ui, a.cut_top(h), l);
            }
        }
        Tab::Playlists => {
            a = a.inset(RIM, 0.0);
            a.cut_top(RIM);
            let at = st.songs().lists.at(shown(st).len(), sought(st)).filter(|_| st.field == Some(Field::Lists));
            for (l, h) in stock(ui, a.w) {
                let r = a.cut_top(h);
                match l {
                    Stock::Stranger(u) => ui.part("stranger", r, |ui| stranger(ui, r, u)),
                    Stock::Tiles(first, row) => {
                        for (i, (k, r)) in row.iter().zip(r.columns(COLS, GAP)).enumerate() {
                            ui.part(("playlist", &k.uri), r, |ui| tile(ui, r, k, at == Some(first + i)));
                        }
                    }
                    Stock::Album(i, k) => ui.part(("row", &k.uri), r, |ui| card(ui, r, &k, at == Some(i))),
                    Stock::Soon => ui.part("soon", r, |ui| coming(ui, r, st.songs().lists.goes_on())),
                    Stock::Broken(f) => ui.part("broken", r, |ui| broke(ui, r, f)),
                    Stock::Rest => {
                        let label = if st.at_web { tr("See the rest in YouTube Music") } else { tr("See the rest in Spotify") };
                        let w = ui.p.measure(label, 13.0, 600) + 54.0;
                        ui.button(r.center(w, 34.0), Some(g::LINK), label, Kind::Normal, Act::ShowPlayer);
                    }
                    Stock::End(title, text, ways) => notice(ui, rect(r.x, r.y + 12.0, r.w, r.h - 32.0), Sign::Nothing, &title, &text, ways),
                }
            }
        }
    }
}

/// A click plays it, the other button has a menu.
fn song(ui: &mut Ui, r: Rect, t: &Track, ask: Option<Ask>, queue: bool, chosen: bool) {
    let c = ui.c;
    let mut q = r.inset(0.0, 1.5);
    let all = q;
    if queue {
        let b = q.cut_right(40.0).center(34.0, 34.0);
        let s = ui.icon_button(b, g::QUEUE, tr("Add to the queue"), Act::Song(Ask::Enqueue(t.uri.clone())));
        s.detail.clone_from(&t.title);
        s.tip = Some(tr("Add to the queue (Ctrl+Enter)").into());
    }
    if t.explicit {
        explicit(ui, q.cut_right(22.0));
    }
    let going = ui.st.songs().going.as_deref();
    let words = rect(q.x + 60.0, q.y, q.w - 68.0 - if going == Some(&t.uri) { 26.0 } else { 0.0 }, q.h);
    let cut = ui.p.measure(&t.title, 13.5, 600) > words.w || ui.p.measure(&t.artist, 12.0, 400) > words.w;
    if chosen {
        ui.out.ring = Some((all.inset(2.0, 0.0), 10.0));
    }
    let s = ui.spot(q, &label(Hit::Song(t)), 10.0, ask.clone().map_or(Act::None, Act::Song));
    s.alt = menu(Hit::Song(t));
    s.off = going.is_some() || ask.is_none();
    s.tip = cut.then(|| format!("{} – {}", t.title, t.artist));
    if going == Some(&t.uri) {
        s.detail = tr("On its way").into();
        ui.plate("going", q, 10.0, c.accent.alpha(0.14));
        let b = rect(q.right() - 34.0, q.y, 26.0, q.h);
        ui.part("going", b, |ui| ui.p.icon(g::MORE, b, 16.0, c.accent));
    }
    if !ui.p.sees(r) {
        return;
    }
    art(ui, t.cover.as_deref(), rect(q.x + 6.0, q.cy() - 21.0, 42.0, 42.0), g::MUSIC);
    ui.text(&t.title, rect(words.x, q.y + 6.0, words.w, 20.0), 13.5, 600, c.text);
    ui.text(&t.artist, rect(words.x, q.y + 26.0, words.w, 18.0), 12.0, 400, c.dim);
}
/// What plays is a playlist that is not in the library, and could be.
fn stranger(ui: &mut Ui, r: Rect, uri: String) {
    let c = ui.c;
    let mut q = rect(r.x, r.y, r.w, 46.0);
    ui.row_card("stranger", q, 12.0, c.card);
    let label = if ui.st.songs().adding.is_some() { tr("On its way") } else { tr("Add") };
    let w = ui.p.measure(label, 13.0, 600) + 28.0;
    q.cut_right(7.0);
    let text = tr("The playlist that plays is not in this list");
    ui.button(q.cut_right(w).center(w, 32.0), None, label, Kind::Normal, Act::Walk(Walk::Keep(uri))).detail = text.into();
    q.cut_left(14.0);
    q.cut_right(8.0);
    ui.text(text, q, 12.5, 400, c.dim);
}
/// A click plays it. At rest its name has the whole line; while it is pointed at, or has the keyboard, there is a way to
/// its songs and a pin at the end of that line. The pin of one that is in the bar stays. Nothing ever lies on the cover.
fn tile(ui: &mut Ui, r: Rect, k: &Card, on: bool) {
    let (st, c) = (ui.st, ui.c);
    let r = rect(r.x, r.y, r.w, r.w + NAME);
    let (Some(p), title) = (k.list(), called(k)) else { return };
    if on {
        ui.out.ring = Some((r.inset(-4.0, -4.0), outer(CORNER, 4.0)));
    }
    let going = st.songs().going.as_deref();
    let here = going == Some(&p.uri);
    let over = Some(Over::List(p.uri.clone()));
    let (open, pinned) = (st.over == over || st.kept == over, st.cfg.music.pinned(&p.uri));
    let mut row = rect(r.x, r.y + r.w + 3.0, r.w, 24.0);
    let web = st.at_web;
    let (pin, door) = (if web { Rect::default() } else { row.cut_right(DOOR) }, row.cut_right(DOOR));
    let alt = menu(Hit::Card(k));
    // To measure hundreds of names takes time.
    let cut = ui.p.sees(r) && ui.p.measure(title, 12.5, 600) > row.w - 1.0;
    let of = ui.out.spots.len();
    let s = ui.spot(r, title, outer(CORNER, 2.0), Act::Song(Ask::Play { context: p.uri.clone(), from: None }));
    (s.alt, s.over, s.off) = (alt.clone(), over.clone(), going.is_some());
    s.tip = cut.then(|| title.into());
    if here {
        s.detail = tr("On its way").into();
    }
    // Declared even where they cannot be seen, so that the places keep their numbers.
    let s = ui.spot(door, tr("See the songs"), 12.0, Act::Walk(Walk::Open(k.clone())));
    (s.alt, s.over) = (alt.clone(), over.clone());
    s.detail = title.into();
    s.tip = Some(tr("See the songs (Shift+Enter)").into());
    let at = ui.out.spots.len() - 1;
    ui.out.reveals.push(Reveal { of, at, glyph: g::RIGHT, look: Look::Plain });
    if !web {
        let look = pins(ui, pin, &p);
        let s = ui.out.spots.last_mut().unwrap();
        (s.alt, s.over) = (alt, over);
        let at = ui.out.spots.len() - 1;
        ui.out.reveals.push(Reveal { of, at, glyph: g::PIN, look });
    }
    if !ui.p.sees(r) {
        return;
    }
    art(ui, face(k), rect(r.x, r.y, r.w, r.w), g::MUSIC);
    let taken = if open {
        if web {
            DOOR
        } else {
            2.0 * DOOR
        }
    } else {
        pinned as u8 as f32 * DOOR
    };
    let name = rect(r.x + 1.0, r.y + r.w + 5.0, r.w - 1.0 - taken, 20.0);
    let (text, col) = if here { (tr("On its way"), c.accent) } else { (title, c.text) };
    ui.part("name", name, |ui| ui.p.text_fading(text, name, Ui::style(12.5, 600, col, Align::Left), 18.0));
}
/// The place of a button that pins a playlist to the bar or takes it off again, and how its sign looks.
fn pins(ui: &mut Ui, r: Rect, p: &Playlist) -> Look {
    let m = &ui.st.cfg.music;
    let (pinned, room) = (m.pinned(&p.uri), m.room());
    let label = if pinned { tr("Unpin from the bar") } else { tr("Pin to the bar") };
    let able = pinned || room;
    let s = ui.spot(r, label, soft(r.h), if able { Act::PinList(p.clone()) } else { Act::None });
    (s.role, s.off) = (Role::Toggle(pinned), !able);
    s.detail.clone_from(&p.name);
    s.tip = Some(if able { label } else { tr("Three are pinned already. Unpin one first.") }.into());
    match (pinned, able) {
        (true, _) => Look::On,
        (_, true) => Look::Plain,
        _ => Look::Faint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_that_goes_wrong_is_explained() {
        for f in [
            Fault::Offline,
            Fault::SignIn,
            Fault::Client,
            Fault::Premium,
            Fault::Refused,
            Fault::NoDevice,
            Fault::Gone,
            Fault::Busy(3),
            Fault::Quota(None),
            Fault::Quota(Some(9000)),
            Fault::Server,
            Fault::Odd,
        ] {
            let (title, text) = fault(f, false);
            assert!(!title.is_empty() && !text.is_empty() && !text.contains("{}"), "{f:?}");
        }
        assert!(fault(Fault::Quota(Some(9000)), false).1.contains("3 hours"));
    }
}
