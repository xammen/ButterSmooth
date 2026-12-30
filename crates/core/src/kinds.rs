// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What sort of mail one is: something from somebody, or advertising, news of a network, a receipt. Google has sorted already, and
//! then that counts. For all others this looks at what a message says about itself, on this PC and nowhere else.
//! A mistake to one side is small and to the other it is not: advertising among the main ones is a nuisance, a friend among the
//! advertising is a mail nobody reads. In doubt it is a main one.
use crate::letter;
use crate::mail::domain;
use crate::mime;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    #[default]
    Main,
    Promotions,
    /// Networks, and the lists on which many write to many.
    Social,
    /// Receipts, parcels, reports: written by a machine, about something of one's own.
    Updates,
    /// A folder of its own on the server. Nothing is ever sorted into it here.
    Junk,
}
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Main, Kind::Promotions, Kind::Social, Kind::Updates, Kind::Junk];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Main => "Main",
            Kind::Promotions => "Promotions",
            Kind::Social => "Social",
            Kind::Updates => "Updates",
            Kind::Junk => "Spam",
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
}

/// What is asked for in the list, so that `guess` has something to go by.
pub const FIELDS: &str = "FROM SUBJECT MESSAGE-ID TO CC IN-REPLY-TO REFERENCES LIST-ID LIST-POST LIST-UNSUBSCRIBE LIST-UNSUBSCRIBE-POST PRECEDENCE AUTO-SUBMITTED FEEDBACK-ID";

/// How Google names its own sorting, in the words of its search field. `primary` is not among them: for some mailboxes it finds
/// nothing at all. What is in none of these is a main one.
pub const GOOGLES: [(Kind, &str); 3] = [(Kind::Promotions, "category:promotions"), (Kind::Social, "category:social OR category:forums"), (Kind::Updates, "category:updates")];
/// The question for all mails of one sort. The main ones are those in none of the others, as above.
pub fn all_of(kind: Kind) -> &'static str {
    match GOOGLES.iter().find(|g| g.0 == kind) {
        Some(g) => g.1,
        None => "-category:promotions -category:social -category:forums -category:updates",
    }
}

