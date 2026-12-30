// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Spotify in the settings: whether it is connected, and a guide for connecting it that takes nothing for granted.
//! The steps and where they lead are in `core/music.rs`; here are the words and the pictures.
use super::mail::{number, verdict, At, Button, STEP};
use super::settings::{List, ROW_HIGH, ROW_PAD, ROW_RADIUS};
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::music::{Guide, Link, Step, Trouble, APPS, DASHBOARD, HELP};
use smooth_core::rect;
use smooth_core::spotify::REDIRECT;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    Steps,
    Waiting,
    Trouble(Trouble),
    Done,
}
pub fn stand(st: &State) -> Stand {
    match st.music.link {
        Link::Out => Stand::Steps,
        Link::Waiting => Stand::Waiting,
        Link::Stopped(t) => Stand::Trouble(t),
        Link::On => Stand::Done,
    }
}

/// What is on show. Something wrong in the field is said next to it and moves nothing.
pub fn key(st: &State) -> String {
    match &st.music.guide {
        Some(g) => format!("Music{:?}{:?}", g.step, stand(st)),
        None => format!("Music{}", st.music.link == Link::On),
    }
}

/// How far along the way this is: whether it is connected, the steps, and what comes of them.
pub fn depth(st: &State) -> i32 {
    match (&st.music.guide, stand(st)) {
        (None, _) => 0,
        (Some(g), Stand::Steps) => g.place() as i32,
        (_, Stand::Waiting) => 20,
        _ => 21,
    }
}

/// What the keyboard should be on after a step was taken.
pub fn leads_on(a: &Act) -> bool {
    use Connecting::*;
    matches!(a, Act::Connecting(Start | Next | Page(_) | Copy(_) | Allow | Reopen | Leave))
}

/// The step in words, for those who cannot see it.
pub fn speech(st: &State) -> String {
    let Some(g) = &st.music.guide else { return String::new() };
    match (stand(st), g.trouble) {
        (Stand::Steps, Some(t)) => complaint(t).1.into(),
        (Stand::Steps, None) => {
            let (title, text) = words(g.step);
            format!("{}. {title}. {text}", progress(g))
        }
        (s, _) => {
            let (title, text) = outcome(s);
            format!("{title}. {text}")
        }
    }
}
fn progress(g: &Guide) -> String {
    tr("Step {} of {}").replacen("{}", &g.place().to_string(), 1).replacen("{}", &Step::ALL.len().to_string(), 1)
}

/// What to do, in a line. What else there is to know is in `further`.
fn words(s: Step) -> (&'static str, &'static str) {
    match s {
        Step::About => (tr("Before you start"), tr("You need Spotify Premium. Connecting takes a few minutes, only once.")),
        Step::Dashboard => (tr("Open your Spotify dashboard"), tr("Sign in with your usual Spotify account.")),
        Step::Create => (tr("Create your app"), tr("Choose “Create app” there and copy these values into the form.")),
        Step::ClientId => (tr("Paste the Client ID"), tr("It is on the page of your new app. Never paste the “Client secret”.")),
        Step::Allow => (tr("Allow ButterSmooth"), tr("Agree in your browser, then come back.")),
    }
}
fn further(s: Step) -> Vec<&'static str> {
    match s {
        Step::Dashboard => vec![tr("This is Spotify's page for people who make apps. If Spotify asks, read and accept its terms for developers.")],
        Step::Create => vec![tr("Spotify asks everybody to create an app of their own. It is free."), tr("Any name will do, as long as “Spotify” is not in it. “Website” can stay empty.")],
        Step::ClientId => vec![tr("The Client ID has 32 letters and digits."), tr("ButterSmooth does not need the “Client secret”. Never give that to anybody.")],
        // These two have folds of their own.
        Step::About | Step::Allow => vec![],
    }
}

