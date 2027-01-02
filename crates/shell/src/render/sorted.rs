//! Mails of every sort, for pictures: `mail-sorted` and what can follow it: `one` or `boxes` (how many mailboxes), the sort that is on show
//! (`promotions`, `social`, `updates`, `spam`), `unread`, `undo`, `empty`, `few` (the rest is still
//! on its way; with `empty` nothing of it is here), `asking` (the spam has not come yet), `lost`, `code`, and one
//! mail of it with `letter` or `always`. `settings` at the end is their page there.
use super::*;
use crate::post::Open;
use smooth_core::kinds::Kind;
use smooth_core::letter::{Head, Letter};
use smooth_core::mail::{Action, Order, Place};

/// The box, how many minutes ago, who and from where, the subject in French and in English, whether it was read, and of what sort it is.
type Row = (usize, i64, &'static str, &'static str, [&'static str; 2], bool, Kind);
const ALL: [Row; 25] = {
    use Kind::*;
    [
        (0, 12, "Léa Fontaine", "lea.fontaine@example.fr", ["Dîner jeudi, ça tient toujours ?", "Dinner on Thursday, still on?"], false, Main),
        (0, 26, "Maison Verte", "bonjour@maisonverte.example", ["Jusqu’à −30 % sur les plantes d’intérieur", "Up to 30% off house plants"], false, Promotions),
        (1, 41, "Colis Rapide", "suivi@colisrapide.example", ["Votre colis arrive demain entre 9 h et 13 h", "Your parcel arrives tomorrow between 9 and 1"], false, Updates),
        (1, 58, "Hugo Marchand", "hugo@atelier-marchand.example", ["Re: Devis pour la bibliothèque", "Re: Quote for the bookshelf"], false, Main),
        (0, 95, "Club Photo du Rhône", "club@photo-rhone.example", ["[club] Sortie de dimanche : qui vient ?", "[club] Sunday walk: who is coming?"], false, Social),
        (0, 130, "Marché des Halles", "lettre@marchedeshalles.example", ["Les paniers de la semaine sont là", "This week’s baskets are here"], false, Promotions),
        (0, 170, "Papa", "papa@example.fr", ["Photos du jardin", "Pictures of the garden"], true, Main),
        (1, 210, "LinkedIn", "messages-noreply@linkedin.com", ["Vous avez 3 nouvelles invitations", "You have 3 new invitations"], true, Social),
        (0, 260, "Banque du Rhône", "releves@banquedurhone.example", ["Votre relevé de décembre est disponible", "Your December statement is ready"], false, Updates),
        (1, 1490, "Docteur Benoît Lefèvre", "cabinet@example.fr", ["Votre rendez-vous de vendredi", "Your appointment on Friday"], true, Main),
        (0, 1510, "Nuage Mobile", "hello@nuagemobile.example", ["Changez de forfait et gardez votre numéro", "Switch plans and keep your number"], true, Promotions),
        (0, 1555, "Librairie Voltaire", "club@voltaire.example", ["Nos dix coups de cœur de l’hiver", "Our ten favourites of the winter"], false, Promotions),
        (1, 1600, "Strava", "no-reply@strava.com", ["Paul vous a félicité", "Paul gave you kudos"], true, Social),
        (0, 1650, "Impôts", "ne-pas-repondre@impots.example", ["Votre avis est disponible dans votre espace", "Your tax notice is ready"], true, Updates),
        (1, 1720, "Żaneta Wójcik", "zaneta@example.pl", ["Les photos des vacances", "Holiday pictures"], true, Main),
        (0, 2950, "Théâtre des Collines", "infos@collines.example", ["Réservez avant tout le monde", "Book before everyone else"], true, Promotions),
        (0, 3010, "GitHub", "notifications@github.com", ["[atelier] La version 2.4 est prête", "[studio] Version 2.4 is ready"], true, Updates),
        (0, 3100, "山田 太郎", "taro@example.jp", ["Re: Rendez-vous de la semaine prochaine", "Re: Meeting next week"], true, Main),
        (1, 3200, "Vélo & Cie", "bonjour@velocie.example", ["Votre révision offerte en janvier", "A free check-up in January"], true, Promotions),
        (0, 4400, "Énergie Claire", "factures@energieclaire.example", ["Votre facture de décembre", "Your December bill"], true, Updates),
        (0, 4460, "Élodie Marchand", "elodie@example.fr", ["Le gâteau de dimanche", "Sunday’s cake"], true, Main),
        (1, 4500, "Réseau des voisins", "voisins@quartier.example", ["[voisins] Perceuse à prêter", "[neighbours] Drill to lend"], true, Social),
        (0, 75, "Gains Express", "prix@gains-express.example", ["Félicitations, vous avez été choisi", "Congratulations, you were chosen"], false, Junk),
        (0, 640, "Service Colis", "contact@colis-frais.example", ["Dernier rappel : 1,99 € à régler", "Last reminder: €1.99 to pay"], false, Junk),
        (1, 2210, "Marc de la mairie", "marc@mairie-exemple.example", ["Compte rendu du conseil de quartier", "Minutes of the neighbourhood council"], false, Junk),
    ]
};

pub fn show(st: &mut State, name: &str) {
    let has = |w: &str| name.split('-').any(|x| x == w);
    let boxes: &[&str] = match () {
        _ if has("one") => &["camille.delacroix@gmail.com"],
        _ if has("boxes") => &["camille.delacroix@gmail.com", "camille.travail@gmail.com", "camille@icloud.com", "camille.delacroix@orange.fr"],
        _ => &["camille.delacroix@gmail.com", "camille.delacroix@orange.fr"],
    };
    let french = smooth_core::i18n::language_code() == "fr";
    let now = st.now - (os::util::to_local(os::util::now()) - os::util::now());
    (st.cfg.mail.offered, st.post.now) = (true, Some(now));
    for user in boxes {
        st.cfg.mail.accounts.push(smooth_core::config::Mailbox { user: user.to_string(), server: smooth_core::mail::guess(user).into(), enabled: true, ..Default::default() });
        st.mail.insert(user.to_string(), os::mail::Status::Connected);
    }
    smooth_core::boxes::colour(&mut st.cfg.mail.accounts);
    if has("always") {
        st.cfg.mail.always_main("bonjour@maisonverte.example", true);
    }
    if has("off") {
        st.cfg.mail.sort = false;
    }
    st.post.follow(&st.cfg.mail);
    let wanted = [("promotions", Kind::Promotions), ("social", Kind::Social), ("updates", Kind::Updates), ("spam", Kind::Junk)];
    st.post.kind = wanted.iter().find(|w| has(w.0)).map_or(Kind::Main, |w| w.1);
    for (i, user) in boxes.iter().enumerate() {
        let heads = |junk: bool| -> Vec<Head> {
            let of = ALL.iter().enumerate().filter(|(k, m)| (if has("boxes") { k * 7 % 4 } else { m.0 % boxes.len() }) == i && (m.6 == Kind::Junk) == junk);
            let of = of.filter(|(_, m)| !has("empty") || m.6 != st.post.kind);
            of.take(if has("few") { 7 } else { 99 })
                .map(|(k, m)| Head {
                    uid: 100 - k as u32,
                    name: m.2.into(),
                    address: m.3.into(),
                    subject: m.4[!french as usize].into(),
                    at: now - m.1 * 60,
                    seen: m.5,
                    kind: m.6,
                    ..Default::default()
                })
                .collect()
        };
        let (mails, spam) = (heads(false), heads(true));
        st.post.hear(user, Action::Places(true, true, true));
        st.post.hear(user, Action::List(1, mails));
        if !has("few") {
            Kind::ALL.into_iter().filter(|k| *k != Kind::Junk).for_each(|k| st.post.hear(user, Action::Full(k)));
        }
        if has("lost") {
            st.post.hear(user, Action::Failed(Order::Junk));
        } else if has("spam") && !has("asking") {
            st.post.hear(user, Action::Junk(1, spam));
        }
    }
    st.post.boxes.values_mut().for_each(|b| b.at = Some(now));
    st.post.unread = has("unread");
    if has("undo") {
        st.post.put(boxes[0], 94, Place::Archive);
    }
    if has("code") {
        // It came from a shop, and still stands with the main ones as long as somebody may be waiting for it.
        let subject = if french { "Votre code de connexion" } else { "Your login code" };
        let head = Head { uid: 120, name: "Maison Verte".into(), address: "compte@maisonverte.example".into(), subject: subject.into(), at: now - 120, kind: Kind::Promotions, ..Default::default() };
        st.post.hear(boxes[0], Action::New(head));
        st.post.found(boxes[0], 120, Some("482913".into()), None);
    }
    if !has("letter") {
        return;
    }
    let (uid, html) = match (st.post.kind, french) {
        (Kind::Junk, true) => (77, "<h2>Votre colis est bloqué</h2><p>Des frais de douane de 1,99 € sont à régler avant demain.</p><p><a href='https://colis-frais.example/pay'>www.colis-suivi.example</a></p><p>Sans réponse de votre part, il sera renvoyé.</p>"),
        (Kind::Junk, _) => (77, "<h2>Your parcel is on hold</h2><p>Customs fees of €1.99 are due before tomorrow.</p><p><a href='https://colis-frais.example/pay'>www.parcel-track.example</a></p><p>Without an answer it will be sent back.</p>"),
        (_, true) => (99, "<h2>Un peu de vert pour l’hiver</h2><p>Bonjour Camille,</p><p>L’hiver est la meilleure saison pour faire entrer un peu de vert chez vous. Jusqu’à dimanche, nos monsteras, ficus et calatheas sont à prix doux.</p><ul><li>Livraison en 48 h, dans un emballage en carton</li><li>Reprise gratuite si la plante ne se plaît pas chez vous</li></ul><p><a href='https://maisonverte.example/hiver'>Voir les plantes</a></p><p>À bientôt,<br>L’équipe de Maison Verte</p>"),
        _ => (99, "<h2>A little green for the winter</h2><p>Hello Camille,</p><p>Winter is the best time to bring a little green into your home. Until Sunday, our monsteras, ficus and calatheas are at a gentle price.</p><ul><li>Delivered within 48 hours, in cardboard</li><li>Free return if the plant does not like it at your place</li></ul><p><a href='https://maisonverte.example/winter'>See the plants</a></p><p>See you soon,<br>The team of Maison Verte</p>"),
    };
    let junk = st.post.kind == Kind::Junk;
    let user = boxes.iter().find(|u| st.post.boxes[**u].heads.iter().chain(&st.post.boxes[**u].spam.heads).any(|h| h.uid == uid)).copied().unwrap_or(boxes[0]);
    let raw = format!("From: x\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n");
    st.post.open = Some(Open { letter: Some(Letter::read(raw.as_bytes())), ..st.post.opened(user, uid, junk) });
}
