// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The panel with the mailboxes: the way to connect one, the inbox of all of them together, and one mail to read.
//! The guide is a list of pieces, from which both the height of the panel and the picture of it come.
use super::mail::{complaint, further, path, stamp, stand, why, words, At, Stand};
use crate::logo::Still;
use crate::post::{password_page, Post};
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::codes::Worth;
use smooth_core::color::{Color, Palette};
use smooth_core::config::Island;
use smooth_core::date::{minutes, Date};
use smooth_core::guide::{self, Ask, Guide, Proof, Provider, Step, Trouble};
use smooth_core::i18n::{capital, colon, long_date, plural, tr};
use smooth_core::kinds::Kind as Sort;
use smooth_core::letter::{host, pretends, Block, Head, Letter};
use smooth_core::mail::{self, Place};
use smooth_core::{inner, rect, Rect};

const W: f32 = 400.0;
const SIDE: f32 = 18.0;
const TOP: f32 = 16.0;
const HEAD: f32 = 42.0;
const UNDER: f32 = 12.0;
/// Inside a card.
const IN: f32 = 18.0;
const LINE: f32 = W - 2.0 * (SIDE + IN);
/// What stands beside the number of a step.
const STEP_IN: f32 = 38.0;
const BUTTON: f32 = 42.0;
const FIELD: f32 = 44.0;
/// Between the tiles, large and small.
const TILES: f32 = 92.0;
const LARGE: f32 = 60.0;
const SMALL: f32 = 40.0;

const DAY: f32 = 34.0;
const ROW: f32 = 60.0;
const NOTE: f32 = 40.0;
const MOST: f32 = 640.0;

// What is on show.

#[derive(Clone, Copy, PartialEq)]
enum Sheet {
    Front,
    Guide,
    Inbox,
    Letter,
}
fn sheet(st: &State) -> Sheet {
    match () {
        _ if st.guide.is_some() => Sheet::Guide,
        _ if st.cfg.mail.accounts.is_empty() => Sheet::Front,
        _ if st.post.reading().is_some() => Sheet::Letter,
        _ => Sheet::Inbox,
    }
}
/// Another page. Something wrong in a field is said next to it and moves nothing: the next letter takes it away again.
pub fn key(st: &State) -> String {
    match (sheet(st), &st.guide) {
        (Sheet::Guide, Some(g)) => format!("guide{:?}{:?}{}", g.step, g.proof, g.by_hand),
        (Sheet::Letter, _) => st.post.open.as_ref().map_or(String::new(), |o| format!("letter{}{}{}", o.user, o.uid, o.junk)),
        (Sheet::Inbox, _) => format!("inbox{:?}{}{}", st.post.kind, st.post.unread, st.post.only.as_deref().unwrap_or("")),
        _ => "front".into(),
    }
}

