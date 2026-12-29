// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Connecting a mailbox step by step: which steps there are, which page of the provider each one opens,
//! what may be sent to a server at all, and where each thing that goes wrong leads back to.
use crate::{boxes, config::Mailbox, mail, mime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Gmail,
    Icloud,
    Proton,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Whose mailbox it is. For most, everything else is asked for here too.
    Address,
    /// A password made for one program: sign in, name it, copy it.
    AppPassword,
    /// A second step when signing in, without which there are no app passwords. Nobody is led through it who has it already.
    TwoStep,
    /// What Proton asks for before anything else makes sense.
    Plan,
    Bridge,
    SignIn,
    Certificate,
}

/// What an address needs next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// It is not finished yet.
    Nothing,
    /// This provider has a way of its own.
    Way(Provider),
    /// The server is known, so the password is all that is missing.
    Password,
    /// A domain of somebody's own: who takes its mail can be looked up.
    Look,
    /// Nobody known does, so the server has to be named.
    Server,
    Microsoft,
}

/// What stands in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Address,
    /// The address belongs to somebody else's guide.
    OtherProvider,
    NotIcloud,
    Microsoft,
    Server,
    Port,
    NoPassword,
    /// Google's have 16 letters. Anything else is probably the real one, which nobody should get.
    NotAppPassword,
    /// The server wants one, and was given another password.
    AppPassword,
    /// No other program may read this mailbox yet.
    ImapOff,
    Already,
    NotSaved,
    Rejected,
    Offline,
    BridgeDown,
    ChangedCertificate,
    Lost,
    Protocol,
}

/// What a file chosen by the user says about the certificate Bridge has shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    Same,
    Different,
    Unreadable,
}

/// Where somebody has got to. There are no secrets in here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guide {
    pub provider: Provider,
    pub step: Step,
    /// The page of this step was opened, so going on is next.
    pub opened: bool,
    pub trouble: Option<Trouble>,
    /// The mailbox that is being connected, or looked after again.
    pub user: Option<String>,
    pub proof: Option<Proof>,
    /// The fingerprint is shown, to be compared by eye.
    pub by_hand: bool,
    /// Who takes the mail of this domain is being looked up.
    pub looking: bool,
    /// What came of that: a server, or nothing.
    pub found: Option<(String, Option<&'static str>)>,
    /// Somebody has gone to turn on 2-step verification, and comes back for the password.
    pub two: bool,
}

impl Provider {
    pub const ALL: [Provider; 4] = [Provider::Gmail, Provider::Icloud, Provider::Proton, Provider::Other];

    pub fn steps(self) -> &'static [Step] {
        match self {
            Self::Gmail | Self::Icloud => &[Step::Address, Step::AppPassword],
            Self::Proton => &[Step::Address, Step::Plan, Step::Bridge, Step::SignIn, Step::Certificate],
            Self::Other => &[Step::Address],
        }
    }
    /// Whose guide an address belongs to.
    pub fn of(address: &str) -> Self {
        Self::at(mail::guess(address))
    }
    pub fn at(server: &str) -> Self {
        match server {
            "imap.gmail.com" => Self::Gmail,
            "imap.mail.me.com" => Self::Icloud,
            _ if mail::bridge_port(server).is_some() => Self::Proton,
            _ => Self::Other,
        }
    }
    /// The page where a step is done. None has a language in it, so everybody gets their own.
    pub fn page(self, step: Step) -> Option<&'static str> {
        Some(match (self, step) {
            (Self::Gmail, Step::TwoStep) => "https://myaccount.google.com/signinoptions/two-step-verification",
            (Self::Gmail, Step::AppPassword) => "https://myaccount.google.com/apppasswords",
            (Self::Icloud, Step::TwoStep | Step::AppPassword) => "https://account.apple.com/",
            (Self::Proton, Step::Plan) => "https://proton.me/mail/bridge",
            (Self::Proton, Step::Bridge) => "https://proton.me/mail/download#bridge",
            _ => return None,
        })
    }
    /// What the provider itself says about a step.
    pub fn help(self, step: Step) -> Option<&'static str> {
        Some(match (self, step) {
            (Self::Gmail, Step::TwoStep) => "https://support.google.com/accounts/answer/185839",
            (Self::Gmail, _) => "https://support.google.com/accounts/answer/185833",
            (Self::Icloud, Step::TwoStep) => "https://support.apple.com/102660",
            (Self::Icloud, Step::AppPassword) => "https://support.apple.com/102654",
            (Self::Proton, Step::Bridge) => "https://proton.me/support/protonmail-bridge-install",
            (Self::Proton, Step::Certificate) => "https://proton.me/support/comprehensive-guide-to-bridge-settings",
            _ => return None,
        })
    }
}

