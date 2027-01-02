// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The words of the guide for mailboxes, and their page in the settings: the ones that are connected, and the way to the
//! guide, which is in the panel (`views/inbox.rs`). What its steps are and where they lead is decided in `core/guide.rs`.
use super::settings::{Groups, List, ROW_HIGH, ROW_PAD, ROW_RADIUS};
use crate::post::Post;
use crate::services::{self, Mark};
use crate::state::*;
use crate::ui::*;
use smooth_core::boxes;
use smooth_core::color::Color;
use smooth_core::config::{Island, Mailbox};
use smooth_core::guide::{Provider, Step, Trouble};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::mail::Status;

/// Where a mailbox that is being connected has got to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand<'a> {
    /// Nothing was sent yet.
    Steps,
    Waiting,
    Check(&'a str),
    Trouble(Trouble),
    Done,
}

pub fn trouble(s: &Status) -> Option<Trouble> {
    Some(match s {
        Status::Connecting | Status::Connected | Status::Confirm(_) => return None,
        Status::Offline => Trouble::Offline,
        Status::BridgeDown => Trouble::BridgeDown,
        Status::ChangedCertificate => Trouble::ChangedCertificate,
        Status::Rejected => Trouble::Rejected,
        Status::AppPassword => Trouble::AppPassword,
        Status::ImapOff => Trouble::ImapOff,
        Status::Credential => Trouble::Lost,
        Status::Protocol => Trouble::Protocol,
    })
}

pub fn stand(st: &State) -> Stand<'_> {
    let Some(user) = st.guide.as_ref().and_then(|g| g.user.as_ref()) else { return Stand::Steps };
    match st.mail.get(user) {
        Some(Status::Connected) => Stand::Done,
        Some(Status::Confirm(hash)) => Stand::Check(hash),
        Some(s) => trouble(s).map_or(Stand::Waiting, Stand::Trouble),
        None if st.cfg.mail.accounts.iter().any(|a| &a.user == user) => Stand::Waiting,
        None => Stand::Steps,
    }
}

/// What the keyboard should be on after a step was taken.
pub fn leads_on(a: &Act) -> bool {
    matches!(a, Act::Post(p) if !matches!(p, Post::Back | Post::Unread(_) | Post::Kind(_) | Post::Main(..) | Post::NotJunk | Post::Only(_) | Post::Name(_) | Post::Colour(..) | Post::Read(..) | Post::Take(..) | Post::Refresh | Post::OnBar(_)))
}

/// The step in words, for those who cannot see it.
pub fn speech(st: &State) -> String {
    let Some(g) = &st.guide else { return String::new() };
    match stand(st) {
        Stand::Waiting => tr("Connecting…").into(),
        Stand::Done => tr("Connected. Your mail is on its way…").into(),
        Stand::Trouble(t) => {
            let (title, text) = complaint(g.provider, t);
            said(title, text)
        }
        _ => match (g.trouble, g.step) {
            (Some(t), _) => complaint(g.provider, t).1.into(),
            (_, Step::Address) => said(tr("All your mail in one place"), tr("Which address shall we begin with?")),
            (_, Step::AppPassword) => said(tr("Three steps to go"), tr("The password you copy is taken from the clipboard while this page is open, and only then.")),
            (_, s) => {
                let (title, text) = words(s);
                said(title, text)
            }
        },
    }
}

/// A title and the line under it, if there is one, in one breath.
pub(super) fn said(title: &str, text: &str) -> String {
    if text.is_empty() {
        title.into()
    } else {
        format!("{title}. {text}")
    }
}

/// What to do in a step at Proton, in a line.
pub(super) fn words(s: Step) -> (&'static str, &'static str) {
    match s {
        Step::Plan => (tr("Check your Proton plan"), tr("You need a paid plan and the program Proton Mail Bridge.")),
        Step::Bridge => (tr("Install Bridge and sign in"), tr("Sign in to Bridge with your Proton account, and leave it open.")),
        Step::Certificate => (tr("Check that it really is Bridge"), tr("You do this only once, so that no other program can pose as Bridge.")),
        _ => (tr("Copy the details from Bridge"), tr("Use the password that Bridge shows, not the one of your Proton account.")),
    }
}