/// What went wrong, and what to do about it, in a line. The rest is in `why`.
pub fn complaint(t: Trouble) -> (&'static str, &'static str) {
    match t {
        Trouble::NotAnId => ("", tr("A Client ID has 32 characters: digits and the letters a to f.")),
        Trouble::Client => (tr("Spotify does not know this Client ID"), tr("Copy it once more from the page of your app.")),
        Trouble::Denied => (tr("You did not allow ButterSmooth"), tr("Nothing was connected. Try again and agree this time.")),
        Trouble::TimedOut => (tr("No answer from Spotify"), tr("Try again. If the browser showed an error, check your app.")),
        Trouble::NotEnough => (tr("Something is missing"), tr("Try again and agree to the whole list.")),
        Trouble::Expired => (tr("Spotify asks for your permission again"), tr("Allow ButterSmooth again. Spotify asks for this every six months.")),
        Trouble::Offline => (tr("No connection"), tr("Check your internet connection, then try again.")),
        Trouble::Spotify => (tr("Spotify has a problem"), tr("Try again in a moment.")),
        Trouble::Listen => (tr("ButterSmooth cannot hear the answer"), tr("Restart the PC, then try again.")),
        Trouble::NotSaved => (tr("Could not save the key of your account"), tr("Try again, or restart the PC first.")),
    }
}
/// What else there is to know about it, folded away.
fn why(t: Trouble) -> Vec<&'static str> {
    match t {
        Trouble::Client => vec![tr("If you deleted the app, create a new one.")],
        Trouble::TimedOut => vec![tr("Compare the Redirect URI in your app with the one here, character by character, and the Client ID too.")],
        Trouble::NotEnough => vec![tr("Spotify did not allow everything the panel needs.")],
        Trouble::Expired => vec![tr("A connection lasts six months, or until you withdraw it. Your app and its Client ID stay the same.")],
        Trouble::Listen => vec![tr("Windows did not leave ButterSmooth a free port on this PC.")],
        Trouble::NotSaved => vec![tr("Windows Credential Manager refused the key.")],
        _ => vec![],
    }
}

fn outcome(s: Stand) -> (&'static str, &'static str) {
    match s {
        Stand::Trouble(t) => complaint(t),
        Stand::Done => (tr("Spotify is connected"), tr("Play something, then click its cover in the bar.")),
        _ => (tr("Waiting for Spotify"), tr("Agree in your browser, then come back here.")),
    }
}

/// What ButterSmooth asks to be allowed, one line for each of `core::spotify::SCOPES`; the last one covers `SHARED` too.
fn rights() -> [&'static str; 5] {
    [
        tr("Show the song that plays and the next ones"),
        tr("Start a song, skip to the next one, and add songs to the queue"),
        tr("See whether a song is in your Liked Songs"),
        tr("Add a song to your Liked Songs, or remove it"),
        tr("Show your playlists, private and shared ones included"),
    ]
}

pub(super) fn draw(l: &mut List) {
    match l.ui.st.music.guide.clone() {
        Some(g) => guide(l, &g),
        None => {
            start(l);
            super::tube::start(l);
            l.section(tr("Player"));
            super::layouts::choose_player(l);
            only(l);
            lyrics(l);
            super::mixer::settings(l);
        }
    }
}
/// Who may appear in the widget. What cannot be told apart is not guessed at, so that has to be said.
fn only(l: &mut List) {
    let (st, c) = (l.ui.st, l.ui.c);
    let on = st.cfg.music.only;
    l.toggle(tr("Only show YouTube Music and Spotify"), tr("No other video or sound ever appears in the Music widget"), on, |c| c.music.only ^= true);
    if !on || st.cfg.music.tube {
        return;
    }
    l.gap(10.0);
    if st.packaged {
        return l.hint(g::PUZZLE, c.accent, tr("The version from the Store can’t tell YouTube Music from the other pages in your browser, so it doesn’t show it."));
    }
    l.hint(g::PUZZLE, c.accent, tr("YouTube Music needs its extension for this. Without it, ButterSmooth can’t tell the music from the other pages in your browser, so it doesn’t show it."));
    l.gap(10.0);
    l.buttons("only", vec![(Some(g::PUZZLE), tr("Install the extension"), Kind::Normal, Act::Tubing(Tubing::Start))]);
    l.gap(4.0);
}
/// The words of the songs. Whoever switches them on reads who is asked for them.
fn lyrics(l: &mut List) {
    let m = &l.ui.st.cfg.music;
    let (on, bar) = (m.lyrics, m.lyrics_bar);
    l.section(tr("Lyrics"));
    l.toggle(tr("Show the lyrics"), tr("Sends the title, artist, album and length of each song to LRCLIB, an internet service"), on, |c| c.music.lyrics ^= true);
    if on {
        l.toggle(tr("Show the lyrics on the bar"), tr("The line that is being sung, in the Music widget"), bar, |c| c.music.lyrics_bar ^= true);
    }
}