/// What is known about the way Google sorts one mailbox. Both connections to it share this, and it outlives them.
#[derive(Clone, Debug, Default)]
pub struct Sorting(Arc<AtomicU8>);
impl Sorting {
    const SORTS: u8 = 1;
    const NOTHING: u8 = 2;
    const SILENT: u8 = 3;
    const REFUSES: u8 = 4;
    fn is(&self, what: u8) -> bool {
        self.0.load(Ordering::Relaxed) == what
    }
    /// Something in this mailbox has been sorted.
    pub fn counts(&self) -> bool {
        self.is(Self::SORTS)
    }
    pub fn refuses(&self) -> bool {
        self.is(Self::REFUSES)
    }
    pub fn found(&self, some: bool) {
        self.0.store(if some { Self::SORTS } else { Self::NOTHING }, Ordering::Relaxed);
    }
    /// As if nobody had asked yet.
    pub fn forget(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
    pub fn refused(&self) {
        self.0.store(Self::REFUSES, Ordering::Relaxed);
    }
    /// It never answered. That may have been the line, but not twice in a row.
    pub fn silent(&self) {
        let twice = self.is(Self::SILENT);
        self.0.store(if twice { Self::REFUSES } else { Self::SILENT }, Ordering::Relaxed);
    }
}

const NETWORKS: [&str; 26] = [
    "facebookmail.com",
    "facebook.com",
    "instagram.com",
    "threads.net",
    "linkedin.com",
    "twitter.com",
    "x.com",
    "bsky.app",
    "mastodon.social",
    "tiktok.com",
    "pinterest.com",
    "reddit.com",
    "redditmail.com",
    "discord.com",
    "discordapp.com",
    "snapchat.com",
    "nextdoor.com",
    "nextdoor.fr",
    "meetup.com",
    "strava.com",
    "vk.com",
    "xing.com",
    "tumblr.com",
    "quora.com",
    "youtube.com",
    "twitch.tv",
];
/// Where people have their mailboxes, and no company writes from.
const PEOPLE: [&str; 38] = [
    "gmail.com",
    "googlemail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "outlook.com",
    "outlook.fr",
    "hotmail.com",
    "hotmail.fr",
    "live.com",
    "live.fr",
    "msn.com",
    "yahoo.com",
    "yahoo.fr",
    "yahoo.co.uk",
    "yahoo.de",
    "yahoo.it",
    "yahoo.es",
    "ymail.com",
    "proton.me",
    "protonmail.com",
    "pm.me",
    "fastmail.com",
    "aol.com",
    "gmx.de",
    "gmx.net",
    "gmx.com",
    "gmx.fr",
    "web.de",
    "free.fr",
    "orange.fr",
    "wanadoo.fr",
    "sfr.fr",
    "neuf.fr",
    "laposte.net",
    "bbox.fr",
    "mail.ru",
    "qq.com",
];
/// Who writes about something of one's own, by the words in front of the @.
const DESKS: [&str; 58] = [
    "account",
    "accounts",
    "alert",
    "alerts",
    "auth",
    "billing",
    "booking",
    "bookings",
    "calendar",
    "commande",
    "commandes",
    "compte",
    "confirm",
    "confirmation",
    "delivery",
    "facturation",
    "facture",
    "factures",
    "invoice",
    "invoices",
    "konto",
    "livraison",
    "login",
    "notification",
    "notifications",
    "notify",
    "order",
    "orders",
    "password",
    "payment",
    "payments",
    "paiement",
    "receipt",
    "receipts",
    "rechnung",
    "reservation",
    "reservations",
    "securite",
    "security",
    "shipment",
    "shipping",
    "sicherheit",
    "statement",
    "statements",
    "suivi",
    "support",
    "ticket",
    "tickets",
    "tracking",
    "verification",
    "verify",
    "versand",
    "bestellung",
    "ordini",
    "pedidos",
    "seguridad",
    "sicurezza",
    "zamowienia",
];
/// The same by what it is about. Whole phrases, as "order" alone is what every shop shouts.
const MATTERS: [&str; 62] = [
    "your order",
    "order confirm",
    "your receipt",
    "receipt for",
    "receipt from",
    "invoice",
    "your payment",
    "payment received",
    "your booking",
    "booking confirm",
    "your parcel",
    "your package",
    "has shipped",
    "out for delivery",
    "your statement",
    "password",
    "security alert",
    "new sign-in",
    "new login",
    "verification code",
    "login code",
    "verify your",
    "votre commande",
    "votre facture",
    "votre reçu",
    "votre paiement",
    "votre colis",
    "votre relevé",
    "votre réservation",
    "votre billet",
    "votre livraison",
    "mot de passe",
    "nouvelle connexion",
    "code de connexion",
    "code de vérification",
    "deine bestellung",
    "ihre bestellung",
    "bestellbestätigung",
    "rechnung",
    "deine sendung",
    "ihre sendung",
    "ihr paket",
    "dein paket",
    "passwort",
    "sicherheitshinweis",
    "tu pedido",
    "su pedido",
    "factura",
    "contraseña",
    "il tuo ordine",
    "fattura",
    "twoje zamówienie",
    "faktura",
    "hasło",
    "seu pedido",
    "fatura",
    "senha",
    "ваш заказ",
    "пароль",
    "订单",
    "发票",
    "验证码",
];

fn within(domain: &str, houses: &[&str]) -> bool {
    houses.iter().any(|h| domain.strip_suffix(h).is_some_and(|rest| rest.is_empty() || rest.ends_with('.')))
}
/// The words of a header, no longer than any honest one is. A stranger writes them.
fn said<'a>(headers: &'a str, name: &str) -> &'a str {
    mime::prefix(mime::header(headers, name).trim(), 8 * 1024)
}