impl Trouble {
    /// The step where it is put right.
    pub fn step(self, provider: Provider) -> Step {
        match (self, provider) {
            (Self::Microsoft | Self::Address | Self::OtherProvider | Self::Already, _) => Step::Address,
            (_, Provider::Gmail | Provider::Icloud) => Step::AppPassword,
            (Self::BridgeDown, Provider::Proton) => Step::Bridge,
            (Self::ChangedCertificate, Provider::Proton) => Step::Certificate,
            (_, Provider::Proton) => Step::SignIn,
            (_, Provider::Other) => Step::Address,
        }
    }
    /// ButterSmooth keeps trying by itself.
    pub fn passes(self) -> bool {
        matches!(self, Self::Offline | Self::BridgeDown)
    }
}

impl Guide {
    pub fn new(provider: Provider) -> Self {
        Self::at(provider, provider.steps()[0])
    }
    fn at(provider: Provider, step: Step) -> Self {
        Self { provider, step, opened: false, trouble: None, user: None, proof: None, by_hand: false, looking: false, found: None, two: false }
    }
    /// Look after a mailbox that is there already.
    pub fn resume(account: &Mailbox) -> Self {
        let provider = Provider::at(&account.server);
        let step = match provider {
            Provider::Gmail | Provider::Icloud => Step::AppPassword,
            Provider::Proton => Step::SignIn,
            Provider::Other => Step::Address,
        };
        Self { user: Some(account.user.clone()), ..Self::at(provider, step) }
    }
    /// Which step this is, counted from one, and how many there are.
    pub fn place(&self) -> (usize, usize) {
        let steps = self.provider.steps();
        (steps.iter().position(|s| *s == self.step).map_or(1, |i| i + 1), steps.len())
    }
    pub fn go(&mut self, step: Step) {
        let to = if self.provider.steps().contains(&step) { step } else { *self.provider.steps().last().unwrap() };
        *self = Self { found: self.found.take(), ..Self::at(self.provider, to) };
    }
    /// The step before, or nothing: back to the choice.
    pub fn back(&self) -> Option<Step> {
        self.place().0.checked_sub(2).map(|i| self.provider.steps()[i])
    }
    pub fn next(&self) -> Option<Step> {
        self.provider.steps().get(self.place().0).copied()
    }
    /// The server that is known for an address, by its domain or because it was looked up.
    pub fn server(&self, user: &str) -> &'static str {
        match mail::guess(user) {
            "" => self.found.as_ref().filter(|f| f.0 == mail::domain(user)).and_then(|f| f.1).unwrap_or(""),
            known => known,
        }
    }
    pub fn asks(&self, user: &str) -> Ask {
        let user = user.trim();
        let server = self.server(user);
        let domain = mail::domain(user);
        // Somebody is still typing as long as it has no ending.
        let whole = mail::address(user) && domain.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && !name.ends_with('.') && end.len() > 1);
        match Provider::at(server) {
            _ if !whole => Ask::Nothing,
            _ if mail::microsoft(user, server) => Ask::Microsoft,
            Provider::Other if !server.is_empty() => Ask::Password,
            Provider::Other if self.found.as_ref().is_some_and(|f| f.0 == domain) => Ask::Server,
            Provider::Other => Ask::Look,
            known => Ask::Way(known),
        }
    }
    /// The machines that take the mail of a domain, or none if nobody could be asked.
    pub fn answered(&mut self, domain: &str, exchanges: &[String]) {
        self.looking = false;
        self.found = Some((domain.into(), mail::behind(exchanges)));
    }
}

/// How many letters a password for programs has, both at Google and at Apple.
pub const LETTERS: usize = 16;