/// What only some want to know about a step. It is folded away below the buttons.
pub(super) fn further(s: Step) -> Vec<&'static str> {
    match s {
        Step::Plan => vec![
            tr("Proton lets other programs read your mail only with a paid plan that includes Proton Mail, and with Proton Mail Bridge open on this PC."),
            tr("ButterSmooth also finds codes in Windows notifications. Just let Proton Mail notify you of new mail on this PC; a code is found if the notification shows it."),
        ],
        Step::Bridge => vec![tr("ButterSmooth reads your mail through Bridge. That is why it has to stay open.")],
        Step::Certificate => vec![
            tr("Bridge proves who it is with a certificate, a kind of identity card. If you compare it once, no other program can pose as Bridge and get your password."),
            tr("In older versions of Bridge it is called “Export TLS certificates”."),
        ],
        _ => vec![],
    }
}

/// The names to click on in Bridge, which speaks English only.
pub(super) fn path(s: Step) -> &'static str {
    if s == Step::Certificate {
        "Settings › Advanced settings › Export Bridge certificate"
    } else {
        "Mailbox details › IMAP"
    }
}

/// What went wrong, and what to do about it, in a line. The rest is in `why`.
pub(super) fn complaint(p: Provider, t: Trouble) -> (&'static str, &'static str) {
    match t {
        Trouble::Address => ("", tr("This does not look like an email address.")),
        Trouble::OtherProvider => ("", tr("This address belongs to another provider. Go back and choose that one.")),
        Trouble::NotIcloud => ("", tr("Enter the address that ends in @icloud.com, @me.com or @mac.com.")),
        Trouble::Server => ("", tr("Enter the IMAP server, such as imap.example.com")),
        Trouble::Port => ("", tr("The port is a number, usually 1143. Bridge shows it under “IMAP”.")),
        Trouble::NoPassword => ("", tr("Enter the password too.")),
        Trouble::NotAppPassword => ("", tr("An app password has 16 letters. Your usual password does not belong here.")),
        Trouble::Already => ("", tr("This mailbox is already connected. Enter the address of another one.")),
        Trouble::NotSaved => ("", tr("Could not save the password in Windows Credential Manager")),
        Trouble::Microsoft => (tr("Microsoft addresses do not work here"), tr("ButterSmooth can still find your codes in the notifications of Windows.")),
        Trouble::AppPassword => (tr("Your provider wants an app password"), tr("Your usual password does not work here. Create an app password in the security settings of your account.")),
        Trouble::ImapOff => (tr("This mailbox does not let other programs in"), tr("Turn on IMAP in the settings of your mailbox, then try again.")),
        Trouble::Rejected => (
            tr("Address or password refused"),
            match p {
                Provider::Gmail => tr("Use the 16 letters of an app password, not your usual password."),
                Provider::Icloud => tr("Use an app-specific password, not the one of your Apple account."),
                Provider::Proton => tr("Copy the address and the password again from “Mailbox details” in Bridge."),
                Provider::Other => tr("Check the address and the password. Your provider may want an app password."),
            },
        ),
        Trouble::Offline if p == Provider::Other => (tr("No answer from the mail server"), tr("Check your internet connection and the name of the server.")),
        Trouble::Offline if p == Provider::Proton => (tr("No secure connection to Bridge"), tr("In Bridge, “Connection mode” must be STARTTLS for IMAP.")),
        Trouble::Offline => (tr("No connection"), tr("Check your internet connection.")),
        Trouble::BridgeDown => (tr("Bridge does not answer"), tr("Open Proton Mail Bridge and wait until it is ready.")),
        Trouble::ChangedCertificate => (tr("The certificate of Bridge has changed"), tr("No password was sent. Compare the certificate again before you go on.")),
        Trouble::Lost => (tr("The password is gone"), tr("Enter the password again.")),
        Trouble::Protocol if p == Provider::Proton => (tr("Bridge gave an unexpected answer"), tr("Compare the port with the one under “IMAP” in Bridge.")),
        Trouble::Protocol => (tr("The server gave an unexpected answer"), tr("Check the name of the IMAP server.")),
    }
}
/// What else there is to know about it, folded away.
pub(super) fn why(p: Provider, t: Trouble) -> Vec<&'static str> {
    match (t, p) {
        (Trouble::Microsoft, _) => {
            vec![tr("Outlook.com, Hotmail and Microsoft 365 no longer accept a password from other programs."), tr("ButterSmooth finds the codes when Windows shows the mail in a notification.")]
        }
        (Trouble::Rejected, Provider::Gmail) => vec![tr("If you have changed your Google password since, the old app passwords are gone: create a new one.")],
        (Trouble::Rejected, Provider::Icloud) => vec![tr("If you have changed the password of your Apple account since, the old ones are gone: create a new one.")],
        (Trouble::Rejected, Provider::Proton) => vec![tr("The password of your Proton account does not work here.")],
        (Trouble::Rejected, Provider::Other) => vec![tr("You may also have to allow IMAP in the settings of your mailbox.")],
        (Trouble::BridgeDown, _) => vec![tr("If Bridge is open, compare the port."), tr("ButterSmooth keeps trying by itself.")],
        (Trouble::Offline, _) => vec![tr("ButterSmooth keeps trying by itself.")],
        (Trouble::ChangedCertificate, _) => vec![tr("ButterSmooth does not connect until you have checked the certificate."), tr("This can happen after you update, reset or reinstall Bridge.")],
        (Trouble::Lost, _) => vec![tr("The password is no longer in Windows Credential Manager.")],
        (Trouble::Protocol, Provider::Proton) => vec![tr("In Bridge, “Connection mode” must be STARTTLS for IMAP.")],
        (Trouble::Protocol, _) => vec![tr("The name of the server is on the help pages of your provider.")],
        _ => vec![],
    }
}