fn start(l: &mut List) {
    let (st, c) = (l.ui.st, l.ui.c);
    let on = st.music.link == Link::On;
    let known = on || !st.cfg.music.spotify.is_empty();
    l.section("Spotify");
    if let Some(r) = l.slot("Spotify", if known { ROW_HIGH } else { 76.0 }) {
        let mut q = r.inset(ROW_PAD, 0.0);
        let mut button = |l: &mut List, label: &str, kind: Kind, act: Connecting| {
            let w = l.ui.p.measure(label, 13.0, 600) + 28.0;
            l.ui.button(q.cut_right(w).center(w, 32.0), None, label, kind, Act::Connecting(act)).detail = "Spotify".into();
            q.cut_right(6.0);
        };
        if known {
            if !on {
                button(l, tr("Connect again"), Kind::Primary, Connecting::Start);
            }
            button(l, tr("Disconnect"), if on { Kind::Normal } else { Kind::Quiet }, Connecting::Disconnect);
        } else {
            button(l, tr("Connect"), Kind::Primary, Connecting::Start);
        }
        l.ui.part("connection", rect(q.x, r.y, q.w, r.h), |ui| {
            let side = if known { 28.0 } else { 36.0 };
            services::draw(ui, Mark::Spotify, q.cut_left(side).center(side, side));
            q.cut_left(14.0);
            let (one, two) = (rect(q.x, r.cy() - 21.0, q.w, 20.0), rect(q.x, r.cy() - 1.0, q.w, 18.0));
            if known {
                ui.text(if on { tr("Connected") } else { tr("Not connected at the moment") }, one, 13.5, 400, c.text);
                ui.p.circle(two.x + 3.5, two.y + 9.0, 3.5, if on { c.good } else { c.warn });
                ui.text(tr("With the app you created at Spotify"), rect(two.x + 13.0, two.y, two.w - 13.0, two.h), 12.0, 400, c.dim);
            } else {
                ui.text(tr("Connect your Spotify account"), one, 14.0, 600, c.text);
                ui.text(tr("To start your playlists and find a song from the bar"), two, 12.0, 400, c.dim);
            }
        });
    }
    l.more("rights", tr("What ButterSmooth can do with your account"), allowed);
    l.more("safe", tr("Security and permissions"), |l| {
        safe(l);
        l.gap(2.0);
        l.buttons("Spotify", vec![(Some(g::LINK), tr("See the apps you have allowed"), Kind::Normal, Act::Connecting(Connecting::Page(APPS)))]);
        l.gap(4.0);
    });
}
fn allowed(l: &mut List) {
    for r in rights() {
        l.fact(Mark::Sign(g::CHECK), r);
    }
}
fn safe(l: &mut List) {
    let kept = if l.ui.st.cfg.music.lyrics {
        tr("ButterSmooth keeps the lyrics it has found on this PC. It writes down nothing else about what you listen to.")
    } else {
        tr("ButterSmooth writes down nothing about what you listen to.")
    };
    for (sign, s) in [
        (g::SHIELD, tr("ButterSmooth never sees your password. The key to your account stays in Windows Credential Manager on this PC, and disconnecting deletes it.")),
        (g::GLOBE, tr("ButterSmooth contacts Spotify only while the music panel is open or the wide Music widget shows the next songs.")),
        (g::EDIT, kept),
        (g::RESTART, tr("Every six months Spotify asks you to allow it again. You can also withdraw it there at any time.")),
    ] {
        l.fact(Mark::Sign(sign), s);
    }
}