/// The letters of a password for programs, if the text is one and nothing else: `abcd efgh ijkl mnop` as Google shows it, also
/// without the spaces, and `abcd-efgh-ijkl-mnop` as Apple does. Anything that was copied while the page is open comes by here,
/// and most of it is none of our business.
pub fn app_password(provider: Provider, text: &str) -> Option<String> {
    let text = text.trim();
    if text.len() > 32 {
        return None;
    }
    let groups: Vec<&str> = match provider {
        Provider::Gmail => text.split([' ', '\u{a0}']).collect(),
        Provider::Icloud => text.split('-').collect(),
        _ => return None,
    };
    let four = groups.len() == 4 && groups.iter().all(|g| g.len() == 4);
    let one = provider == Provider::Gmail && groups.len() == 1 && text.len() == LETTERS;
    ((four || one) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_lowercase()))).then(|| groups.concat())
}
/// The same as somebody types it, letter by letter.
pub fn letters(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace() && *c != '-').collect()
}
/// How the server wants it.
pub fn written(provider: Provider, letters: &str) -> String {
    match provider {
        Provider::Icloud if letters.len() == LETTERS && letters.is_ascii() => letters.as_bytes().chunks(4).map(String::from_utf8_lossy).collect::<Vec<_>>().join("-"),
        _ => letters.into(),
    }
}

/// The mailbox somebody described, if it can be one. Everything is looked at before a password goes anywhere.
/// `server` is a host name for others, a port for Proton, and not looked at otherwise.
pub fn mailbox(provider: Provider, user: &str, server: &str, password: &str, taken: &[Mailbox]) -> Result<Mailbox, Trouble> {
    let (user, server) = (user.trim(), server.trim().to_ascii_lowercase());
    if mail::microsoft(user, if provider == Provider::Other { &server } else { "" }) {
        return Err(Trouble::Microsoft);
    }
    if !mail::address(user) {
        return Err(Trouble::Address);
    }
    let known = mail::guess(user);
    if provider == Provider::Icloud && !known.is_empty() && Provider::at(known) != provider {
        return Err(Trouble::NotIcloud);
    }
    // An address of one's own domain may be anywhere.
    if provider != Provider::Other && !known.is_empty() && Provider::at(known) != provider {
        return Err(Trouble::OtherProvider);
    }
    if taken.iter().any(|m| boxes::same(&m.user, user)) {
        return Err(Trouble::Already);
    }
    let server = match provider {
        Provider::Gmail => "imap.gmail.com".into(),
        Provider::Icloud => "imap.mail.me.com".into(),
        Provider::Proton => format!("127.0.0.1:{}", server.parse::<u16>().ok().filter(|p| *p != 0).ok_or(Trouble::Port)?),
        Provider::Other if server.is_empty() => known.into(),
        Provider::Other => server,
    };
    let account = Mailbox { user: user.into(), server, enabled: true, ..Default::default() };
    if !mail::valid(&account) {
        return Err(Trouble::Server);
    }
    if password.is_empty() {
        return Err(Trouble::NoPassword);
    }
    if matches!(provider, Provider::Gmail | Provider::Icloud) && letters(password).chars().count() != LETTERS {
        return Err(Trouble::NotAppPassword);
    }
    Ok(account)
}