// The guide, piece by piece.

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    Text,
    Dim,
    Good,
    Warn,
    Bad,
    Accent,
}
impl Ink {
    fn of(self, c: &Palette) -> Color {
        match self {
            Ink::Text => c.text,
            Ink::Dim => c.dim,
            Ink::Good => c.good,
            Ink::Warn => c.warn,
            Ink::Bad => c.bad,
            Ink::Accent => c.accent,
        }
    }
}
enum Piece {
    Gap(f32),
    /// The three tiles.
    Tiles(Option<Mark>, bool),
    /// One of them, with whose mailbox it is, how far, and a small button.
    Who(Mark, bool, String, String, Option<(&'static str, Post)>),
    Title(&'static str),
    /// In the middle, below a title.
    Middle(String),
    Words(String, f32, u16, Ink),
    Hint(char, Ink, String),
    Label(&'static str),
    Input(Field, char, &'static str),
    /// What it says, whether it leads on, and whether it can be used now.
    Press(String, bool, bool, Post),
    Leave(char, &'static str, What),
    /// Names to click on in another program.
    Click(String),
    /// Its number, how it is with that, how long after the others that changes, and whether there is one after it.
    Stop(usize, At, u16, bool, &'static str, Vec<Piece>),
    Boxes,
    Fold(&'static str, &'static str, Vec<&'static str>),
    /// A row that leads somewhere else.
    Way(char, &'static str, &'static str, Post),
}
use Piece::*;

/// The colours of a row of buttons are not all alike: one leads on.
fn button(label: &'static str, on: bool, act: Post) -> Piece {
    Press(label.into(), on, true, act)
}
fn trouble(all: &mut Vec<Piece>, p: Provider, t: Trouble) {
    let (title, text) = complaint(p, t);
    let ink = if t.passes() { Ink::Warn } else { Ink::Bad };
    all.push(Gap(12.0));
    all.push(Hint(g::INFO, ink, if title.is_empty() { text.into() } else { format!("{title}. {text}") }));
}

/// The cards of the page of the guide, from top to bottom. `tight`: without the steps that are done.
fn cards(st: &State, tight: bool) -> Vec<Vec<Piece>> {
    let Some(g) = &st.guide else { return vec![] };
    match g.step {
        Step::Address => vec![address(st, g)],
        Step::AppPassword => {
            let mut all = vec![copying(st, g)];
            // Whoever has a password has got past that.
            if !matches!(stand(st), Stand::Waiting | Stand::Done) && !st.post.taken {
                all.push(vec![two_step(g)]);
            }
            all
        }
        _ => vec![bridge(st, g, tight)],
    }
}
/// As much of it as there is room for, and how high that is.
fn fitting(st: &State, sh: &Shared, room: f32) -> (Vec<Vec<Piece>>, f32) {
    let of = |tight| {
        let all = cards(st, tight);
        let h = all.iter().map(|c| card_height(st, sh, c)).sum::<f32>() + BETWEEN * (all.len() - 1) as f32;
        (all, h)
    };
    Some(of(false)).filter(|x| x.1 <= room + 0.5).unwrap_or_else(|| of(true))
}

fn address(st: &State, g: &Guide) -> Vec<Piece> {
    let user = st.draft(Field::MailUser).trim();
    let (ask, server, stand) = (g.asks(user), g.server(user), stand(st));
    let sign = match ask {
        Ask::Nothing => None,
        _ if mail::microsoft(user, server) => Some(Mark::Sign(g::MAIL)),
        _ if !server.is_empty() => Some(services::of_mail(server)),
        Ask::Server => Some(Mark::Sign(g::MAIL)),
        _ => None,
    };
    let done = stand == Stand::Done;
    let mut v = vec![Gap(10.0), Tiles(sign, done), Gap(14.0), Title(tr("All your mail in one place")), Gap(6.0)];
    v.push(Middle(tr("Enter your address, and ButterSmooth finds out how to connect it.").into()));
    v.extend([Gap(20.0), Input(Field::MailUser, g::MAIL, tr("your.address@example.com"))]);
    if ask == Ask::Server {
        v.extend([Gap(8.0), Input(Field::MailServer, g::GLOBE, tr("IMAP server, such as imap.example.com"))]);
    }
    let password = matches!(ask, Ask::Server | Ask::Password);
    if password {
        v.extend([Gap(8.0), Input(Field::MailPassword, g::LOCK, tr("App password"))]);
    }
    match (stand, g.trouble) {
        (Stand::Trouble(t), None) | (_, Some(t)) => trouble(&mut v, Provider::Other, t),
        _ if done => v.extend([Gap(12.0), Hint(g::CHECK, Ink::Good, tr("Connected. Your mail is on its way…").into())]),
        _ if password => v.extend([Gap(12.0), Hint(g::SHIELD, Ink::Dim, tr("The password stays on this PC, in Windows Credential Manager.").into())]),
        _ if ask == Ask::Microsoft => v.extend([
            Gap(12.0),
            Hint(
                g::INFO,
                Ink::Dim,
                tr("Microsoft no longer lets other programs in with a password, so these mailboxes cannot be connected. Your login codes are still found in the notifications of Windows.").into(),
            ),
        ]),
        _ => {}
    }
    v.push(Gap(16.0));
    v.push(match ask {
        _ if stand == Stand::Waiting => Press(tr("Connecting…").into(), false, false, Post::Go),
        _ if done => Press(tr("Connected").into(), false, false, Post::Go),
        Ask::Microsoft => Leave(g::BELL, tr("Notifications"), What::Settings(Page::Alerts)),
        Ask::Nothing => Press(tr("Continue").into(), false, true, Post::Go),
        Ask::Look if g.looking => Press(tr("Looking for your provider…").into(), false, false, Post::Go),
        Ask::Look => button(tr("Continue"), true, Post::Go),
        Ask::Way(Provider::Gmail) => button(tr("Continue with Google"), true, Post::Go),
        Ask::Way(Provider::Icloud) => button(tr("Continue with Apple"), true, Post::Go),
        Ask::Way(_) => button(tr("Continue with Proton"), true, Post::Go),
        Ask::Password | Ask::Server => button(tr("Connect"), true, Post::Go),
    });
    v
}

/// So long after the first box each thing happens when a password was copied: the boxes fill up from the left, and then the
/// steps are ticked off from the top.
const BOX: u16 = 26;
const TICK: u16 = 430;
const NEXT: u16 = 130;

fn copying(st: &State, g: &Guide) -> Vec<Piece> {
    let user = g.user.clone().unwrap_or_else(|| st.draft(Field::MailUser).trim().into());
    let (stand, google) = (stand(st), g.provider == Provider::Gmail);
    let done = stand == Stand::Done;
    let copied = done || stand == Stand::Waiting || st.post.taken;
    let mark = if google { Mark::Gmail } else { Mark::Icloud };
    let far = match stand {
        Stand::Done => tr("All done"),
        Stand::Waiting => tr("Connecting…"),
        _ if copied => tr("Almost done"),
        _ => tr("Three steps to go"),
    };
    let page = password_page(g.provider, &user).map(Post::Page);
    let again = page.filter(|_| !copied).map(|p| (if g.opened { tr("Reopen") } else { tr("Open") }, p));
    let mut v = vec![Who(mark, done, user, far.into(), again), Gap(18.0)];
    let at = |n: usize| match copied {
        true if n < 3 || done => At::Done,
        true => At::Now,
        // Nobody knows how far somebody has got over there, so nothing is said about it.
        false if n == 1 => At::Now,
        false => At::Later,
    };
    let steps = if google {
        [
            (tr("Sign in with this address"), tr("On the page of Google that just opened.")),
            (tr("Type a name, then “Create”"), tr("ButterSmooth, for example.")),
            (tr("Copy the password, and you are done"), tr("Google shows it only once: 16 letters.")),
        ]
    } else {
        [
            (tr("Sign in to your Apple account"), tr("On the page that just opened.")),
            (tr("Open “App-Specific Passwords” and create one"), tr("You find it under “Sign-In and Security”. ButterSmooth would do for a name.")),
            (tr("Copy the password, and you are done"), tr("Apple shows it only once: 16 letters.")),
        ]
    };
    for (i, (title, text)) in steps.into_iter().enumerate() {
        let n = i + 1;
        // The last one waits for the answer of the server and for nothing else.
        let late = if n < 3 && st.post.taken { TICK + NEXT * i as u16 } else { 0 };
        v.push(Stop(n, at(n), late, n < 3, title, vec![Words(text.into(), 12.5, 400, Ink::Dim)]));
    }
    v.extend([Gap(14.0), Boxes]);
    match (stand, g.trouble) {
        (_, Some(t)) => trouble(&mut v, g.provider, t),
        (Stand::Trouble(t), _) => {
            trouble(&mut v, g.provider, t);
            if t.passes() {
                v.extend([Gap(12.0), button(tr("Try again"), false, Post::Retry)]);
            }
        }
        (Stand::Done, _) => v.extend([Gap(12.0), Hint(g::CHECK, Ink::Good, tr("Connected. Your mail is on its way…").into())]),
        (Stand::Waiting, _) => v.extend([Gap(12.0), Hint(g::SHIELD, Ink::Dim, tr("The password stays on this PC, in Windows Credential Manager.").into())]),
        _ => v.extend([
            Gap(12.0),
            Hint(
                g::SHIELD,
                Ink::Dim,
                tr("ButterSmooth takes the password from the clipboard as soon as you copy it, but only while this page is open. It stays on this PC, in Windows Credential Manager.").into(),
            ),
        ]),
    }
    v
}
fn two_step(g: &Guide) -> Piece {
    match (g.two, g.provider) {
        (true, Provider::Gmail) => Way(g::KEY, tr("Is 2-Step Verification on?"), tr("Then go back to the app passwords"), Post::TwoStep(false)),
        (true, _) => Way(g::KEY, tr("Is two-factor authentication on?"), tr("Then go back to the app passwords"), Post::TwoStep(false)),
        (_, Provider::Gmail) => Way(g::KEY, tr("Google says it isn't available?"), tr("Turn on 2-Step Verification first"), Post::TwoStep(true)),
        _ => Way(g::KEY, tr("Apple does not offer it?"), tr("Turn on two-factor authentication first"), Post::TwoStep(true)),
    }
}

/// Proton: a program on this PC stands between the two of us.
fn bridge(st: &State, g: &Guide, tight: bool) -> Vec<Piece> {
    let user = g.user.clone().unwrap_or_else(|| st.draft(Field::MailUser).trim().into());
    let stand = stand(st);
    let done = stand == Stand::Done;
    let steps = &g.provider.steps()[1..];
    let now = steps.iter().position(|s| *s == g.step).unwrap_or(0);
    let far = match stand {
        Stand::Done => tr("All done").into(),
        Stand::Waiting => tr("Connecting…").into(),
        _ => tr("Step {} of {}").replacen("{}", &(now + 1).to_string(), 1).replacen("{}", &steps.len().to_string(), 1),
    };
    let mut v = vec![Who(Mark::ProtonMail, done, user, far, None), Gap(18.0)];
    for (i, s) in steps.iter().enumerate().skip(if tight && !done { now } else { 0 }) {
        let at = match i {
            _ if done => At::Done,
            _ if i < now => At::Done,
            _ if i == now => At::Now,
            _ => At::Later,
        };
        let within = if i == now && !done { doing(g, stand) } else { vec![] };
        v.push(Stop(i + 1, at, 0, i + 1 < steps.len(), words(*s).0, within));
    }
    if done {
        v.extend([Gap(14.0), Hint(g::CHECK, Ink::Good, tr("Connected. Your mail is on its way…").into())]);
    }
    v
}
fn doing(g: &Guide, stand: Stand) -> Vec<Piece> {
    let p = Provider::Proton;
    let text = || Words(words(g.step).1.into(), 12.5, 400, Ink::Dim);
    let page = |label, on| p.page(g.step).map(|u| button(label, on, Post::Page(u.into())));
    let mut v = vec![];
    match (g.step, stand) {
        (Step::Plan, _) => {
            v.extend([text(), Gap(12.0), button(tr("I have a paid plan"), true, Post::To(Step::Bridge)), Gap(8.0)]);
            v.extend(page(tr("What is Bridge?"), false));
            v.push(Fold("step", tr("Do you have a free account?"), further(g.step)));
        }
        (Step::Bridge, _) => {
            v.extend([text(), Gap(12.0)]);
            v.extend(page(tr("Download Bridge"), !g.opened));
            v.extend([Gap(8.0), button(tr("I am signed in to Bridge"), g.opened, Post::To(Step::SignIn)), Fold("step", tr("Learn more"), further(g.step))]);
        }
        (Step::Certificate, Stand::Check(hash)) => return certificate(g, hash),
        (Step::Certificate, Stand::Trouble(Trouble::ChangedCertificate)) => {
            let (title, text) = complaint(p, Trouble::ChangedCertificate);
            v.extend([Hint(g::SHIELD, Ink::Bad, format!("{title}. {text}")), Gap(12.0), button(tr("Compare again"), true, Post::Recheck)]);
            v.push(Fold("why", tr("Learn more"), why(p, Trouble::ChangedCertificate)));
        }
        (_, Stand::Trouble(t @ (Trouble::BridgeDown | Trouble::Offline | Trouble::Protocol | Trouble::ChangedCertificate))) => {
            let (title, text) = complaint(p, t);
            v.extend([Hint(g::INFO, if t.passes() { Ink::Warn } else { Ink::Bad }, format!("{title}. {text}")), Gap(12.0)]);
            v.push(button(tr("Try again"), true, if t == Trouble::ChangedCertificate { Post::Recheck } else { Post::Retry }));
            v.push(Fold("why", tr("Learn more"), why(p, t)));
        }
        (Step::SignIn, Stand::Waiting) | (Step::Certificate, _) => v.push(Words(tr("This takes a few seconds.").into(), 12.5, 400, Ink::Dim)),
        _ => {
            v.extend([text(), Gap(10.0), Click(path(Step::SignIn).into()), Gap(10.0), Input(Field::MailUser, g::MAIL, tr("Email address"))]);
            v.extend([Gap(8.0), Input(Field::MailPassword, g::LOCK, tr("Password from Bridge")), Gap(10.0), Label(tr("IMAP port")), Gap(4.0), Input(Field::MailPort, g::KEY, "1143")]);
            match (g.trouble, stand) {
                (Some(t), _) | (None, Stand::Trouble(t)) => trouble(&mut v, p, t),
                _ => {}
            }
            v.extend([Gap(14.0), button(tr("Connect"), true, Post::Go)]);
        }
    }
    v
}
fn certificate(g: &Guide, hash: &str) -> Vec<Piece> {
    let line = |s: &str| Words(s.into(), 13.0, 600, Ink::Text);
    let trust = |label| button(label, true, Post::Trust(hash.into()));
    if g.proof == Some(Proof::Same) {
        return vec![Hint(g::CHECK, Ink::Good, tr("It is the same, so this really is Bridge. You can delete the file.").into()), Gap(12.0), trust(tr("Trust it and connect"))];
    }
    if g.proof == Some(Proof::Different) {
        return vec![
            Hint(g::SHIELD, Ink::Bad, tr("Not the same, so no password was sent. If they still differ next time, do not connect.").into()),
            Gap(12.0),
            button(tr("Choose another file"), true, Post::Proof),
            Fold("step", tr("Learn more"), vec![tr("Export the certificate again, from the Bridge that is open now.")]),
        ];
    }
    let mut v = vec![line(tr("1. In Bridge, save its certificate:")), Gap(6.0), Click(path(Step::Certificate).into()), Gap(12.0)];
    if g.by_hand {
        let four: Vec<_> = hash.as_bytes().chunks(4).map(String::from_utf8_lossy).collect();
        let rows: Vec<_> = four.chunks(4).map(|r| r.join(" ")).collect();
        v.extend([line(tr("2. Compare its SHA-256 fingerprint with this one:")), Gap(6.0), Click(rows.join("\n")), Gap(10.0)]);
        v.extend([Hint(g::SHIELD, Ink::Accent, tr("Go on only if every character is the same.").into()), Gap(12.0), trust(tr("They are the same, connect")), Gap(8.0)]);
        v.push(button(tr("Choose the file"), false, Post::Proof));
        v.push(Fold("step", tr("Where is the fingerprint?"), vec![tr("In a terminal, “certutil -dump” followed by the name of the file shows it on the last line marked (sha256).")]));
        return v;
    }
    v.push(line(tr("2. Choose that file (cert.cer or cert.pem) here:")));
    if g.proof == Some(Proof::Unreadable) {
        v.extend([Gap(8.0), Hint(g::INFO, Ink::Bad, tr("This file is not a certificate. Choose cert.cer or cert.pem, not key.pem.").into())]);
    }
    v.extend([Gap(10.0), button(tr("Choose the file"), true, Post::Proof), Gap(8.0), button(tr("Compare it myself"), false, Post::ByHand)]);
    v.push(Fold("step", tr("Learn more"), further(Step::Certificate)));
    v
}

// How high all of that is.

fn tall(sh: &Shared, s: &str, size: f32, weight: u16, w: f32) -> f32 {
    sh.measure(s, size, weight, Some(w)).1.ceil()
}
const HINT: f32 = 26.0;
const FOLD: f32 = 34.0;
fn height(st: &State, sh: &Shared, p: &Piece, w: f32) -> f32 {
    match p {
        Gap(h) => *h,
        Tiles(..) => TILES,
        Who(..) => SMALL,
        Title(s) => tall(sh, s, 19.0, 600, w),
        Middle(s) => tall(sh, s, 13.0, 400, w - 20.0),
        Words(s, size, weight, _) => tall(sh, s, *size, *weight, w),
        Hint(_, _, s) => tall(sh, s, 12.5, 400, w - HINT),
        Label(_) => 17.0,
        Input(..) => FIELD,
        Press(..) | Leave(..) => BUTTON,
        Click(s) => tall(sh, s, 12.5, 600, w - 24.0) + 16.0,
        Stop(_, _, _, more, title, all) => {
            let w = w - STEP_IN;
            let h = 4.0 + tall(sh, title, 13.5, 600, w) + under(all) + all.iter().map(|p| height(st, sh, p, w)).sum::<f32>();
            h.max(26.0) + if *more { 14.0 } else { 0.0 }
        }
        Boxes => 34.0,
        Fold(_, _, all) if all.is_empty() => 0.0,
        Fold(key, _, all) => FOLD + if st.unfolded.contains(key) { all.iter().map(|s| tall(sh, s, 12.5, 400, w - HINT) + 8.0).sum() } else { 0.0 },
        Way(..) => 34.0,
    }
}
/// Between the name of a step and what there is to do. A line about it stands close.
fn under(all: &[Piece]) -> f32 {
    match all.first() {
        None => 0.0,
        Some(Words(_, size, ..)) if *size < 13.0 => 3.0,
        _ => 8.0,
    }
}
/// What is around the pieces of a card.
fn pad(all: &[Piece]) -> f32 {
    if matches!(all, [Way(..)]) {
        13.0
    } else {
        IN
    }
}
fn card_height(st: &State, sh: &Shared, all: &[Piece]) -> f32 {
    all.iter().map(|p| height(st, sh, p, LINE)).sum::<f32>() + 2.0 * pad(all)
}
const BETWEEN: f32 = 10.0;

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    const AROUND: f32 = TOP + HEAD + UNDER + SIDE;
    let most = MOST.min(ctx.h - 24.0);
    let h = match sheet(st) {
        Sheet::Front => 66.0,
        Sheet::Guide => fitting(st, sh, most - AROUND).1,
        Sheet::Letter => MOST,
        Sheet::Inbox => {
            // Where there is something to choose above the list it stays as high as all of it needs, or that would run away from the
            // pointer. And what was just put away keeps its room until it is certain: that is where the way back stands.
            let several = st.several();
            let list = rows_height(if several || st.post.rules.sort || st.post.going.is_some() { st.post.kept() } else { st.post.shown() });
            FILTER + tabs(st, sh, W - 2.0 * SIDE).1 + if list == 0.0 { 200.0 } else { list + 6.0 } + (notes(st, several).len() + st.post.failed.is_some() as usize + offers(st) as usize) as f32 * NOTE
        }
    };
    (W, (AROUND + h).min(most))
}

// Painting it.

/// What a page has more of comes when the rest of it has made way.
const MAKE_ROOM: u16 = 70;

fn wrapped(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
    TextStyle { wrap: true, ..Ui::style(size, weight, color, align) }
}
fn paint(ui: &mut Ui, p: &Piece, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    // Its last line may reach a little below.
    let room = rect(r.x, r.y, r.w, r.h + 1.0);
    match p {
        Gap(_) => {}
        Tiles(sign, done) => {
            let r = rect(r.cx() - LARGE / 2.0, r.y + 16.0, LARGE, LARGE);
            ui.out.fan = Some(crate::fan::Fan { r, sign: *sign, open: true, done: *done });
        }
        Who(mark, done, name, far, again) => {
            let mut q = r;
            ui.out.fan = Some(crate::fan::Fan { r: q.cut_left(SMALL), sign: Some(*mark), open: false, done: *done });
            q.cut_left(14.0);
            if let Some((label, act)) = again {
                let w = ui.p.measure(label, 12.5, 600) + 26.0;
                let b = q.cut_right(w).center(w, 30.0);
                q.cut_right(10.0);
                ui.plate("again", b, soft(30.0), c.track);
                ui.part(("again", label), b, |ui| ui.center(label, b, 12.5, 600, c.text));
                ui.spot(b, label, soft(30.0), Act::Post(act.clone()));
            }
            ui.part("who", rect(q.x, q.y, q.w, 21.0), |ui| ui.text(name, rect(q.x, q.y, q.w, 21.0), 14.5, 600, c.text));
            let sub = rect(q.x, q.y + 21.0, q.w, 18.0);
            ui.part("far", sub, |ui| ui.text(far, sub, 12.5, 400, if *done { c.good } else { c.dim }));
        }
        Title(s) => ui.part("title", r, |ui| ui.p.text(s, room, wrapped(19.0, 600, c.text, Align::Center))),
        Middle(s) => ui.part("sub", r, |ui| ui.p.text(s, room.inset(10.0, 0.0), wrapped(13.0, 400, c.dim, Align::Center))),
        Words(s, size, weight, ink) => ui.part(("words", s), r, |ui| ui.p.text(s, room, wrapped(*size, *weight, ink.of(&c), Align::Left))),
        Hint(glyph, ink, s) => ui.arriving(MAKE_ROOM, |ui| {
            ui.part("hint", r, |ui| {
                ui.p.icon(*glyph, rect(r.x, r.y, 16.0, 17.0), 14.0, ink.of(&c));
                let col = if matches!(ink, Ink::Good | Ink::Bad) { ink.of(&c) } else { c.dim };
                ui.p.text(s, rect(r.x + HINT, r.y, r.w - HINT, room.h), wrapped(12.5, 400, col, Align::Left));
            })
        }),
        Label(s) => ui.part(("label", s), r, |ui| ui.text(s, r, 12.5, 600, c.dim)),
        Input(f, glyph, hint) => {
            // The address goes up first. Two fields that cross could not be read.
            let wait = if *f == Field::MailUser { 0 } else { MAKE_ROOM };
            ui.arriving(wait, |ui| {
                ui.field(r, *f, hint, Some(*glyph), 14.0);
            });
            if stand(st) == Stand::Waiting {
                ui.out.spots.last_mut().unwrap().off = true;
            }
        }
        Press(label, on, can, act) => {
            let col = if *on { c.primary } else { c.track };
            ui.plate(("go", act_name(act)), r, CARD, col);
            let ink = match (on, can) {
                (true, _) => c.on_primary,
                (_, true) => c.text,
                _ => c.dim,
            };
            ui.part(("go", act_name(act)), r, |ui| ui.center(label, r.inset(10.0, 0.0), 13.5, 600, ink));
            ui.spot(r, label, CARD, Act::Post(act.clone())).off = !can;
        }
        Leave(glyph, label, to) => {
            ui.button(r, Some(*glyph), label, Kind::Normal, Act::Open(to.clone()));
        }
        Click(s) => {
            ui.plate(("click", s), r, inner(CARD, 4.0), c.well);
            ui.part(("click", s), r, |ui| ui.p.text(s, room.inset(12.0, 8.0), wrapped(12.5, 600, c.text, Align::Left)));
        }
        Stop(n, at, late, more, title, all) => step(ui, r, *n, *at, *late, *more, title, all),
        Boxes => boxes(ui, r),
        Fold(_, _, all) if all.is_empty() => {}
        Fold(key, title, all) => {
            let open = st.unfolded.contains(key);
            let mut a = r;
            let head = a.cut_top(FOLD);
            let s = ui.spot(rect(head.x - 8.0, head.y + 5.0, head.w + 16.0, head.h - 6.0), title, 9.0, Act::Unfold(key));
            (s.role, s.help) = (Role::Fold(open), all.join(" "));
            let line = rect(head.x, head.y + 4.0, head.w, head.h - 4.0);
            let sign = rect(line.right() - 14.0, line.y, 14.0, line.h);
            ui.part(("chevron", key), sign, |ui| ui.p.icon(if open { g::UP } else { g::DOWN }, sign, 10.0, c.dim));
            ui.part(("fold", key), rect(line.x, line.y, line.w - 20.0, line.h), |ui| ui.text(title, line, 12.5, 400, c.dim));
            if open {
                let scope = ui.unfold(key);
                for s in all {
                    let h = tall(ui.p.shared(), s, 12.5, 400, a.w - HINT);
                    let q = a.cut_top(h + 8.0);
                    ui.part(("fact", s), q, |ui| {
                        ui.p.icon(g::INFO, rect(q.x, q.y + 4.0, 16.0, 17.0), 13.0, c.dim);
                        ui.p.text(s, rect(q.x + HINT, q.y + 4.0, q.w - HINT, h + 1.0), wrapped(12.5, 400, c.dim, Align::Left));
                    });
                }
                ui.leave(scope);
            }
        }
        Way(glyph, title, sub, act) => {
            ui.spot(r.inset(-IN, -13.0), title, CARD, Act::Post(act.clone())).detail = sub.to_string();
            ui.part(("way", title), r, |ui| {
                let mut q = r;
                ui.p.icon(*glyph, q.cut_left(26.0), 16.0, c.dim);
                q.cut_left(12.0);
                ui.p.icon(g::RIGHT, q.cut_right(12.0), 10.0, c.faint);
                ui.text(title, rect(q.x, q.y - 1.0, q.w - 8.0, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(q.x, q.y + 17.0, q.w - 8.0, 17.0), 12.5, 400, c.dim);
            });
        }
    }
}
/// A button of another page that leads on is the same button.
fn act_name(p: &Post) -> &'static str {
    match p {
        Post::Go | Post::To(_) | Post::Trust(_) | Post::Recheck | Post::Retry => "on",
        Post::Page(_) => "page",
        _ => "more",
    }
}

/// The number, the line to the next one, and what there is to do.
#[allow(clippy::too_many_arguments)]
fn step(ui: &mut Ui, r: Rect, n: usize, at: At, late: u16, more: bool, title: &str, all: &[Piece]) {
    let c = ui.c;
    let dot = rect(r.x, r.y, 26.0, 26.0);
    let (ground, ink) = match at {
        At::Done => (c.good, c.solid),
        At::Now => (c.accent, c.on_accent),
        At::Later => (c.track, c.dim),
    };
    ui.after(late, |ui| {
        ui.plate(("dot", n), dot, 13.0, ground);
        ui.part(("number", n), dot, |ui| if at == At::Done { ui.p.icon(g::CHECK, dot, 12.0, ink) } else { ui.center(&n.to_string(), dot, 13.0, 600, ink) });
        if more {
            let line = rect(dot.cx() - 1.0, dot.bottom() + 3.0, 2.0, (r.h - dot.h - 6.0).max(0.0));
            ui.plate(("line", n), line, 1.0, if at == At::Done { c.good } else { c.track });
        }
    });
    let mut a = rect(r.x + STEP_IN, r.y + 4.0, r.w - STEP_IN, r.h - 4.0);
    let h = tall(ui.p.shared(), title, 13.5, 600, a.w);
    let head = a.cut_top(h);
    ui.part(("step", n), head, |ui| {
        ui.p.text(title, rect(head.x, head.y, head.w, h + 1.0), wrapped(13.5, 600, if at == At::Later && !all.is_empty() || at != At::Later { c.text } else { c.dim }, Align::Left))
    });
    a.cut_top(under(all));
    let scope = ui.unfold(("in", n));
    pieces(ui, a, all);
    ui.leave(scope);
}
/// Sixteen letters in four groups. They are never shown: a full box has a dot.
fn boxes(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let f = Field::MailPassword;
    let on = st.field == Some(f);
    let full = guide::letters(st.draft(f)).chars().count().min(guide::LETTERS);
    const GAP: f32 = 4.0;
    const WIDE: f32 = 14.0;
    let w = (r.w - 12.0 * GAP - 3.0 * WIDE) / 16.0;
    let mut x = r.x;
    for i in 0..guide::LETTERS {
        let b = rect(x, r.y, w, r.h);
        x += w + if i % 4 == 3 { WIDE } else { GAP };
        let late = if st.post.taken { BOX * i as u16 } else { 0 };
        let here = on && i == full;
        ui.after(late, |ui| {
            ui.plate(("box", i), b, 5.0, if i < full || here { c.raised } else { c.well });
            ui.part(("letter", i), b, |ui| {
                if i < full {
                    ui.p.circle(b.cx(), b.cy(), 3.2, c.text);
                }
            });
        });
        if here {
            ui.out.caret = Some(rect(b.cx() - 0.8, b.cy() - 8.0, 1.6, 16.0));
        }
    }
    let s = ui.spot(r.inset(-4.0, -4.0), tr("App password"), 9.0, Act::Field(f));
    (s.role, s.glow, s.off) = (Role::Field, None, matches!(stand(st), Stand::Waiting | Stand::Done));
}
fn pieces(ui: &mut Ui, mut a: Rect, all: &[Piece]) {
    for p in all {
        let h = height(ui.st, ui.p.shared(), p, a.w);
        let r = a.cut_top(h);
        paint(ui, p, r);
    }
}

/// The way back, what this is, and a line about it. `own`: the colour of the mailbox that line is about.
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str, back: &str, own: Option<u8>) -> Rect {
    let c = ui.c;
    let mut r = a.cut_top(HEAD);
    a.cut_top(UNDER);
    // At its own widget the first page came from nowhere, so nothing leads back.
    if !(ui.st.mail_apart() && matches!(sheet(ui.st), Sheet::Front | Sheet::Inbox)) {
        let b = r.cut_left(34.0);
        ui.back(b, back, Act::Post(Post::Back));
    } else {
        r.cut_left(4.0);
    }
    let words = r;
    let t = if sub.is_empty() { words } else { rect(words.x, words.y + 1.0, words.w - 80.0, 22.0) };
    ui.part("head", rect(t.x, t.y, t.w.min(240.0), t.h), |ui| ui.text(title, t, TITLE, 600, c.text));
    if !sub.is_empty() {
        let s = rect(words.x, words.y + 23.0, words.w - 100.0, 17.0);
        ui.part("under", s, |ui| {
            let mut q = s;
            if let Some(n) = own {
                stamp(ui, n, q.x + 4.0, q.cy() + 0.5);
                q.cut_left(14.0);
            }
            ui.text(sub, q, 12.0, 400, c.dim);
        });
    }
    r
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let sheet = sheet(st);
    ui.out.place.0 = match sheet {
        Sheet::Front | Sheet::Inbox => 1,
        Sheet::Letter => 2,
        Sheet::Guide => 2 + st.guide.as_ref().map_or(0, |g| g.place().0 as i32),
    };
    let all = ui.p.area();
    let mut a = rect(all.x + SIDE, all.y + TOP, all.w - 2.0 * SIDE, all.h - TOP - SIDE);
    match sheet {
        Sheet::Front => {
            head(ui, &mut a, tr("Mail"), "", tr("Back"), None);
            let r = a.cut_top(66.0);
            ui.card(r);
            ui.spot(r, tr("Connect a mailbox"), CARD, Act::Post(Post::Begin)).detail = "Gmail, iCloud, Yahoo, Orange, Free…".into();
            ui.part("connect", r, |ui| {
                let mut q = r.inset(16.0, 0.0);
                let tile = q.cut_left(36.0).center(36.0, 36.0);
                ui.p.fill(tile, soft(36.0), c.track);
                ui.p.icon(g::ADD, tile, 14.0, c.text);
                q.cut_left(14.0);
                ui.p.icon(g::RIGHT, q.cut_right(12.0), 10.0, c.faint);
                ui.text(tr("Connect a mailbox"), rect(q.x, q.cy() - 19.0, q.w, 20.0), 14.0, 600, c.text);
                ui.text("Gmail, iCloud, Yahoo, Orange, Free…", rect(q.x, q.cy() + 1.0, q.w, 18.0), 12.5, 400, c.dim);
            });
        }
        Sheet::Guide => {
            head(ui, &mut a, tr("Connect a mailbox"), "", tr("Back"), None);
            for all in fitting(st, ui.p.shared(), a.h).0 {
                let r = a.cut_top(card_height(st, ui.p.shared(), &all));
                a.cut_top(BETWEEN);
                ui.card(r);
                pieces(ui, r.inset(IN, pad(&all)), &all);
            }
        }
        Sheet::Inbox => inbox(ui, a),
        Sheet::Letter => letter(ui, a),
    }
}

// The inbox.

const FILTER: f32 = 44.0;

/// What is wrong with a mailbox, for the line above the list.
fn notes(st: &State, all: bool) -> Vec<(&str, Trouble)> {
    let of = |a: &smooth_core::config::Mailbox| Some(super::mail::trouble(st.mail.get(&a.user)?));
    st.cfg.mail.accounts.iter().filter(|a| all || st.post.here(&a.user)).filter_map(|a| Some((a.user.as_str(), of(a)??))).take(3).collect()
}
fn colour_of(st: &State, user: &str) -> u8 {
    st.cfg.mail.accounts.iter().find(|a| a.user == user).map_or(1, |a| a.colour)
}
/// What did not work, in words. If one mailbox of several has said nothing, it is named.
pub fn failure(st: &State, e: &'static str) -> String {
    match st.post.silent.iter().next() {
        Some(user) if e == crate::post::SILENT && st.several() && st.post.silent.len() == 1 => tr("{} does not answer: its last mails may be missing").replace("{}", &st.box_name(user)),
        _ => tr(e).into(),
    }
}

/// One of the mailboxes above the list, or all of them.
struct Tab {
    user: Option<String>,
    name: String,
    colour: u8,
    count: usize,
    /// It is out of reach, or needs somebody.
    trouble: Option<bool>,
    r: Rect,
    /// So wide is its name.
    w: f32,
}
const TAB: f32 = 30.0;
const BESIDE: f32 = 7.0;
/// The mailboxes, if there are several, and how much room they take. Names give way before a second line begins, but only
/// until they can no longer be read.
fn tabs(st: &State, sh: &Shared, room: f32) -> (Vec<Tab>, f32) {
    if !st.several() {
        return (vec![], 0.0);
    }
    let wide = |s: &str| sh.measure(s, 12.0, 600, None).0.ceil();
    let tab = |user: Option<String>, name: String, colour| {
        let trouble = user.as_ref().and_then(|u| super::mail::trouble(st.mail.get(u)?)).map(|t| t.passes());
        let silent = user.as_ref().is_some_and(|u| st.post.silent.contains(u)).then_some(true);
        let count = user.as_ref().map_or(0, |u| st.post.new_in(u));
        Tab { w: wide(&name), trouble: trouble.or(silent), user, name, colour, count, r: Rect::default() }
    };
    let names = smooth_core::boxes::names(&st.cfg.mail.accounts);
    let boxes = st.cfg.mail.accounts.iter().zip(names).filter(|(a, _)| a.enabled).map(|(a, n)| tab(Some(a.user.clone()), n, a.colour));
    let mut all: Vec<Tab> = std::iter::once(tab(None, tr("All boxes").into(), 0)).chain(boxes).collect();
    let around = |t: &Tab| 2.0 * BESIDE + if t.user.is_some() { 13.0 } else { 0.0 } + if t.count > 0 { wide(&count_of(t.count)) + 6.0 } else { 0.0 };
    let total = |most: f32| all.iter().map(|t| t.w.min(most) + around(t)).sum::<f32>();
    let most = (0..=22).map(|n| 118.0 - 3.0 * n as f32).find(|m| total(*m) <= room).unwrap_or(118.0);
    let (mut x, mut y) = (0.0, 0.0);
    for t in &mut all {
        t.w = t.w.min(most);
        let w = t.w + around(t);
        if x > 0.0 && x + w > room {
            (x, y) = (0.0, y + TAB + 2.0);
        }
        t.r = rect(x, y, w, TAB);
        x += w;
    }
    (all, y + TAB + 6.0)
}
fn mailboxes(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let (all, h) = tabs(st, ui.p.shared(), a.w);
    if all.is_empty() {
        return;
    }
    let home = a.cut_top(h);
    let scope = ui.enter("mailboxes");
    if let Some(t) = all.iter().find(|t| t.user == st.post.only) {
        ui.light("chosen", home, t.r.offset(home.x, home.y), soft(TAB), c.track);
    }
    for t in &all {
        let (r, on) = (t.r.offset(home.x, home.y), t.user == st.post.only);
        let waits = t.user.as_ref().is_some_and(|u| st.post.waits_for(u));
        ui.part(("mailbox", &t.user), r, |ui| {
            let mut q = r.inset(BESIDE, 0.0);
            if t.user.is_some() {
                // What is wrong with it takes the place of its colour, so that nothing beside it has to move.
                match t.trouble {
                    _ if waits => {}
                    Some(passes) => ui.p.icon(if passes { g::OFFLINE } else { g::INFO }, rect(q.x - 3.0, q.y, 12.0, q.h), 12.0, if passes { c.warn } else { c.bad }),
                    None => stamp(ui, t.colour, q.x + 4.0, q.cy() + 0.5),
                }
                q.cut_left(13.0);
            }
            ui.text(&t.name, q.cut_left(t.w + 0.5), 12.0, 600, if on { c.text } else { c.dim });
            if t.count > 0 {
                q.cut_left(6.0);
                let n = count_of(t.count);
                let w = ui.p.measure(&n, 12.0, 600).ceil();
                ui.text(&n, q.cut_left(w + 0.5), 12.0, 600, if on { c.text } else { c.dim });
            }
        });
        if waits {
            ui.whirl(("mailbox", &t.user), rect(r.x + BESIDE, r.y, 8.0, r.h), 10.0, c.dim, true);
        }
        let mut said = vec![];
        if t.count > 0 {
            said.push(plural(t.count as u64, "unread mail", "unread mails"));
        }
        if let Some(u) = &t.user {
            said.push(u.clone());
            said.extend(st.mail.get(u).and_then(super::mail::trouble).map(|t| complaint(Provider::Other, t).0.to_string()));
            said.extend(waits.then(|| tr("Checking for new mail…").to_string()));
        }
        let s = ui.spot(r, &t.name, soft(TAB), Act::Post(Post::Only(t.user.clone())));
        (s.role, s.tip, s.detail) = (Role::Radio(on), t.user.clone(), said.join(", "));
    }
    ui.leave(scope);
}
/// By the clock that is on show, which is that of the made-up day in a picture.
fn utc(st: &State) -> i64 {
    let now = smooth_platform::util::now();
    st.now - (local(now) - now)
}
fn local(utc: i64) -> i64 {
    smooth_platform::util::to_local(utc)
}
fn day_name(st: &State, d: Date) -> String {
    match st.today().days() - d.days() {
        0 => tr("Today").into(),
        1 => tr("Yesterday").into(),
        _ => capital(&long_date(d)),
    }
}
/// The rows by day.
fn days<'a>(rows: Vec<(&'a str, &'a Head)>) -> Vec<(Date, Vec<(&'a str, &'a Head)>)> {
    let mut v: Vec<(Date, Vec<_>)> = vec![];
    for (user, h) in rows {
        let d = Date::of(local(h.at));
        match v.last_mut().filter(|x| x.0 == d) {
            Some(x) => x.1.push((user, h)),
            None => v.push((d, vec![(user, h)])),
        }
    }
    v
}
fn rows_height(rows: Vec<(&str, &Head)>) -> f32 {
    days(rows).iter().map(|d| DAY + d.1.len() as f32 * ROW).sum()
}
/// The colour of somebody, calm enough to stand beside many others.
fn own(c: &Palette, h: &Head) -> (Color, Color) {
    // So that two of them are alike or clearly different: this dark, all between blue and pink look the same.
    const HUES: [f32; 9] = [4.0, 28.0, 48.0, 95.0, 150.0, 185.0, 212.0, 265.0, 325.0];
    let hue = HUES[h.hue() as usize % HUES.len()];
    // It is theirs in every theme, but lies in the ground and the ink of that theme. (typed)
    let own = Color::from_hsl(hue, 0.55, 0.5); // typed
    (c.solid.mix(own, if c.dark { 0.38 } else { 0.18 }), c.text.mix(own, if c.dark { 0.22 } else { 0.45 }))
}
pub fn face(ui: &Ui, h: &Head, r: Rect) {
    let (ground, ink) = own(&ui.c, h);
    ui.p.fill(r, r.h / 2.0, ground);
    ui.center(&h.initial(), r, r.h * 0.42, 600, ink);
}
pub(super) fn subject(h: &Head) -> &str {
    if h.subject.is_empty() {
        tr("No subject")
    } else {
        &h.subject
    }
}

/// Since when the list is as it is, if there is one.
fn as_of(st: &State) -> Option<String> {
    let all = st.cfg.mail.accounts.iter().filter(|a| a.enabled && st.post.here(&a.user));
    let (there, gone): (Vec<_>, Vec<_>) = all.partition(|a| matches!(st.mail.get(&a.user), Some(smooth_platform::mail::Status::Connected)));
    if !there.is_empty() && !gone.is_empty() {
        let n = there.len() + gone.len();
        return Some(tr("mailboxes up to date: {} of {}").replacen("{}", &there.len().to_string(), 1).replacen("{}", &n.to_string(), 1));
    }
    // The one that was asked the longest ago counts for all.
    let at = there.iter().chain(&gone).filter_map(|a| st.post.boxes.get(&a.user)?.at).min()?;
    let (at, day) = (local(at), Date::of(local(at)));
    Some(if day == st.today() { tr("up to date at {}").replace("{}", &st.clock(minutes(at))) } else { tr("up to date on {}").replace("{}", &long_date(day)) })
}
fn unread(st: &State) -> usize {
    st.post.new_of(st.post.kind)
}
/// How it is with the mail: the line below the title.
pub fn standing(st: &State) -> String {
    let new = unread(st);
    match () {
        _ if !st.post.known() && notes(st, false).is_empty() => tr("Connecting…").into(),
        _ if st.post.since.is_some() => tr("Checking for new mail…").into(),
        _ if !st.post.known() => String::new(),
        _ if st.post.kind == Sort::Junk => tr("Links and pictures stay off in here").into(),
        _ => {
            let first = if new == 0 { tr("All read").to_string() } else { plural(new as u64, "unread mail", "unread mails") };
            [Some(first), as_of(st)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
        }
    }
}
/// Whoever has a mailbox is asked once whether the mail is to be on the bar, too. Nothing is put there by itself.
fn offers(st: &State) -> bool {
    st.post.known() && !st.cfg.mail.offered && !st.anywhere(Island::Mail)
}
fn offer(ui: &mut Ui, a: &mut Rect) {
    let r = a.cut_top(NOTE);
    ask_once(ui, rect(r.x, r.y, r.w, NOTE - 8.0), g::MAIL, tr("Your mail on the bar, too?"), [true, false].map(|yes| Act::Post(Post::OnBar(yes))));
}
/// One line that offers to put a widget on the bar, and goes with either answer.
pub(super) fn ask_once(ui: &mut Ui, line: Rect, glyph: char, words: &str, [add, leave]: [Act; 2]) {
    let c = ui.c;
    ui.plate("offer", line, soft(32.0), c.card);
    let mut q = line.inset(12.0, 0.0);
    let no = rect(line.right() - 32.0, line.y, 32.0, 32.0);
    let w = ui.p.measure(tr("Add"), 12.5, 600).ceil() + 16.0;
    let yes = rect(no.x - w, line.y, w, 32.0);
    q.w = yes.x - q.x - 6.0;
    ui.part("offer", rect(q.x, q.y, yes.right() - q.x, q.h), |ui| {
        ui.p.icon(glyph, rect(q.x, q.y, 14.0, q.h), 13.0, c.dim);
        q.cut_left(22.0);
        ui.text(words, q, 12.5, 400, c.text);
        ui.center(tr("Add"), yes, 12.5, 600, c.accent);
    });
    ui.spot(yes, tr("Add"), soft(32.0), add).detail = words.into();
    ui.icon_button(no, g::CLOSE, tr("No, thanks"), leave);
}

fn inbox(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let new = unread(st);
    let r = head(ui, &mut a, tr("Mail"), &standing(st), tr("Back"), None);
    // With one mailbox that is said in words below, if there is room for it.
    let more = st.several() || st.post.rules.sort;
    let again = rect(r.right() - if more { 94.0 } else { 60.0 }, r.cy() - 16.0, 32.0, 32.0);
    if more {
        ui.icon_button(rect(r.right() - 60.0, r.cy() - 16.0, 32.0, 32.0), g::ADD, tr("Another mailbox"), Act::Post(Post::Begin));
    }
    ui.whirl("again", again, 14.0, c.dim, st.post.since.is_some());
    let s = ui.spot(again, tr("Refresh"), soft(32.0), Act::Post(Post::Refresh));
    (s.tip, s.detail) = (Some(format!("{} (F5)", tr("Refresh"))), standing(st));
    ui.icon_button(rect(r.right() - 26.0, r.cy() - 16.0, 32.0, 32.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Mail)));

    let mut row = a.cut_top(FILTER);
    row.h = 32.0;
    if st.post.rules.sort {
        sorts(ui, row);
    } else {
        filter(ui, row, new);
    }
    mailboxes(ui, &mut a);
    if st.post.going.is_some() {
        let r = a.cut_bottom(NOTE);
        undo(ui, rect(r.x, r.bottom() - 32.0, r.w, 32.0));
    }
    if offers(st) {
        offer(ui, &mut a);
    }
    inbox_list(ui, a);
}
/// What there is to choose from where nothing is sorted.
fn filter(ui: &mut Ui, mut row: Rect, new: usize) {
    let (st, c) = (ui.st, ui.c);
    let unread = if new > 0 { format!("{}  {new}", tr("Unread")) } else { tr("Unread").to_string() };
    let w = [tr("All"), unread.as_str()].map(|s| ui.p.measure(s, 12.5, 600) + 28.0);
    let cells = [row.cut_left(w[0]), row.cut_left(w[1])];
    let home = rect(cells[0].x, cells[0].y, w[0] + w[1], 32.0);
    ui.light("filter", home, cells[st.post.unread as usize], soft(32.0), c.track);
    for (i, (label, cell)) in [tr("All"), unread.as_str()].into_iter().zip(cells).enumerate() {
        let on = st.post.unread as usize == i;
        ui.part(("filter", i), cell, |ui| ui.center(label, cell, 12.5, 600, if on { c.text } else { c.dim }));
        ui.spot(cell, label, soft(32.0), Act::Post(Post::Unread(i == 1))).role = Role::Radio(on);
    }
    if !st.several() {
        another(ui, row);
    }
}

/// The sign of a sort of mails.
fn sign_of(k: Sort) -> char {
    match k {
        Sort::Main => g::PERSON,
        Sort::Promotions => sign::TAG,
        Sort::Social => sign::PEOPLE,
        Sort::Updates => g::BELL,
        Sort::Junk => sign::JUNK,
    }
}
/// One of the sorts above the list. Only the chosen one says its name, the others have a sign, and a number if there is something new.
struct Chip {
    kind: Sort,
    r: Rect,
    /// So wide is its name.
    name: f32,
    count: String,
}
const CHIP: f32 = 9.0;
const SIGN: f32 = 15.0;
fn chips(st: &State, sh: &Shared, row: Rect) -> Vec<Chip> {
    let wide = |s: &str| sh.measure(s, 12.5, 600, None).0.ceil();
    let mut all: Vec<Chip> = st.post.kinds().into_iter().map(|kind| Chip { kind, r: Rect::default(), name: 0.0, count: count_of(st.post.new_of(kind)) }).collect();
    let around = |t: &Chip| 2.0 * CHIP + SIGN + if t.count.is_empty() { 0.0 } else { wide(&t.count) + 5.0 };
    // The name of the chosen one gives way before anything lies on another.
    let left = row.w - all.iter().map(around).sum::<f32>() - 7.0;
    let mut x = row.x;
    for t in &mut all {
        let mut w = around(t);
        if t.kind == st.post.kind {
            t.name = wide(tr(t.kind.name())).min(left.max(24.0));
            w += t.name + 7.0;
        }
        t.r = rect(x, row.y, w, row.h);
        x += w;
    }
    all
}
fn count_of(n: usize) -> String {
    match n {
        0 => String::new(),
        1..=99 => n.to_string(),
        _ => "99+".into(),
    }
}
/// The sorts, and at the end of the row whether only those are wanted that nobody has read.
fn sorts(ui: &mut Ui, mut row: Rect) {
    let (st, c) = (ui.st, ui.c);
    let only = row.cut_right(32.0);
    row.cut_right(6.0);
    let all = chips(st, ui.p.shared(), row);
    let scope = ui.enter("sorts");
    if let Some(t) = all.iter().find(|t| t.kind == st.post.kind) {
        ui.light("sort", row, t.r, soft(32.0), c.track);
    }
    for t in &all {
        let (on, name) = (t.kind == st.post.kind, tr(t.kind.name()));
        let ink = if on { c.text } else { c.dim };
        let mut q = t.r.inset(CHIP, 0.0);
        let s = q.cut_left(SIGN);
        ui.part(("sign", t.kind), s, |ui| ui.p.icon(sign_of(t.kind), s, 14.0, ink));
        if on {
            q.cut_left(7.0);
            let r = q.cut_left(t.name + 0.5);
            ui.part(("name", t.kind), r, |ui| ui.text(name, r, 12.5, 600, ink));
        }
        if !t.count.is_empty() {
            q.cut_left(5.0);
            ui.part(("new", t.kind), q, |ui| ui.text(&t.count, rect(q.x, q.y, q.w + 1.0, q.h), 12.5, 600, ink));
        }
        let new = st.post.new_of(t.kind);
        let s = ui.spot(t.r, name, soft(32.0), Act::Post(Post::Kind(t.kind)));
        s.role = Role::Radio(on);
        s.tip = (!on).then(|| name.into());
        s.detail = if new > 0 { plural(new as u64, "unread mail", "unread mails") } else { String::new() };
    }
    ui.leave(scope);
    if st.post.kind != Sort::Junk {
        let on = st.post.unread;
        ui.plate("only-new", only, soft(32.0), if on { c.track } else { c.track.alpha(0.0) });
        ui.part("only-new", only, |ui| ui.p.icon(sign::FILTER, only, 14.0, if on { c.accent } else { c.dim }));
        let s = ui.spot(only, tr("Unread only"), soft(32.0), Act::Post(Post::Unread(!on)));
        (s.role, s.tip) = (Role::Toggle(on), Some(tr("Unread only").into()));
    }
}

/// What is wrong, and the mails.
fn inbox_list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let waits = !st.post.known();
    if let Some(e) = st.post.failed {
        let r = a.cut_top(NOTE);
        let line = rect(r.x, r.y, r.w, NOTE - 8.0);
        ui.plate("failed", line, soft(32.0), c.card);
        ui.part("failed", line, |ui| {
            let mut q = line.inset(12.0, 0.0);
            ui.p.circle(q.x + 3.0, q.cy(), 3.5, c.bad);
            q.cut_left(16.0);
            ui.text(&failure(st, e), q, 12.5, 400, c.text);
        });
    }

    for (user, t) in notes(st, false) {
        let r = a.cut_top(NOTE);
        let line = rect(r.x, r.y, r.w, NOTE - 8.0);
        let title = complaint(Provider::Other, t).0;
        ui.plate(("note", user), line, soft(32.0), c.card);
        // A network that is away comes back by itself.
        let fix = !matches!(t, Trouble::Offline);
        if fix {
            ui.spot(line, &format!("{title}, {user}"), soft(32.0), Act::Post(Post::Fix(user.into()))).detail = tr("Fix").into();
        }
        ui.part(("note", user), line, |ui| {
            let mut q = line.inset(12.0, 0.0);
            ui.p.circle(q.x + 3.0, q.cy(), 3.5, if t.passes() { c.warn } else { c.bad });
            q.cut_left(16.0);
            if fix {
                let w = ui.p.measure(tr("Fix"), 12.5, 600) + 4.0;
                ui.right(tr("Fix"), q.cut_right(w), 12.5, 600, c.accent);
            }
            let w = ui.p.measure(title, 12.5, 400).ceil() + 8.0;
            ui.text(title, q.cut_left(w.min(q.w)), 12.5, 400, c.text);
            if st.several() {
                q.cut_left(2.0);
                stamp(ui, colour_of(st, user), q.x + 4.0, q.cy() + 0.5);
                q.cut_left(14.0);
                ui.text(&st.box_name(user), q, 12.5, 400, c.dim);
            } else {
                ui.text(user, q, 12.5, 400, c.dim);
            }
        });
    }
    let list = rows_height(st.post.shown());
    if list > 0.0 {
        // To the edge of the panel, where it fades out.
        let view = rect(a.x, a.y, a.w, a.h + if st.post.going.is_some() { 0.0 } else { SIDE });
        ui.out.body = Some((view, list + SIDE));
        let at = st.post.last.as_ref().and_then(|l| row_at(st, l)).map_or(st.post.places[st.post.kind.index()], |y| (y - view.h / 2.0).max(0.0));
        ui.out.begin = at;
        ui.out.stands = places(st);
        return;
    }
    let (looked, failed) = st.post.spam();
    match st.post.kind {
        Sort::Junk if failed => return ui.empty(a, g::OFFLINE, tr("The spam could not be loaded"), tr("Try again when you are online")),
        Sort::Junk if !looked => return ui.empty(a, sign::JUNK, tr("Looking into the spam…"), ""),
        Sort::Junk => return ui.rest(a, Still::Dish, tr("No spam"), ""),
        _ => {}
    }
    match () {
        _ if waits && notes(st, false).is_empty() || !waits && st.post.fills() => ui.empty(a, g::MAIL, tr("Your mail is on its way…"), ""),
        _ if waits => ui.empty(a, g::OFFLINE, tr("No mail yet"), tr("It appears as soon as the connection is back.")),
        _ if st.post.unread => ui.rest(a, Still::Whole, tr("All read"), tr("New mail appears here by itself")),
        _ => match st.post.kind {
            Sort::Promotions => ui.rest(a, Still::Dish, tr("Nothing here"), tr("Offers and newsletters go here")),
            Sort::Social => ui.rest(a, Still::Dish, tr("Nothing here"), tr("News from networks and mailing lists goes here")),
            Sort::Updates => ui.rest(a, Still::Dish, tr("Nothing here"), tr("Receipts, parcels and reports go here")),
            _ if st.post.all().is_empty() => ui.rest(a, Still::Dish, tr("Your inbox is empty"), tr("New mail appears here by itself")),
            _ => ui.rest(a, Still::Dish, tr("Nothing here"), tr("New mail appears here by itself")),
        },
    }
}
/// Where each row is, so that whoever has scrolled keeps what they look at when something comes or goes above it.
fn places(st: &State) -> Vec<(u64, f32)> {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    let (mut y, mut all) = (0.0, vec![]);
    for (_, rows) in days(st.post.shown()) {
        y += DAY;
        for (user, h) in rows {
            all.push((BuildHasherDefault::<DefaultHasher>::default().hash_one((user, h.uid)), y));
            y += ROW;
        }
    }
    all
}
/// Where the row of a mail is in the list.
fn row_at(st: &State, (user, uid): &(String, u32)) -> Option<f32> {
    let mut y = 0.0;
    for (_, rows) in days(st.post.shown()) {
        y += DAY;
        if let Some(i) = rows.iter().position(|(u, h)| u == user && h.uid == *uid) {
            return Some(y + i as f32 * ROW);
        }
        y += rows.len() as f32 * ROW;
    }
    None
}
/// With one mailbox there is room to say in words that there can be more.
fn another(ui: &mut Ui, mut row: Rect) {
    let c = ui.c;
    let label = tr("Another mailbox");
    let w = ui.p.measure(label, 12.5, 400).ceil();
    let r = row.cut_right(w + 38.0);
    ui.part("another", r, |ui| {
        let mut q = r.inset(10.0, 0.0);
        ui.p.icon(g::ADD, q.cut_left(12.0), 11.0, c.dim);
        q.cut_left(6.0);
        ui.text(label, q, 12.5, 400, c.dim);
    });
    ui.spot(r, label, soft(32.0), Act::Post(Post::Begin)).detail = "Gmail, iCloud, Yahoo, Orange, Free…".into();
}
/// What was just put away, and the way back. It lies below the list, so nothing moves when it goes.
fn undo(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(going) = &st.post.going else { return };
    let what = if going.place == Place::Archive { tr("Archived") } else { tr("Deleted") };
    ui.plate("undo", r, soft(32.0), c.card);
    let mut q = r;
    let b = q.cut_right(ui.p.measure(tr("Undo"), 12.5, 600) + 24.0);
    q.cut_left(12.0);
    ui.part("undo", r, |ui| {
        ui.p.icon(g::CHECK, rect(q.x, q.y, 14.0, q.h), 12.0, c.dim);
        ui.text(what, rect(q.x + 22.0, q.y, q.w - 22.0, q.h), 12.5, 400, c.text);
        ui.center(tr("Undo"), b, 12.5, 600, c.accent);
    });
    ui.spot(b, tr("Undo"), soft(32.0), Act::Post(Post::Undo)).detail = what.into();
}

/// A code in the list: what is on its button, how wide that is, and whether it was just copied. It is as wide before as after.
struct Key<'a> {
    code: &'a str,
    label: String,
    w: f32,
    worth: Worth,
    copied: bool,
}
const KEY: f32 = 26.0;
fn code_key<'a>(ui: &Ui<'a, '_>, user: &str, h: &Head, now: i64) -> Option<Key<'a>> {
    let st = ui.st;
    let (code, worth) = st.post.offered(user, h, now).filter(|_| st.cfg.alerts.codes && h.kind != Sort::Junk)?;
    let copied = st.post.taken_code.as_ref().is_some_and(|(u, i)| u == user && *i == h.uid);
    let digits = if st.watched() { "••• •••".into() } else { super::bar::spaced(code) };
    let wide = |s: &str| ui.p.measure(s, 13.0, 600).ceil();
    let w = wide(&digits).max(wide(tr("Copied"))) + 42.0;
    Some(Key { code, label: if copied { tr("Copied").into() } else { digits }, w, worth, copied })
}
impl Key<'_> {
    fn show(&self, ui: &mut Ui, b: Rect, user: &str, h: &Head) {
        let c = ui.c;
        // As long as somebody is likely to wait for it, it is what the row is about. After that it steps back.
        let (ground, ink) = match self.worth {
            _ if self.copied => (c.track, c.good),
            Worth::Now => (c.primary, c.on_primary),
            _ => (c.track, c.text),
        };
        ui.plate(("code", user, h.uid), b, soft(KEY), ground);
        ui.part(("code", user, h.uid), b, |ui| {
            let mut q = b.inset(11.0, 0.0);
            ui.p.icon(if self.copied { g::CHECK } else { g::COPY }, q.cut_right(13.0), 12.0, ink);
            q.cut_right(7.0);
            ui.text(&self.label, q, 13.0, 600, ink);
        });
        let name = match self.copied {
            true => tr("Copied").into(),
            false if ui.st.watched() => tr("Copy the code").to_string(),
            false => format!("{} {}", tr("Copy the code"), self.code),
        };
        ui.spot(b, &name, soft(KEY), Act::Post(Post::Take(user.into(), h.uid))).detail = h.name.clone();
    }
}

/// The one link a mail in the list was sent for: its button, and the house it leads to below.
struct Door {
    label: &'static str,
    house: String,
    /// Of the button, and of both.
    w: f32,
    all: f32,
    worth: Worth,
    opened: bool,
}
fn door(ui: &Ui, user: &str, h: &Head, now: i64) -> Option<Door> {
    let st = ui.st;
    if !st.cfg.alerts.codes || h.kind == Sort::Junk || st.watched() {
        return None;
    }
    let worth = smooth_core::codes::worth(h.at, now);
    let taken = st.post.taken_way.as_ref().filter(|t| t.0 == user && t.1 == h.uid).map(|t| t.2);
    let pass = st.post.way(user, h.uid).filter(|_| worth != Worth::Nothing);
    let deed = taken.or(pass.map(|p| p.deed))?;
    let wide = |s: &str, size: f32, weight: u16| ui.p.measure(s, size, weight).ceil();
    let w = wide(tr(deed.word()), 13.0, 600).max(wide(tr("Opened"), 13.0, 600)) + 42.0;
    let house = pass.map_or(String::new(), |p| p.short(24));
    let all = w.max(wide(&house, 11.5, 400) + 1.0);
    Some(Door { label: if taken.is_some() { tr("Opened") } else { tr(deed.word()) }, house, w, all, worth, opened: taken.is_some() })
}
impl Door {
    fn show(&self, ui: &mut Ui, at: Rect, user: &str, h: &Head) {
        let c = ui.c;
        let (ground, ink) = match self.worth {
            _ if self.opened => (c.track, c.good),
            Worth::Now => (c.primary, c.on_primary),
            _ => (c.track, c.text),
        };
        let b = rect(at.right() - self.w, at.cy() - 21.0, self.w, KEY);
        ui.plate(("way", user, h.uid), b, soft(KEY), ground);
        ui.part(("way", user, h.uid), b, |ui| {
            let mut q = b.inset(11.0, 0.0);
            ui.p.icon(if self.opened { g::CHECK } else { g::WINDOW }, q.cut_right(13.0), 12.0, ink);
            q.cut_right(7.0);
            ui.text(self.label, q, 13.0, 600, ink);
        });
        let r = rect(at.x, b.bottom() + 1.0, at.w, 16.0);
        ui.part(("house", user, h.uid), r, |ui| ui.right(&self.house, r, 11.5, 400, c.dim));
        if !self.opened {
            ui.spot(b, self.label, soft(KEY), Act::Post(Post::Lead(user.into(), h.uid))).detail = format!("{}, {} {}", h.name, tr("Leads to"), self.house);
        }
    }
}

pub fn body(ui: &mut Ui) {
    if sheet(ui.st) == Sheet::Letter {
        return letter_body(ui);
    }
    let (st, c) = (ui.st, ui.c);
    let now = utc(st);
    let mut a = ui.p.area();
    // Once one of them was chosen, all of the list is from there.
    let several = st.several() && st.post.only.is_none();
    let names = smooth_core::boxes::names(&st.cfg.mail.accounts);
    let named = |user: &str| st.cfg.mail.accounts.iter().position(|a| a.user == user).map_or((1, ""), |i| (st.cfg.mail.accounts[i].colour, names[i].as_str()));

    for (day, rows) in days(st.post.shown()) {
        let name = day_name(st, day);
        let r = a.cut_top(DAY);
        let r = rect(r.x + 2.0, r.y + 6.0, r.w - 4.0, 20.0);
        ui.part(("day", day.days()), r, |ui| ui.text(&name, r, 12.5, 600, c.dim));
        let card = rect(a.x, a.y, a.w, rows.len() as f32 * ROW);
        ui.row_card(day.days(), card, CARD, c.card);
        for (i, (user, h)) in rows.iter().enumerate() {
            let r = a.cut_top(ROW);
            let s = ui.spot(r, &h.name, CARD, Act::Post(Post::Read(user.to_string(), h.uid)));
            let time = st.clock(minutes(local(h.at)));
            let mut said = vec![subject(h).to_string(), time.clone()];
            if !h.seen {
                said.insert(0, tr("Unread").into());
            }
            if several {
                said.push(named(user).1.into());
                s.tip = Some(user.to_string());
            }
            s.detail = said.join(", ");
            ui.begin(("mail", user, h.uid), r);
            if i > 0 {
                ui.p.fill(rect(r.x + 64.0, r.y, r.w - 64.0, 1.0), 0.0, c.line);
            }
            if !h.seen {
                ui.p.circle(r.x + 8.0, r.cy(), 3.0, c.accent);
            }
            let mut q = rect(r.x + 16.0, r.y, r.w - 30.0, r.h);
            face(ui, h, q.cut_left(36.0).center(36.0, 36.0));
            q.cut_left(12.0);
            // A code has the end of the row to itself, so the time and the mailbox stand before it.
            let key = code_key(ui, user, h, now).map(|k| {
                let b = q.cut_right(k.w).center(k.w, KEY);
                q.cut_right(12.0);
                (k, b)
            });
            let way = door(ui, user, h, now).filter(|_| key.is_none()).map(|d| {
                let b = q.cut_right(d.all);
                q.cut_right(12.0);
                (d, b)
            });
            let (one, two) = (rect(q.x, q.cy() - 19.0, q.w, 20.0), rect(q.x, q.cy() + 1.0, q.w, 18.0));
            let w = ui.p.measure(&time, 12.0, 400).ceil();
            ui.right(&time, one, 12.0, 400, if h.seen { c.faint } else { c.dim });
            let (colour, of) = named(user);
            let long = ui.p.measure(of, 12.0, 400).ceil().min(if key.is_some() || way.is_some() { 64.0 } else { 88.0 });
            let mark = if several { long + 26.0 } else { 0.0 };
            if several {
                stamp(ui, colour, two.right() - long - 10.0, two.cy() + 0.5);
                ui.text(of, rect(two.right() - long, two.y, long + 0.5, two.h), 12.0, 400, c.dim);
            }
            ui.text(&h.name, rect(one.x, one.y, one.w - w - 10.0, one.h), 14.0, 600, c.text);
            ui.text(subject(h), rect(two.x, two.y, two.w - mark, two.h), 12.5, 400, if h.seen { c.dim } else { c.text });

            // A part of the row, or its old words would be gone at once below the new picture of that.
            if let Some((k, b)) = key {
                k.show(ui, b, user, h);
            }
            if let Some((d, b)) = way {
                d.show(ui, b, user, h);
            }
            ui.end();
        }
    }
}

// One mail.

const TOOL: f32 = 32.0;
const FACE: f32 = 38.0;
const FOOT: f32 = 40.0;
/// Around the words of a mail.
const EDGE: f32 = 20.0;

mod sign {
    pub const ARCHIVE: char = '\u{E7B8}';
    pub const OPENED: char = '\u{E8C3}';
    pub const REPLY: char = '\u{E97A}';
    pub const TAG: char = '\u{E8EC}';
    pub const PEOPLE: char = '\u{E716}';
    pub const JUNK: char = '\u{E733}';
    pub const FILTER: char = '\u{E71C}';
}

fn letter(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some((open, h, shelf)) = st.post.reading() else { return };
    let account = st.cfg.mail.accounts.iter().find(|a| a.user == open.user);
    // What it is called says more than the address, and that is behind it.
    let to = if st.several() { format!("{} · {}", st.box_name(&open.user), open.user) } else { String::new() };
    let r = head(ui, &mut a, tr("Mail"), &to, tr("Back"), Some(colour_of(st, &open.user)));
    let mut x = r.right() + 6.0;
    let mut tool = |ui: &mut Ui, glyph: char, label: &str, act: Post| {
        x -= TOOL;
        ui.icon_button(rect(x, r.cy() - 16.0, TOOL, TOOL), glyph, label, Act::Post(act)).tip = Some(label.into());
        x -= 2.0;
    };
    if shelf.trash && !open.junk {
        tool(ui, g::DELETE, tr("Delete"), Post::Put(Place::Trash));
    }
    if shelf.archive && !open.junk {
        tool(ui, sign::ARCHIVE, tr("Archive"), Post::Put(Place::Archive));
    }
    if open.junk {
        // It stays as it is until somebody says that it is none.
    } else if h.seen {
        tool(ui, g::MAIL, tr("Mark as unread"), Post::Mark(false));
    } else {
        tool(ui, sign::OPENED, tr("Mark as read"), Post::Mark(true));
    }

    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(BETWEEN);
    let web = account.and_then(|a| mail::page(a, &h.id)).map(|u| (g::GLOBE, tr("Open in the browser"), u));
    let reply = account.and_then(|a| mail::reply(a, h)).map(|u| (sign::REPLY, tr("Reply"), u));
    if open.junk {
        ui.button(foot, Some(g::CHECK), tr("Not spam"), Kind::Normal, Act::Post(Post::NotJunk)).detail = tr("Puts it back in your inbox").into();
    }
    // Nobody answers spam, or looks at it where its pictures are loaded.
    let ways: Vec<_> = reply.into_iter().chain(web).filter(|_| !open.junk).collect();
    // Each gets as much as its words need, and the same of what is left.
    let need: Vec<f32> = ways.iter().map(|w| ui.p.measure(w.1, 13.0, 600)).collect();
    let more = (foot.w - 8.0 * (ways.len().max(1) - 1) as f32 - need.iter().sum::<f32>()) / ways.len().max(1) as f32;
    let mut row = foot;
    for ((glyph, label, url), w) in ways.iter().zip(need) {
        let r = row.cut_left(w + more);
        row.cut_left(8.0);
        ui.button(r, Some(*glyph), label, Kind::Normal, Act::Url(url.clone()));
    }
    if let Some(e) = st.post.failed {
        let r = a.cut_bottom(18.0);
        a.cut_bottom(8.0);
        ui.part("failed", r, |ui| ui.center(tr(e), r, 12.5, 400, c.bad));
    }
    ui.row_card("letter", a, CARD, c.card);
    let mut top = a.inset(EDGE, 16.0);
    // Who, and when.
    let who = top.cut_top(FACE);
    ui.part("from", who, |ui| {
        let mut q = who;
        face(ui, h, q.cut_left(FACE));
        q.cut_left(12.0);
        let at = local(h.at);
        let day = Date::of(at);
        let when =
            if day == st.today() { st.clock(minutes(at)) } else { format!("{}, {}", if st.today().days() - day.days() == 1 { tr("Yesterday").into() } else { long_date(day) }, st.clock(minutes(at))) };
        let w = ui.p.measure(&when, 12.0, 400).ceil();
        let one = rect(q.x, q.y, q.w, 20.0);
        ui.right(&when, one, 12.0, 400, c.dim);
        ui.text(&h.name, rect(one.x, one.y, one.w - w - 10.0, 20.0), 14.0, 600, c.text);
        ui.text(&h.address, rect(q.x, q.y + 20.0, q.w, 18.0), 12.5, 400, c.dim);
    });
    top.cut_top(14.0);
    let title = subject(h);
    let high = tall(ui.p.shared(), title, 17.0, 600, top.w).min(70.0);
    let r = top.cut_top(high);
    ui.part("subject", r, |ui| ui.p.text(title, rect(r.x, r.y, r.w, r.h + 1.0), wrapped(17.0, 600, c.text, Align::Left)));
    top.cut_top(12.0);
    belongs(ui, &mut top, open, h);
    let rest = rect(a.x, top.y, a.w, a.bottom() - top.y);
    match &open.letter {
        Some(l) => {
            if let Some(code) = l.code.as_ref().filter(|_| !open.junk) {
                let r = top.cut_top(48.0);
                ui.plate("code", r, inner(CARD, 4.0), c.well);
                let label = if open.copied { tr("Copied") } else { tr("Copy") };
                let w = ui.p.measure(label, 12.5, 600) + 28.0;
                let b = rect(r.right() - w - 8.0, r.cy() - 16.0, w, 32.0);
                ui.part("code", rect(r.x, r.y, r.w - w - 12.0, r.h), |ui| ui.text(&super::bar::spaced(code), rect(r.x + 16.0, r.y, r.w - w - 40.0, r.h), 20.0, 600, c.text));
                ui.plate("copy", b, soft(32.0), if open.copied { c.track } else { c.primary });
                ui.part("copy", b, |ui| ui.center(label, b, 12.5, 600, if open.copied { c.good } else { c.on_primary }));
                ui.spot(b, tr("Copy the code"), soft(32.0), Act::Post(Post::Copy(code.clone())));
                top.cut_top(12.0);
            }
            if let Some(p) = l.pass.as_ref().filter(|_| !open.junk && st.cfg.alerts.codes) {
                let r = top.cut_top(48.0);
                ui.plate("code", r, inner(CARD, 4.0), c.well);
                let done = open.copied || st.post.was_led(&open.user, open.uid);
                let word = tr(p.deed.word());
                let label = if open.copied { tr("Opened") } else { word };
                // As wide before as after.
                let w = ui.p.measure(word, 12.5, 600).max(ui.p.measure(tr("Opened"), 12.5, 600)).ceil() + 28.0;
                let b = rect(r.right() - w - 8.0, r.cy() - 16.0, w, 32.0);
                ui.part("code", rect(r.x, r.y, r.w - w - 12.0, r.h), |ui| {
                    ui.p.icon(g::LINK, rect(r.x + 16.0, r.y, 14.0, r.h), 13.0, c.dim);
                    ui.text(&p.short(34), rect(r.x + 38.0, r.y, r.w - w - 62.0, r.h), 14.0, 600, c.text);
                });
                ui.plate("copy", b, soft(32.0), if done { c.track } else { c.primary });
                let ink = match (open.copied, done) {
                    (true, _) => c.good,
                    (_, true) => c.text,
                    _ => c.on_primary,
                };
                ui.part("copy", b, |ui| ui.center(label, b, 12.5, 600, ink));
                ui.spot(b, word, soft(32.0), Act::Post(Post::Follow)).detail = format!("{} {}", tr("Leads to"), p.house());
                top.cut_top(12.0);
            }
            let view = rect(a.x, top.y, a.w, a.bottom() - top.y);
            let h = lines(ui, l, rect(0.0, 0.0, view.w, 1e5), true);
            ui.out.body = Some((view, h));
        }
        None if open.failed => ui.empty(rest, g::OFFLINE, tr("This mail could not be loaded"), tr("Try again when you are online")),
        None => {
            let r = rect(rest.x + EDGE, rest.y + 4.0, rest.w - 2.0 * EDGE, 18.0);
            ui.part("loading", r, |ui| ui.text(tr("Loading…"), r, 13.0, 400, c.faint));
        }
    }
}
/// Among what this mail stands, and that its sender always belongs to the main ones. Nothing is said about one that is there anyway.
fn belongs(ui: &mut Ui, top: &mut Rect, open: &crate::post::Open, h: &Head) {
    let (st, c) = (ui.st, ui.c);
    let (kind, always) = (st.post.kind_of(&open.user, h), st.post.always_main(&h.address));
    if open.junk {
        let s = tr("This is spam: its links do not open");
        let high = tall(ui.p.shared(), s, 12.5, 400, top.w - 22.0);
        let r = top.cut_top(high);
        top.cut_top(12.0);
        return ui.part("belongs", r, |ui| {
            ui.p.icon(g::SHIELD, rect(r.x, r.y, 14.0, 17.0), 13.0, c.dim);
            ui.p.text(s, rect(r.x + 22.0, r.y, r.w - 22.0, r.h + 1.0), wrapped(12.5, 400, c.dim, Align::Left));
        });
    }
    if !st.post.rules.sort || kind == Sort::Main && !always || h.address.is_empty() {
        return;
    }
    let r = top.cut_top(18.0);
    top.cut_top(12.0);
    let (sign, says, does) = if always { (g::CHECK, tr("Always in Main"), tr("Undo")) } else { (sign_of(kind), tr(kind.name()), tr("Always show in Main")) };
    let w = ui.p.measure(does, 12.5, 600).ceil() + 1.0;
    let b = rect(r.right() - w, r.y, w, r.h);
    ui.part(("belongs", always), rect(r.x, r.y, r.w - w - 10.0, r.h), |ui| {
        ui.p.icon(sign, rect(r.x, r.y, 14.0, r.h), 13.0, c.dim);
        ui.text(says, rect(r.x + 22.0, r.y, r.w - w - 32.0, r.h), 12.5, 400, c.dim);
    });
    ui.part(("always", always), b, |ui| ui.text(does, rect(b.x, b.y, b.w + 1.0, b.h), 12.5, 600, c.accent));
    ui.spot(b.inset(-8.0, -5.0), does, 9.0, Act::Post(Post::Main(h.address.clone(), !always))).detail = h.address.clone();
}
fn letter_body(ui: &mut Ui) {
    let st = ui.st;
    let Some(l) = st.post.open.as_ref().and_then(|o| o.letter.as_ref()) else { return };
    let a = ui.p.area();
    lines(ui, l, a, false);
}
/// The mail itself, from top to bottom. `dry`: only how high it is.
fn lines(ui: &mut Ui, l: &Letter, a: Rect, dry: bool) -> f32 {
    let c = ui.c;
    // The links of spam are words like others.
    let dead = ui.st.post.open.as_ref().is_some_and(|o| o.junk);
    let begin = a.y;
    let mut a = rect(a.x + EDGE, a.y + 2.0, a.w - 2.0 * EDGE, a.h);
    let text = |ui: &mut Ui, a: &mut Rect, i: usize, s: &str, size: f32, weight: u16, col: Color, dx: f32| {
        let h = tall(ui.p.shared(), s, size, weight, a.w - dx);
        let r = a.cut_top(h);
        if !dry {
            ui.part(("block", i), r, |ui| ui.p.text(s, rect(r.x + dx, r.y, r.w - dx, h + 1.0), wrapped(size, weight, col, Align::Left)));
        }
        r
    };
    for (i, b) in l.blocks.iter().enumerate() {
        match b {
            Block::Title(s) => {
                a.cut_top(if i > 0 { 6.0 } else { 0.0 });
                text(ui, &mut a, i, s, 15.0, 600, c.text, 0.0);
            }
            Block::Text(s) => drop(text(ui, &mut a, i, s, 13.5, 400, c.text, 0.0)),
            Block::Item(s) => {
                let r = text(ui, &mut a, i, s, 13.5, 400, c.text, 16.0);
                if !dry {
                    ui.p.circle(r.x + 4.0, r.y + 10.0, 2.0, c.dim);
                }
            }
            Block::Quote(s) => {
                let r = text(ui, &mut a, i, s, 13.0, 400, c.dim, 14.0);
                if !dry {
                    ui.p.fill(rect(r.x, r.y + 2.0, 2.0, r.h - 4.0), 1.0, c.track);
                }
            }
            Block::Link { text: s, to } => {
                // Where it leads is said by us and not by the mail.
                let (house, lies) = (host(to), pretends(s, to));
                let same = s.trim_end_matches('/').eq_ignore_ascii_case(house) || s.is_empty();
                let name = if same { house } else { s };
                let h = tall(ui.p.shared(), name, 13.5, 600, a.w - 20.0);
                let r = a.cut_top(h + if same { 0.0 } else { 17.0 });
                if !dry {
                    if !dead {
                        // The one it was sent for is the same here as on the button above, and then used.
                        let act = if l.pass.as_ref().is_some_and(|p| p.to() == to) { Act::Post(Post::Follow) } else { Act::Url(to.clone()) };
                        ui.spot(r.inset(-8.0, -4.0), name, 9.0, act).detail = if lies { format!("{} {house}", tr("Leads to")) } else { house.into() };
                    }
                    ui.part(("block", i), r, |ui| {
                        ui.p.icon(if lies { g::SHIELD } else { g::LINK }, rect(r.x, r.y + 1.0, 14.0, 17.0), 13.0, if lies { c.bad } else { c.dim });
                        ui.p.text(
                            name,
                            rect(r.x + 20.0, r.y, r.w - 20.0, h + 1.0),
                            wrapped(
                                13.5,
                                600,
                                if lies {
                                    c.bad
                                } else if dead {
                                    c.dim
                                } else {
                                    c.accent
                                },
                                Align::Left,
                            ),
                        );
                        if !same {
                            let house = if lies { format!("{} {house}", tr("Leads to")) } else { house.to_string() };
                            ui.text(&house, rect(r.x + 20.0, r.y + h, r.w - 20.0, 17.0), 12.0, if lies { 600 } else { 400 }, if lies { c.bad } else { c.dim });
                        }
                    });
                }
            }
        }
        a.cut_top(10.0);
    }
    let aside = |s: String, glyph: char, key: &str, ui: &mut Ui, a: &mut Rect| {
        let h = tall(ui.p.shared(), &s, 12.5, 400, a.w - HINT);
        let r = a.cut_top(h);
        a.cut_top(8.0);
        if !dry {
            ui.part(("aside", key), r, |ui| {
                ui.p.icon(glyph, rect(r.x, r.y, 16.0, 17.0), 13.0, c.dim);
                ui.p.text(&s, rect(r.x + HINT, r.y, r.w - HINT, h + 1.0), wrapped(12.5, 400, c.dim, Align::Left));
            });
        }
    };
    a.cut_top(4.0);
    if l.blocks.is_empty() {
        aside(tr("There are no words in this mail that can be shown here. Open it in the browser.").into(), g::INFO, "none", ui, &mut a);
    } else if l.cut {
        aside(tr("The rest of this long mail is in the browser.").into(), g::INFO, "cut", ui, &mut a);
    }
    if !l.files.is_empty() {
        let n = plural(l.files.len() as u64, "attachment", "attachments");
        // Not each of them has a name.
        let names: Vec<&str> = l.files.iter().map(String::as_str).filter(|f| !f.is_empty()).collect();
        let names = if names.is_empty() { String::new() } else { format!("{}{}", colon(), names.join(", ")) };
        aside(format!("{n}{names}. {}", tr("You find them in the browser.")), g::FILE, "files", ui, &mut a);
    }
    a.y - begin + EDGE - 8.0
}
#[cfg(test)]
mod tests {
    use super::*;

    fn state(name: &str) -> State {
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, name).unwrap();
        st
    }
    #[test]
    fn the_mailboxes_have_room_above_the_list() {
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = smooth_compose::Gfx::new().unwrap();
        let room = W - 2.0 * SIDE;
        // With one there is nothing to choose.
        assert!(tabs(&state("mail-inbox-one"), &gfx.shared, room).0.is_empty());
        let (four, high) = tabs(&state("mail-boxes"), &gfx.shared, room);
        assert_eq!((four.len(), high), (5, TAB + 6.0), "four of them stand in one line");
        // One that is out of reach moves none of them.
        let (lost, _) = tabs(&state("mail-boxes-lost"), &gfx.shared, room);
        // And neither does choosing one.
        let mut st = state("mail-boxes");
        let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: false, night: false };
        let was = size(&st, &gfx.shared, ctx);
        (st.post.only, st.post.unread) = (Some("camille@icloud.com".into()), true);
        assert!(st.post.shown().is_empty() && size(&st, &gfx.shared, ctx) == was);
        assert!(lost[4].trouble == Some(true) && four.iter().zip(&lost).all(|(a, b)| a.r == b.r));
        let mut st = state("mail-boxes-long");
        for n in 0..8 {
            let (all, h) = tabs(&st, &gfx.shared, room);
            assert_eq!(all.len(), n + 6);
            for (i, t) in all.iter().enumerate() {
                assert!(t.r.right() <= room && t.r.bottom() <= h && t.w > 20.0, "{n} {i} {:?}", t.r);
                assert!(all[..i].iter().all(|o| o.r.right() <= t.r.x || o.r.bottom() <= t.r.y), "{n} {i} lies on another");
            }
            let user = format!("a.very.long.address.that.goes.on.{n}@example.org");
            st.cfg.mail.accounts.push(smooth_core::config::Mailbox { user, server: "mail.example.org".into(), enabled: true, ..Default::default() });
        }
    }
    /// The one that said nothing is named, if it is only one.
    #[test]
    fn who_did_not_answer() {
        smooth_core::i18n::set_language("en");
        let mut st = state("mail-boxes-silent");
        assert!(failure(&st, crate::post::SILENT).starts_with("iCloud does not answer"));
        st.post.silent.insert("camille.delacroix@orange.fr".into());
        assert!(failure(&st, crate::post::SILENT).starts_with("One mailbox"));
    }
}