fn guide(l: &mut List, g: &Guide) {
    let c = l.ui.c;
    let stand = stand(l.ui.st);
    let mut head = l.a.cut_top(36.0);
    if !l.dry {
        let w = l.ui.p.measure(tr("Back"), 13.0, 600) + 40.0;
        let back = match g.back() {
            Some(s) if stand == Stand::Steps => Connecting::Step(s),
            _ => Connecting::Leave,
        };
        l.ui.button(head.cut_left(w).center(w, 32.0), Some(g::LEFT), tr("Back"), Kind::Quiet, Act::Connecting(back));
        head.cut_left(8.0);
        let far = head.cut_right(110.0);
        l.ui.part("who", head, |ui| {
            services::draw(ui, Mark::Spotify, head.cut_left(24.0).center(22.0, 22.0));
            head.cut_left(10.0);
            ui.text(tr("Connect Spotify"), head, 14.0, 600, c.text);
        });
        if stand == Stand::Steps {
            l.ui.part("progress", far, |ui| ui.right(&progress(g), far.inset(4.0, 0.0), 12.5, 600, c.dim));
        }
    }
    l.gap(10.0);
    if stand != Stand::Steps {
        return result(l, stand);
    }
    let now = g.place();
    for (i, s) in Step::ALL.iter().enumerate().map(|(i, s)| (i + 1, *s)) {
        let title = words(s).0;
        if i == now {
            l.block(STEP, (ROW_PAD, 16.0), c.card, |l| {
                let top = l.a.cut_top(26.0);
                if !l.dry {
                    number(l.ui, top, i, title, At::Now);
                }
                l.gap(8.0);
                l.a.cut_left(38.0);
                let scope = l.ui.unfold(i);
                step(l, g);
                l.ui.leave(scope);
            });
            l.gap(4.0);
            continue;
        }
        let r = l.a.cut_top(44.0);
        if l.dry {
            continue;
        }
        if i < now {
            l.ui.spot(r.inset(0.0, 2.0), title, ROW_RADIUS, Act::Connecting(Connecting::Step(s))).detail = tr("Done").into();
        }
        number(l.ui, r.inset(ROW_PAD, 9.0), i, title, if i < now { At::Done } else { At::Later });
    }
}

fn step(l: &mut List, g: &Guide) {
    let c = l.ui.c;
    let (title, text) = words(g.step);
    let detail = format!("{title}. {text}");
    let go = |label, kind, to| -> Button { (None, label, kind, Act::Connecting(to)) };
    let page = |label, kind, url| -> Button { (Some(g::LINK), label, kind, Act::Connecting(Connecting::Page(url))) };
    l.groups.under.0 = title.into();
    l.lines(text, 13.0, 400, c.dim);
    l.gap(14.0);
    match g.step {
        Step::About => {
            l.buttons(&detail, vec![go(tr("Continue"), Kind::Primary, Connecting::Next)]);
            l.gap(12.0);
            l.aside("rights", tr("What ButterSmooth can do with your account"), allowed);
            l.aside("safe", tr("Security and permissions"), safe);
        }
        Step::Dashboard => {
            let (first, second) = if g.opened { (Kind::Normal, Kind::Primary) } else { (Kind::Primary, Kind::Normal) };
            l.buttons(&detail, vec![page(tr("Open the dashboard"), first, DASHBOARD), go(tr("I am signed in"), second, Connecting::Next), page(tr("Help"), Kind::Quiet, HELP)]);
        }
        Step::Create => {
            // What the form calls them, in English everywhere, and in the order it has them.
            for (name, value) in [("App name", smooth_core::NAME), ("App description", "Music in my taskbar")] {
                copyable(l, name, value, g.copied == Some(value), false, Act::Connecting(Connecting::Copy(value)));
                l.gap(6.0);
            }
            copyable(l, "Redirect URI", REDIRECT, g.copied == Some(REDIRECT), true, Act::Connecting(Connecting::Copy(REDIRECT)));
            l.gap(10.0);
            l.hint(g::ADD, c.accent, tr("Paste it, then click “Add” next to it."));
            l.gap(6.0);
            l.hint(g::CHECK, c.dim, tr("Accept the terms and choose “Save”."));
            l.gap(14.0);
            l.buttons(&detail, vec![go(tr("I have saved it"), Kind::Primary, Connecting::Next), page(tr("Open the dashboard"), Kind::Normal, DASHBOARD)]);
        }
        Step::ClientId => {
            l.entry("Client ID", 380.0, Field::SpotifyId, tr("Paste it here"));
            if let Some(t) = g.trouble {
                l.hint(g::INFO, c.bad, complaint(t).1);
                l.gap(12.0);
            }
            l.buttons(&detail, vec![(None, tr("Continue"), Kind::Primary, Act::Submit(Field::SpotifyId)), page(tr("Open the dashboard"), Kind::Normal, DASHBOARD)]);
        }
        Step::Allow => {
            l.buttons(&detail, vec![(Some(g::LINK), tr("Continue to Spotify"), Kind::Primary, Act::Connecting(Connecting::Allow))]);
        }
    }
    l.facts("step", tr("Learn more"), further(g.step));
}