/// The certificate in a file from Bridge, as the bytes a fingerprint is made of. Newer versions write `cert.cer`,
/// older ones `cert.pem` and next to it a private key, which is none of our business.
pub fn certificate(file: &[u8]) -> Option<Vec<u8>> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    let der = match std::str::from_utf8(file) {
        Ok(text) if text.contains("-----BEGIN") => mime::base64(text.split_once(BEGIN)?.1.split_once("-----END CERTIFICATE-----")?.0.as_bytes()),
        _ => file.to_vec(),
    };
    // A sequence that is exactly as long as it says.
    match der.as_slice() {
        [0x30, 0x82, a, b, rest @ ..] if rest.len() == usize::from(*a) << 8 | usize::from(*b) => Some(der),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const APP: &str = "abcd efgh ijkl mnop";

    #[test]
    fn every_step_leads_on_and_back() {
        for p in Provider::ALL {
            let mut g = Guide::new(p);
            assert_eq!(g.back(), None);
            let mut seen = vec![g.step];
            while let Some(s) = g.next() {
                let was = g.step;
                g.go(s);
                assert_eq!(g.back(), Some(was));
                seen.push(s);
            }
            assert_eq!(seen, p.steps());
            assert_eq!(g.place(), (seen.len(), seen.len()));
        }
    }
    #[test]
    fn links_are_official_and_have_no_language() {
        const HOSTS: [&str; 5] = ["myaccount.google.com", "support.google.com", "account.apple.com", "support.apple.com", "proton.me"];
        for p in Provider::ALL {
            for s in p.steps().iter().chain([&Step::TwoStep]) {
                for url in [p.page(*s), p.help(*s)].into_iter().flatten() {
                    let (host, path) = url.strip_prefix("https://").unwrap().split_once('/').unwrap();
                    assert!(HOSTS.contains(&host), "{url}");
                    assert!(!path.contains("hl=") && !path.split('/').any(|x| x.len() == 2 || matches!(x, "en-us" | "fr-fr" | "pl-pl")), "{url}");
                }
            }
        }
        assert!([Step::TwoStep, Step::AppPassword].iter().all(|s| Provider::Gmail.page(*s).is_some() && Provider::Icloud.page(*s).is_some()));
    }
    #[test]
    fn trouble_leads_to_a_step_that_exists() {
        use Trouble::*;
        for t in [
            Address,
            OtherProvider,
            NotIcloud,
            Microsoft,
            Server,
            Port,
            NoPassword,
            NotAppPassword,
            AppPassword,
            ImapOff,
            Already,
            NotSaved,
            Rejected,
            Offline,
            BridgeDown,
            ChangedCertificate,
            Lost,
            Protocol,
        ] {
            for p in Provider::ALL {
                assert!(p.steps().contains(&t.step(p)), "{t:?} {p:?}");
            }
        }
        assert_eq!(Rejected.step(Provider::Gmail), Step::AppPassword);
        assert_eq!(Rejected.step(Provider::Other), Step::Address);
        assert_eq!(Rejected.step(Provider::Proton), Step::SignIn);
        assert_eq!(BridgeDown.step(Provider::Proton), Step::Bridge);
        assert_eq!(ChangedCertificate.step(Provider::Proton), Step::Certificate);
        assert_eq!(Microsoft.step(Provider::Other), Step::Address);
    }
    #[test]
    fn an_address_says_what_it_needs() {
        let mut g = Guide::new(Provider::Other);
        for (a, ask) in [
            ("", Ask::Nothing),
            ("anne", Ask::Nothing),
            ("anne@my", Ask::Nothing),
            ("anne@my.", Ask::Nothing),
            ("anne@gmail.c", Ask::Nothing),
            (" anne@Gmail.com ", Ask::Way(Provider::Gmail)),
            ("anne@me.com", Ask::Way(Provider::Icloud)),
            ("anne@pm.me", Ask::Way(Provider::Proton)),
            ("anne@orange.fr", Ask::Password),
            ("anne@gmx.fr", Ask::Password),
            ("anne@hotmail.fr", Ask::Microsoft),
            ("anne@my.example", Ask::Look),
        ] {
            assert_eq!(g.asks(a), ask, "{a}");
        }
        let mut found = |mx: &str| {
            g.answered("my.example", &[mx.into()]);
            (g.asks("anne@My.example"), g.server("anne@my.example"), g.asks("anne@other.example"))
        };
        assert_eq!(found("aspmx.l.google.com"), (Ask::Way(Provider::Gmail), "imap.gmail.com", Ask::Look));
        assert_eq!(found("mx1.ovh.net"), (Ask::Password, "ssl0.ovh.net", Ask::Look));
        assert_eq!(found("x.mail.protection.outlook.com").0, Ask::Microsoft);
        assert_eq!(found("mx.my.example"), (Ask::Server, "", Ask::Look));
    }
    #[test]
    fn only_a_password_for_programs_is_taken() {
        let of = |p, s: &str| app_password(p, s);
        for s in ["abcd efgh ijkl mnop", "abcd\u{a0}efgh\u{a0}ijkl\u{a0}mnop", "abcdefghijklmnop", " abcd efgh ijkl mnop\r\n"] {
            assert_eq!(of(Provider::Gmail, s).as_deref(), Some("abcdefghijklmnop"), "{s:?}");
        }
        assert_eq!(of(Provider::Icloud, "abcd-efgh-ijkl-mnop").as_deref(), Some("abcdefghijklmnop"));
        for s in [
            "",
            "abcd",
            "abcd efgh ijkl mno",
            "abcd efgh ijkl mnop q",
            "abcd efgh ijkl mn0p",
            "Abcd efgh ijkl mnop",
            "abcde fgh ijkl mnop",
            "abcd-efgh-ijkl-mnop",
            "abcd  efgh ijkl mnop",
            "internationalize",
        ] {
            // One long word is the one thing that cannot be told apart.
            assert_eq!(of(Provider::Gmail, s).is_some(), s == "internationalize", "{s:?}");
        }
        for s in ["abcd efgh ijkl mnop", "abcdefghijklmnop", "abcd-efgh-ijkl-mno1"] {
            assert_eq!(of(Provider::Icloud, s), None, "{s:?}");
        }
        assert_eq!(of(Provider::Other, "abcdefghijklmnop"), None);
        assert_eq!(written(Provider::Icloud, &letters("abcd-efgh ijkl-mnop")), "abcd-efgh-ijkl-mnop");
        assert_eq!(written(Provider::Gmail, "abcdefghijklmnop"), "abcdefghijklmnop");
    }
    #[test]
    fn a_mailbox_is_checked_before_anything_is_sent() {
        use Provider::*;
        let of = |p, user, server, password| mailbox(p, user, server, password, &[]);
        let server = |r: Result<Mailbox, Trouble>| r.unwrap().server;
        assert_eq!(server(of(Gmail, " a@gmail.com ", "", APP)), "imap.gmail.com");
        assert_eq!(server(of(Gmail, "a@my.example", "evil.example", APP)), "imap.gmail.com");
        assert_eq!(of(Gmail, "a@gmail.com", "", "my real password"), Err(Trouble::NotAppPassword));
        assert_eq!(of(Gmail, "a@icloud.com", "", APP), Err(Trouble::OtherProvider));
        assert_eq!(server(of(Icloud, "a@me.com", "", "abcd-efgh-ijkl-mnop")), "imap.mail.me.com");
        assert_eq!(server(of(Icloud, "a@my.example", "", APP)), "imap.mail.me.com");
        assert_eq!(of(Icloud, "a@gmail.com", "", "x"), Err(Trouble::NotIcloud));
        assert_eq!(of(Icloud, "a@me.com", "", "my real password"), Err(Trouble::NotAppPassword));
        assert_eq!(server(of(Proton, "a@my.example", "1144", "x")), "127.0.0.1:1144");
        for port in ["", "0", "70000", "127.0.0.1:1143"] {
            assert_eq!(of(Proton, "a@pm.me", port, "x"), Err(Trouble::Port));
        }
        assert_eq!(server(of(Other, "a@free.fr", "", "x")), "imap.free.fr");
        assert_eq!(of(Other, "a@my.example", "", "x"), Err(Trouble::Server));
        assert_eq!(of(Other, "a@my.example", "Outlook.Office365.com", "x"), Err(Trouble::Microsoft));
        assert_eq!(of(Other, "a@my.example", "imap.my.example", ""), Err(Trouble::NoPassword));
        assert_eq!(of(Gmail, "a b@gmail.com", "", APP), Err(Trouble::Address));
        let taken = [of(Gmail, "a@gmail.com", "", APP).unwrap()];
        assert_eq!(mailbox(Gmail, "A@gmail.com", "", APP, &taken), Err(Trouble::Already));
        assert_eq!(Guide::resume(&taken[0]).provider, Gmail);
    }
    #[test]
    fn a_certificate_is_found_in_what_bridge_writes() {
        let mut der = vec![0x30, 0x82, 1, 4];
        der.extend([7; 260]);
        assert_eq!(certificate(&der), Some(der.clone()));
        // `MIIBBAcHB…`: the same bytes in letters, broken into lines.
        let body: String = std::iter::once("MIIBBAcH".to_string()).chain((0..86).map(|_| "BwcH".to_string())).collect::<Vec<_>>().concat();
        assert_eq!(body.len(), 352);
        let pem = format!("-----BEGIN CERTIFICATE-----\r\n{}\r\n{}\r\n-----END CERTIFICATE-----\r\n", &body[..64], &body[64..]);
        assert_eq!(certificate(pem.as_bytes()), Some(der.clone()));
        assert_eq!(certificate(b"-----BEGIN RSA PRIVATE KEY-----\nMIIB\n-----END RSA PRIVATE KEY-----"), None);
        for bad in [&b""[..], b"hello", &der[..100], &[0x30, 0x82]] {
            assert_eq!(certificate(bad), None);
        }
    }
}