/// What a message says it is. `own`: the address of this mailbox.
pub fn guess(headers: &str, own: &str) -> Kind {
    let (_, from) = letter::sender(mime::header(headers, "from"));
    let (from, own) = (from.to_lowercase(), own.trim().to_lowercase());
    if from.is_empty() || from == own {
        return Kind::Main;
    }
    let has = |name: &str| !said(headers, name).is_empty();
    let low = |name: &str| said(headers, name).to_lowercase();
    let (by_itself, precedence) = (low("auto-submitted"), low("precedence"));
    // Somebody is away, or their mail program says that it has been read.
    if by_itself.starts_with("auto-replied") {
        return Kind::Main;
    }
    let machine = by_itself.starts_with("auto-");
    let (list, leaves) = (has("list-id"), has("list-unsubscribe"));
    let bulk = list || leaves || has("feedback-id") || ["bulk", "list", "junk"].contains(&precedence.as_str());
    if !bulk && !machine {
        return Kind::Main;
    }
    let house = domain(&from);
    let desk = from.split('@').next().unwrap_or("").split(|c: char| !c.is_alphanumeric()).any(|w| DESKS.contains(&w));
    let subject = mime::subject(said(headers, "subject")).to_lowercase();
    // Whoever takes something off the price sells something.
    let matter = desk || !subject.contains('%') && MATTERS.iter().any(|m| subject.contains(m));
    if within(&house, &NETWORKS) {
        let safety = matter && !from.starts_with("notif");
        return if safety { Kind::Updates } else { Kind::Social };
    }
    if desk {
        return Kind::Updates;
    }
    let answer = has("in-reply-to") || has("references");
    let me = || !own.is_empty() && (low("to").contains(&own) || low("cc").contains(&own));
    // Many write to many: whoever may answer to all of them, and is not only asked to click once to be rid of it.
    if list && (precedence == "list" || has("list-post") && !low("list-post").starts_with("no")) && !has("list-unsubscribe-post") {
        return if answer && me() { Kind::Main } else { Kind::Social };
    }
    if within(&house, &PEOPLE) {
        return Kind::Main;
    }
    match () {
        _ if matter => Kind::Updates,
        _ if answer => Kind::Main,
        _ if leaves => Kind::Promotions,
        _ => Kind::Updates,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "camille@exemple.fr";
    fn of(from: &str, subject: &str, rest: &str) -> Kind {
        guess(&format!("From: {from}\r\nTo: Camille <Camille@exemple.fr>\r\nSubject: {subject}\r\n{rest}"), ME)
    }
    const LEAVE: &str = "List-Unsubscribe: <https://x.example/u>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n";

    #[test]
    fn people_are_always_among_the_main_ones() {
        assert_eq!(of("Anne <anne@gmail.com>", "50 % on everything", ""), Kind::Main);
        assert_eq!(of("Anne <anne@gmail.com>", "Newsletter", LEAVE), Kind::Main);
        assert_eq!(of("Anne <anne@boutique.example>", "Re: Your order", ""), Kind::Main);
        // An answer to something, even if a program for customers sends it.
        for h in ["In-Reply-To: <1@exemple.fr>\r\n", "References: <1@exemple.fr>\r\n"] {
            assert_eq!(of("Paul <paul@garage.example>", "Re: Devis", &format!("{h}{LEAVE}")), Kind::Main);
            assert_eq!(of("Paul <paul@liste.example>", "Re: Samedi", &format!("{h}List-Id: <club.liste.example>\r\nList-Post: <mailto:club@liste.example>\r\n")), Kind::Main);
        }
        assert_eq!(of("Anne <anne@work.example>", "Out of office", "Auto-Submitted: auto-replied\r\nPrecedence: bulk\r\n"), Kind::Main);
        assert_eq!(of("Camille@exemple.fr", "Note to myself", LEAVE), Kind::Main);
        assert_eq!(guess("", ME), Kind::Main);
    }
    #[test]
    fn what_is_sent_to_many_says_so() {
        assert_eq!(of("Boutique <news@boutique.example>", "Les nouveautés", LEAVE), Kind::Promotions);
        assert_eq!(of("Boutique <news@boutique.example>", "-20 % sur votre commande", LEAVE), Kind::Promotions);
        assert_eq!(of("Boutique <hello@boutique.example>", "Votre commande est en route", LEAVE), Kind::Updates);
        assert_eq!(of("Boutique <orders@boutique.example>", "Thank you", LEAVE), Kind::Updates);
        assert_eq!(of("LinkedIn <messages-noreply@linkedin.com>", "Paul vous a écrit", LEAVE), Kind::Social);
        assert_eq!(of("Facebook <security@facebookmail.com>", "Nouvelle connexion", LEAVE), Kind::Updates);
        assert_eq!(of("Fake <news@notfacebookmail.com>", "Hello", LEAVE), Kind::Promotions);
        assert_eq!(of("Paul <paul@liste.example>", "Samedi", "List-Id: <club.liste.example>\r\nList-Post: <mailto:club@liste.example>\r\nPrecedence: list\r\n"), Kind::Social);
        assert_eq!(of("GitHub <notifications@github.com>", "[x] Fix it", "List-Id: <x.github.com>\r\nPrecedence: list\r\nList-Post: <mailto:r@x>\r\n"), Kind::Updates);
        assert_eq!(of("Sauvegarde <nas@maison.example>", "Terminé", "Auto-Submitted: auto-generated\r\n"), Kind::Updates);
        assert_eq!(of("Amtsblatt <post@stadt.example>", "Neues", "Precedence: bulk\r\n"), Kind::Updates);
    }
    #[test]
    fn odd_and_endless_headers_do_no_harm() {
        let long = format!("List-Unsubscribe: <https://x.example/{}>\r\n", "é".repeat(200_000));
        assert_eq!(of("News <news@x.example>", "Hello", &long), Kind::Promotions);
        assert_eq!(of("News <news@x.example>", "=?utf-8?B?broken", "List-Unsubscribe:\r\nPrecedence:\r\n"), Kind::Main);
        assert_eq!(of("@@@", "", LEAVE), Kind::Promotions);
        let odd: String = (0..4000u32).map(|n| char::from_u32(n * 37 % 0x2fff).unwrap_or('\n')).collect();
        guess(&odd, "");
        guess(&format!("From: {odd}\r\nReferences: {odd}\r\nList-Id: {odd}"), &odd);
    }
    #[test]
    fn a_server_that_says_nothing_twice_is_not_asked_again() {
        let s = Sorting::default();
        s.silent();
        assert!(!s.refuses());
        s.found(true);
        assert!(s.counts());
        s.silent();
        s.silent();
        assert!(s.refuses());
    }
}