/// A value and a button that copies it. `main`: the one that has to be right to the letter.
pub(super) fn copyable(l: &mut List, name: &str, value: &'static str, copied: bool, main: bool, act: Act) {
    let c = l.ui.c;
    let r = l.a.cut_top(if main { 66.0 } else { 50.0 });
    if l.dry {
        return;
    }
    l.ui.plate(("value", name), r, CARD, c.well);
    let scope = l.ui.enter(name);
    l.ui.begin("value", r);
    if main {
        l.ui.p.stroke(r, CARD, 1.5, c.accent);
    }
    let mut q = r.inset(12.0, 0.0);
    let label = if copied { tr("Copied") } else { tr("Copy") };
    let w = l.ui.p.measure(tr("Copy"), 13.0, 600).max(l.ui.p.measure(tr("Copied"), 13.0, 600)) + 50.0;
    let b = q.cut_right(w).center(w, 32.0);
    l.ui.button(b, Some(if copied { g::CHECK } else { g::COPY }), label, if main { Kind::Primary } else { Kind::Normal }, act).detail = format!("{name}, {value}");
    q.cut_right(10.0);
    let (top, size) = if main { (12.0, 16.0) } else { (7.0, 13.5) };
    l.ui.text(name, rect(q.x, r.y + top, q.w, 17.0), 12.0, 400, c.dim);
    l.ui.text(value, rect(q.x, r.y + top + 17.0, q.w, size + 6.0), size, 600, c.text);
    l.ui.end();
    l.ui.leave(scope);
}

fn result(l: &mut List, stand: Stand) {
    let c = l.ui.c;
    let (title, text) = outcome(stand);
    let (glyph, colour) = match stand {
        Stand::Done => (g::CHECK, c.good),
        Stand::Trouble(Trouble::Offline) => (g::OFFLINE, c.warn),
        Stand::Trouble(Trouble::Expired) => (g::RESTART, c.warn),
        Stand::Trouble(_) => (g::INFO, c.bad),
        _ => (g::MORE, c.accent),
    };
    let go = |label, kind, to| -> Button { (None, label, kind, Act::Connecting(to)) };
    l.block(STEP, (24.0, 24.0), c.card, |l| {
        let top = l.a.cut_top(48.0);
        if !l.dry {
            verdict(l.ui, top, glyph, colour, title, "");
        }
        l.groups.under.0 = title.into();
        l.gap(16.0);
        l.lines(text, 13.5, 400, c.text);
        l.gap(18.0);
        let all = match stand {
            Stand::Done => vec![go(tr("Done"), Kind::Primary, Connecting::Leave)],
            Stand::Trouble(t) => {
                let to = match t.step() {
                    Step::ClientId => tr("Enter the Client ID again"),
                    _ => tr("Check your app"),
                };
                let mut all = vec![];
                if t.again() {
                    all.push(go(tr("Try again"), Kind::Primary, Connecting::Allow));
                }
                if t.step() != Step::Allow {
                    all.push(go(to, if t.again() { Kind::Normal } else { Kind::Primary }, Connecting::Step(t.step())));
                }
                all
            }
            _ => vec![
                (Some(g::LINK), tr("Open the page again"), Kind::Primary, Act::Connecting(Connecting::Reopen)),
                go(tr("Check your app"), Kind::Normal, Connecting::Step(Step::Create)),
                go(tr("Cancel"), Kind::Quiet, Connecting::Cancel),
            ],
        };
        l.buttons(&format!("{title}. {text}"), all);
        match stand {
            Stand::Trouble(t) => l.facts("why", tr("Learn more"), why(t)),
            Stand::Waiting => l.facts("why", tr("Does the browser show an error?"), vec![tr("Then something in your app is not right. Check its values.")]),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_is_explained() {
        for t in Trouble::ALL {
            let (title, text) = complaint(t);
            assert!(!text.is_empty() && (!title.is_empty() || t == Trouble::NotAnId), "{t:?}");
        }
        for s in Step::ALL {
            assert!(!words(s).0.is_empty() && !words(s).1.is_empty());
        }
        assert_eq!(rights().len(), smooth_core::spotify::SCOPES.len());
    }
    #[test]
    fn the_guide_follows_the_connection() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        st.music.guide = Some(Guide::at(Step::Allow));
        let mut at = |l| {
            st.music.link = l;
            (stand(&st), key(&st))
        };
        let (steps, waiting) = (at(Link::Out), at(Link::Waiting));
        assert_eq!((steps.0, waiting.0), (Stand::Steps, Stand::Waiting));
        assert_ne!(steps.1, waiting.1);
        assert_eq!(at(Link::Stopped(Trouble::Denied)).0, Stand::Trouble(Trouble::Denied));
        assert_eq!(at(Link::On).0, Stand::Done);
        assert!(!speech(&st).is_empty());
    }
}