/// The card of the step somebody is at. It goes along to the next one, and becomes what comes of it all.
pub(super) const STEP: &str = "step";
pub(super) type Button = (Option<char>, &'static str, Kind, Act);

impl List<'_, '_, '_> {
    pub(super) fn gap(&mut self, h: f32) {
        self.a.cut_top(h);
    }
    /// Room for something in a card that is painted already.
    fn room(&mut self, h: f32) -> Option<Rect> {
        let r = self.a.cut_top(h);
        (!self.dry).then_some(r)
    }
    /// As many lines as it takes.
    pub(super) fn lines(&mut self, s: &str, size: f32, weight: u16, color: Color) {
        let h = self.ui.p.height(s, size, weight, self.a.w).ceil();
        self.groups.said.push(s.into());
        let r = self.a.cut_top(h);
        if !self.dry {
            let style = smooth_compose::TextStyle { wrap: true, ..Ui::style(size, weight, color, smooth_compose::Align::Left) };
            self.ui.part(("lines", s), r, |ui| ui.p.text(s, rect(r.x, r.y, r.w, r.h + 1.0), style));
        }
    }
    /// A card as tall as what is in it. `key`: what it is about.
    pub(super) fn block(&mut self, key: &str, (dx, dy): (f32, f32), fill: Color, f: impl Fn(&mut List)) {
        let (h, said) = self.trial(self.a.w - 2.0 * dx, &f);
        self.groups.said.extend(said);
        let r = self.a.cut_top(h + 2.0 * dy);
        if !self.dry {
            self.ui.row_card(key, r, ROW_RADIUS, fill);
            if key == STEP {
                // When it grows out of sight, the list follows it.
                self.ui.out.about = Some(r);
            }
            f(&mut List { ui: self.ui, a: r.inset(dx, dy), dry: false, groups: Groups::default(), of: None });
        }
    }
    /// One after the other, in a second line if they are too long for one.
    pub(super) fn buttons(&mut self, detail: &str, all: Vec<Button>) {
        const H: f32 = 34.0;
        let mut row = self.a.cut_top(H);
        let left = row.x;
        for (i, (glyph, label, kind, act)) in all.into_iter().enumerate() {
            let w = self.ui.p.measure(label, 13.0, 600) + if glyph.is_some() { 54.0 } else { 34.0 };
            if row.x > left && w > row.w {
                self.gap(8.0);
                row = self.a.cut_top(H);
            }
            let r = row.cut_left(w);
            row.cut_left(8.0);
            if !self.dry {
                let s = self.ui.button(r, glyph, label, kind, act);
                if i == 0 {
                    s.detail = detail.into();
                }
            }
        }
    }
    pub(super) fn hint(&mut self, glyph: char, color: Color, s: &str) {
        let dim = self.ui.c.dim;
        let h = self.ui.p.height(s, 12.5, 400, self.a.w - 26.0).ceil();
        let r = self.a.cut_top(h);
        if !self.dry {
            self.ui.part(("hint", s), r, |ui| {
                let style = smooth_compose::TextStyle { wrap: true, ..Ui::style(12.5, 400, dim, smooth_compose::Align::Left) };
                ui.p.text(s, rect(r.x + 26.0, r.y, r.w - 26.0, r.h + 1.0), style);
                ui.p.icon(glyph, rect(r.x, r.y, 16.0, 17.0), 14.0, color);
            });
        }
    }
    /// Folded away inside a step: a few facts, each on its own. Without any there is nothing to open.
    pub(super) fn facts(&mut self, key: &'static str, title: &str, all: Vec<&'static str>) {
        if !all.is_empty() {
            self.gap(12.0);
            self.aside(key, title, |l| all.iter().for_each(|s| l.fact(Mark::Sign(g::INFO), s)));
        }
    }
    pub(super) fn entry(&mut self, title: &str, w: f32, f: Field, example: &str) {
        let dim = self.ui.c.dim;
        self.lines(title, 12.5, 600, dim);
        self.gap(5.0);
        let r = self.a.cut_top(36.0);
        if !self.dry {
            self.ui.field(rect(r.x, r.y, w.min(r.w), r.h), f, example, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
        self.gap(12.0);
    }
}

pub(super) fn draw(l: &mut List) {
    let (st, c) = (l.ui.st, l.ui.c);
    let accounts = &st.cfg.mail.accounts;
    if !accounts.is_empty() {
        l.section(tr("Your mailboxes"));
        let names = boxes::names(accounts);
        for (a, name) in accounts.iter().zip(&names) {
            account(l, a, (accounts.len() > 1).then_some(name), st.mail.get(&a.user));
        }
    }
    if let Some(e) = st.mail_error {
        l.gap(6.0);
        l.hint(g::INFO, c.bad, tr(e));
    }
    l.section(if accounts.is_empty() { tr("Your mailboxes") } else { tr("Add a mailbox") });
    l.button(if accounts.is_empty() { tr("Connect a mailbox") } else { tr("Another mailbox") }, "Gmail, iCloud, Yahoo, Orange, Free…", tr("Connect"), Act::Post(Post::Begin));
    let (on, put) = super::settings::on_the_bar(st, Island::Mail);
    l.switch(tr("Mail on the bar"), tr("How many are unread and who wrote last. A click opens your inbox."), on, put);
    if !accounts.is_empty() {
        sorting(l);
    }
    l.section(tr("Login codes and links"));
    l.toggle(tr("Show the login codes and links you receive"), tr("One click copies the code of a mail, or opens the link that signs you in or confirms your address."), st.cfg.alerts.codes, |c| {
        c.alerts.codes ^= true
    });
    if st.cfg.alerts.codes {
        l.toggle(tr("Copy codes as soon as they arrive"), tr("What you copied before stays in the clipboard list"), st.cfg.alerts.copy_codes, |c| c.alerts.copy_codes ^= true);
    }
    l.gap(14.0);
    l.more("mail", tr("What ButterSmooth reads and keeps"), |l| {
        l.fact(
            Mark::Sign(g::MAIL),
            tr("It reads who wrote the last 50 mails of each mailbox and their subjects, straight from your provider. It only looks into new ones, and those of the last hour, for a login code or link."),
        );
        if st.cfg.mail.sort {
            l.fact(
                Mark::Sign(g::FOLDER),
                tr("With Gmail, the sorting is that of Google. Everywhere else ButterSmooth sorts on this PC, by what each mail says about itself, and sends nothing to anyone. The spam folder is only read when you open it."),
            );
        }
        if st.cfg.alerts.codes {
            l.fact(Mark::Sign(g::LINK), tr("A link to sign in or confirm is only opened when you click it, and you always see where it leads."));
            l.fact(Mark::Sign(g::REFRESH), tr("While you are using this PC, Gmail is asked every few seconds whether a new mail has come, as it can be late to say so itself."));
        }
        l.fact(Mark::Sign(g::HIDE), tr("Your mails are never written to this PC. Pictures from the internet are not loaded, so the sender does not learn that you read it."));
        l.fact(Mark::Sign(g::CHECK), tr("Nothing changes in your mailbox by itself: a mail is marked, archived or deleted only when you click for it."));
        l.fact(Mark::Sign(g::KEY), tr("Your password stays in Windows Credential Manager, on this PC."));
    });
}

/// The main ones apart from all others, whether the bar speaks of those, and whom somebody wants among the main ones.
fn sorting(l: &mut List) {
    let m = &l.ui.st.cfg.mail;
    l.section(tr("Sorting"));
    l.toggle(tr("Sort the mails"), tr("What people write comes first. The rest is kept apart, one click away."), m.sort, |c| c.mail.sort ^= true);
    if !m.sort {
        return;
    }
    l.toggle(tr("Count the others on the bar too"), tr("Otherwise the bar only speaks of the main ones"), m.count_all, |c| c.mail.count_all ^= true);
    if m.main.is_empty() {
        return;
    }
    l.more("always", tr("Always in Main"), |l| {
        let c = l.ui.c;
        for address in &l.ui.st.cfg.mail.main {
            let Some(r) = l.room(32.0) else { continue };
            let b = rect(r.right() - 32.0, r.y, 32.0, 32.0);
            l.ui.part(("always", address), r, |ui| ui.text(address, rect(r.x, r.y, r.w - 42.0, r.h), 13.0, 400, c.text));
            let s = l.ui.icon_button(b, g::CLOSE, tr("Remove"), Act::Post(Post::Main(address.clone(), false)));
            s.detail.clone_from(address);
        }
    });
}

/// A mailbox in the list: whose it is, how it is doing, and what can be done about it.
/// `name`: what it is called, if there are others.
fn account(l: &mut List, a: &Mailbox, name: Option<&String>, status: Option<&Status>) {
    let c = l.ui.c;
    let (user, m) = (a.user.as_str(), services::of_mail(&a.server));
    let naming = name.is_some() && l.ui.st.post.naming.as_deref() == Some(user);
    let (label, colour) = match status {
        None => (tr("Paused"), c.faint),
        Some(Status::Connecting) => (tr("Connecting…"), c.dim),
        Some(Status::Connected) => (tr("Connected"), c.good),
        Some(Status::Offline) => (tr("No connection, trying again"), c.warn),
        Some(Status::BridgeDown) => (tr("Proton Mail Bridge is not running"), c.warn),
        Some(Status::Confirm(_)) => (tr("One step left: check the certificate"), c.warn),
        Some(Status::ChangedCertificate) => (tr("Connection stopped: the certificate has changed"), c.bad),
        Some(Status::Rejected) => (tr("Address or password refused"), c.bad),
        Some(Status::AppPassword) => (tr("Your provider wants an app password"), c.bad),
        Some(Status::ImapOff) => (tr("This mailbox does not let other programs in"), c.bad),
        Some(Status::Credential) => (tr("The password is gone"), c.bad),
        Some(Status::Protocol) => (tr("Unexpected answer from the server"), c.bad),
    };
    let Some(all) = l.slot(user, ROW_HIGH + if naming { NAMING } else { 0.0 }) else { return };
    let r = rect(all.x, all.y, all.w, ROW_HIGH);
    let scope = l.ui.enter(user);
    let mut q = r.inset(ROW_PAD, 0.0);
    let face = q.cut_left(28.0).center(28.0, 28.0);
    q.cut_left(14.0);
    let mut button = |l: &mut List, label: &str, kind: Kind, act: Act| {
        let w = l.ui.p.measure(label, 13.0, 600) + 28.0;
        l.ui.button(q.cut_right(w).center(w, 32.0), None, label, kind, act).detail = user.into();
        q.cut_right(6.0);
    };
    // Without a network there is nothing that somebody could repair here.
    let settled = matches!(status, None | Some(Status::Connecting | Status::Connected | Status::Offline));
    if !settled {
        button(l, if matches!(status, Some(Status::Confirm(_))) { tr("Continue") } else { tr("Fix") }, Kind::Primary, Act::Post(Post::Fix(user.into())));
    }
    button(l, tr("Disconnect"), if settled { Kind::Normal } else { Kind::Quiet }, Act::DisconnectMail(user.into()));
    if let Some(name) = name {
        let label = tr("Name and colour");
        let s = l.ui.icon_button(q.cut_right(32.0).center(32.0, 32.0), g::EDIT, label, Act::Post(Post::Name(user.into())));
        (s.role, s.tip, s.detail) = (Role::Fold(naming), Some(label.into()), name.clone());
    }
    q.cut_right(8.0);
    l.ui.begin("account", rect(face.x, r.y, q.right() - face.x, r.h));
    services::draw(l.ui, m, face);
    l.ui.p.clip(q);
    match name {
        Some(name) => {
            stamp(l.ui, a.colour, q.x + 4.0, r.y + 20.0);
            l.ui.text(name, rect(q.x + 15.0, r.y + 9.0, q.w - 15.0, 20.0), 13.5, 600, c.text);
        }
        None => l.ui.text(user, rect(q.x, r.y + 9.0, q.w, 20.0), 13.5, 400, c.text),
    }
    l.ui.p.circle(q.x + 3.5, r.y + 38.0, 3.5, colour);
    // With a name above it, this is where the address goes. What is wrong needs the room more.
    let label = if name.is_some() && settled { format!("{label} · {user}") } else { label.into() };
    l.ui.text(&label, rect(q.x + 15.0, r.y + 29.0, q.w - 15.0, 18.0), 12.0, 400, c.dim);
    l.ui.p.unclip();
    l.ui.end();
    if naming {
        l.ui.out.opened = Some(all);
        let mut q = rect(all.x + ROW_PAD + 42.0, r.bottom(), all.w - 2.0 * ROW_PAD - 42.0, 36.0);
        // As many as there are mailboxes, but never only one or two to choose from.
        let many = if l.ui.st.cfg.mail.accounts.len() > boxes::COLOURS as usize { 2 * boxes::COLOURS } else { boxes::COLOURS };
        let own = q.cut_right(many as f32 * PAINT);
        q.cut_right(14.0);
        l.ui.field(q, Field::MailName, tr("Name"), None, 13.0);
        if let Some(s) = l.ui.out.spots.last_mut() {
            s.detail = user.into();
        }
        for n in 1..=many {
            let at = rect(own.x + (n - 1) as f32 * PAINT, own.cy() - PAINT / 2.0, PAINT, PAINT);
            if n == a.colour {
                l.ui.light("colour", own, at, PAINT / 2.0, c.picked());
            }
            l.ui.part(("colour", n), at.center(16.0, 16.0), |ui| stamp_of(ui, n, at.cx(), at.cy(), 12.0));
            l.ui.spot(at, &tr("Colour {}").replace("{}", &n.to_string()), PAINT / 2.0, Act::Post(Post::Colour(user.into(), n))).role = Role::Radio(n == a.colour);
        }
    }
    l.ui.leave(scope);
}
/// The room for a name and a colour below a mailbox, and for each colour in it.
const NAMING: f32 = 50.0;
const PAINT: f32 = 30.0;

/// The sign of a mailbox. It is square, because what is round here says that something is new or wrong. It never stands
/// anywhere without a name, so nobody has to tell the colours apart.
pub(super) fn stamp(ui: &Ui, colour: u8, x: f32, y: f32) {
    stamp_of(ui, colour, x, y, 8.0);
}
fn stamp_of(ui: &Ui, colour: u8, x: f32, y: f32, size: f32) {
    let n = colour.max(1) - 1;
    // The accent, which also says that something is new, comes last.
    let own = ui.c.tag((n + 1) % boxes::COLOURS);
    let r = rect(x - size / 2.0, y - size / 2.0, size, size);
    if n < boxes::COLOURS {
        ui.p.fill(r, size * 0.3, own);
    } else {
        ui.p.stroke(r, size * 0.3, size * 0.2, own);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum At {
    Done,
    Now,
    Later,
}
/// The number of a step and its name. In a card or not, they are the same things and keep their place in the line.
pub(super) fn number(ui: &mut Ui, r: Rect, n: usize, title: &str, at: At) {
    let c = ui.c;
    let mut q = r;
    let dot = q.cut_left(26.0).center(26.0, 26.0);
    q.cut_left(12.0);
    let (ground, ink) = match at {
        At::Done => (c.good.alpha(0.18), c.good),
        At::Now => (c.accent, c.on_accent),
        At::Later => (c.track, c.dim),
    };
    ui.plate(("dot", n), dot, 13.0, ground);
    ui.part(("number", n), dot, |ui| if at == At::Done { ui.p.icon(g::CHECK, dot, 12.0, ink) } else { ui.center(&n.to_string(), dot, 13.0, 600, ink) });
    ui.part(("step", n), q, |ui| if at == At::Now { ui.text(title, q, 16.0, 600, c.text) } else { ui.text(title, q, 13.5, 400, c.dim) });
}

/// How it went, large.
pub(super) fn verdict(ui: &mut Ui, mut r: Rect, glyph: char, colour: Color, title: &str, sub: &str) {
    let c = ui.c;
    let dot = r.cut_left(48.0);
    r.cut_left(16.0);
    ui.plate("verdict", dot, 24.0, colour.alpha(0.16));
    ui.part("sign", dot, |ui| ui.p.icon(glyph, dot, 20.0, colour));
    ui.part("verdict", r, |ui| {
        ui.text(title, if sub.is_empty() { r } else { rect(r.x, r.y + 2.0, r.w, 24.0) }, 17.0, 600, c.text);
        ui.text(sub, rect(r.x, r.y + 27.0, r.w, 18.0), 12.5, 400, c.dim);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Mailbox;
    use smooth_core::guide::Guide;

    #[test]
    fn the_guide_follows_the_connection() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None, text: 1.0 };
        let mut st = State::new(Default::default(), look);
        assert_eq!(stand(&st), Stand::Steps);
        st.guide = Some(Guide::new(Provider::Proton));
        assert_eq!(stand(&st), Stand::Steps);
        let account = Mailbox { user: "a@proton.me".into(), server: "127.0.0.1:1143".into(), enabled: true, ..Default::default() };
        st.guide = Some(Guide::resume(&account));
        st.cfg.mail.accounts.push(account.clone());
        assert_eq!(stand(&st), Stand::Waiting);
        let mut on = |s: Status| {
            st.mail.insert(account.user.clone(), s);
            format!("{:?}", stand(&st))
        };
        assert_eq!(on(Status::Connecting), "Waiting");
        assert_eq!(on(Status::Confirm("AB".into())), "Check(\"AB\")");
        assert_eq!(on(Status::BridgeDown), "Trouble(BridgeDown)");
        assert_eq!(on(Status::ChangedCertificate), "Trouble(ChangedCertificate)");
        assert_eq!(on(Status::Connected), "Done");
        // Somebody else's trouble is not that of the mailbox in the guide.
        st.mail.clear();
        st.mail.insert("b@proton.me".into(), Status::Rejected);
        assert_eq!(stand(&st), Stand::Waiting);
    }
    #[test]
    fn everything_that_goes_wrong_is_explained() {
        for p in Provider::ALL {
            for s in [Status::Offline, Status::BridgeDown, Status::ChangedCertificate, Status::Rejected, Status::AppPassword, Status::ImapOff, Status::Credential, Status::Protocol] {
                let (title, text) = complaint(p, trouble(&s).unwrap());
                assert!(!title.is_empty() && !text.is_empty(), "{p:?} {:?}", trouble(&s));
            }
        }
    }
}
