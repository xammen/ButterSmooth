// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Made-up weeks for pictures and films of the large calendar: `calendar`, and after it what is different, such as
//! `calendar-week-hours`, `calendar-crowded`, `calendar-empty`, `calendar-typed`, `calendar-feed`, `calendar-zone`.
use crate::calendar::{Drop, Held};
use crate::state::*;
use smooth_core::date::Date;
use smooth_core::diary::Id;
use smooth_core::edit::TextBox;
use smooth_core::ics::Event;
use smooth_core::store::{Often, OwnEvent, Repeat, Todo};

/// A Wednesday.
const DAY: Date = Date { y: 2026, m: 9, d: 23 };

pub fn pick(st: &mut State, name: &str) -> Option<What> {
    let has = |w: &str| name.split('-').any(|x| x == w);
    (st.now, st.day, st.cal.big) = (DAY.at(14 * 60 + 20), DAY, !has("small"));
    (st.cfg.calendar.week, st.cfg.calendar.hours) = (has("week"), has("hours"));
    st.field = st.cal.big.then_some(Field::Add);
    fill(
        st,
        if has("empty") {
            0
        } else if has("crowded") {
            2
        } else {
            1
        },
    );
    let fr = smooth_core::i18n::language_code() == "fr";
    if has("join") {
        st.events.get_mut(2)?.link = Some("https://meet.google.com/abc-defg-hij".into());
    }
    if has("zone") {
        st.events.get_mut(2)?.unknown_zone = Some("Greenland Harbour Time".into());
    }
    let mut open = |id: Id| {
        st.cal.open = Some((id, DAY));
        st.drafts.insert(Field::Entry, TextBox::new(&st.written(id)));
        st.field = None;
    };

    if has("feed") {
        open(Id::Feed(2));
    }
    if has("own") {
        open(Id::Own(1));
    }
    if has("changed") {
        let text = if fr { "Dentiste vendredi 9h30-10h15" } else { "Dentist Friday 9:30-10:15" };
        st.drafts.insert(Field::Entry, TextBox::new(text));
        st.field = Some(Field::Entry);
    }
    if has("typed") {
        st.drafts.insert(Field::Add, TextBox::new(if fr { "Coiffeur 17h30" } else { "Haircut 17:30" }));
    }
    if has("again") {
        st.drafts.insert(Field::Add, TextBox::new(if fr { "tous les mois 12,99 Films" } else { "every month 12.99 films" }));
    }
    if has("thing") {
        st.drafts.insert(Field::Add, TextBox::new(if fr { "Racheter des ampoules" } else { "Buy light bulbs" }));
    }
    if has("held") {
        let to = if st.cfg.calendar.week || st.cfg.calendar.hours { Drop::At(DAY.add(st.cfg.calendar.week as i64).at(17 * 60 + 30)) } else { Drop::Day(DAY.add(5)) };
        st.cal.held = Some(Held { id: Id::Own(1), day: DAY, to: Some(to) });
    }
    Some(What::Home)
}

/// Nothing, what somebody has to do in a month, or far too much of it on one day.
pub fn fill(st: &mut State, how: usize) {
    (st.events, st.own, st.todos, st.calendars) = Default::default();
    if how == 0 {
        return;
    }
    let fr = smooth_core::i18n::language_code() == "fr";
    let say = |f: &str, e: &str| if fr { f } else { e }.to_string();
    st.calendars = vec![say("Équipe produit", "Product team"), say("Vacances scolaires (zone C)", "School holidays")];
    let feed = |f: &str, e: &str, place: &str, d: i64, from: i64, len: i64, feed: usize| Event {
        title: say(f, e),
        place: place.into(),
        link: None,
        start: DAY.add(d).at(from),
        end: DAY.add(d).at(from + len),
        all_day: from == 0 && len >= 1440,
        feed,
        unknown_zone: None,
    };
    let own = |f: &str, e: &str, d: i64, at: Option<i64>, len: i64, color: u8| OwnEvent {
        title: say(f, e),
        start: DAY.add(d).at(at.unwrap_or(0)),
        all_day: at.is_none(),
        minutes: len,
        color,
        ..Default::default()
    };
    let todo = |f: &str, e: &str, d: i64, done: bool, loose: bool| Todo { text: say(f, e), day: DAY.add(d), done, loose, ..Default::default() };
    st.events = vec![
        feed("Point hebdomadaire", "Weekly meeting", "Salle Turing", -2, 600, 45, 0),
        feed("Point hebdomadaire", "Weekly meeting", "Salle Turing", 5, 600, 45, 0),
        feed("Revue de conception avec l’équipe de Lyon et les prestataires", "Design review with the team in Lyon and everybody else", "Studio 4", 0, 15 * 60, 75, 0),
        feed("Démo client", "Customer demo", "", 1, 14 * 60, 60, 0),
        feed("Rétrospective", "Retrospective", "Salle Turing", 2, 16 * 60, 60, 0),
        feed("Vacances de la Toussaint", "Autumn holidays", "", 24, 0, 15 * 1440, 1),
        feed("Pont", "Day off", "", 7, 0, 1440, 1),
        feed("Mise en production", "Release", "", 9, 9 * 60 + 30, 90, 0),
    ];
    st.own = vec![
        OwnEvent { done: vec![DAY], ..own("Appeler le plombier", "Call the plumber", 0, Some(9 * 60), 0, 0) },
        OwnEvent { remind: Some(10), ..own("Dentiste", "Dentist", 0, Some(16 * 60), 45, 2) },
        own("Anniversaire de Marie-Charlotte", "Marie-Charlotte’s birthday", 0, None, 0, 4),
        OwnEvent { repeat: Repeat::new(Often::Weekly, 1), remind: Some(60), ..own("Escalade", "Climbing", -13, Some(18 * 60 + 30), 90, 3) },
        OwnEvent { repeat: Repeat::new(Often::Monthly, 1), ..own("Abonnement 12,99", "Subscription 12.99", -20, None, 0, 1) },
        own("Train pour Bordeaux", "Train to Bordeaux", 3, Some(7 * 60 + 12), 130, 0),
        own("Dîner chez Paul et Virginie", "Dinner with Paul and Virginie", 3, Some(20 * 60), 0, 0),
        own("Rendre les livres à la bibliothèque", "Take the books back", 12, None, 0, 0),
    ];
    st.todos = vec![
        todo("Envoyer la facture", "Send the invoice", 0, false, false),
        todo("Renouveler le passeport", "Renew the passport", 0, false, true),
        todo("Trier les photos de cet été", "Sort the photos of the summer", 0, false, true),
        todo("Racheter des ampoules", "Buy light bulbs", 0, true, true),
    ];
    if how == 2 {
        let more = [
            ("Petit-déjeuner avec Inès", "Breakfast with Inès", 8 * 60, 45),
            ("Entretien annuel", "Yearly review", 9 * 60 + 15, 60),
            ("Entretien d’embauche, poste de responsable de la relation client", "Interview for the head of customer relations", 9 * 60 + 30, 60),
            ("Comité de direction", "Steering group", 10 * 60, 90),
            ("Déjeuner", "Lunch", 12 * 60 + 30, 60),
            ("Appel avec le notaire", "Call with the notary", 15 * 60 + 30, 30),
            ("Répétition de la chorale", "Choir practice", 19 * 60, 120),
        ];
        st.events.extend(more.iter().enumerate().map(|(i, m)| feed(m.0, m.1, "", 0, m.2, m.3, i % 2)));
        st.events.push(feed("Semaine européenne du développement durable", "Week of sustainability", "", -2, 0, 7 * 1440, 1));
    }
}
