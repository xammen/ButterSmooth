// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What stands beside the clock while it matters, and what one line of text adds to the day.
use crate::date::Date;
use crate::quickadd;
use crate::store::OwnEvent;

/// Something that is going on. What matters more comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Thing {
    /// A login code, which somebody is waiting for.
    Code,
    /// A message that has just come.
    Message,
    /// A screenshot to drag somewhere.
    Shot,
    Timer,
    /// What is about to begin.
    Event,
    /// Agents that wait or work.
    Agents,
}

/// More than two would be a second bar.
pub const MOST: usize = 2;

/// Which of them stand beside the clock, what matters more first. `held`: the one under the pointer; nothing takes it
/// from there. Nor does anything take the place of a timer that runs: it is nowhere else to be seen.
pub fn chips(all: &[Thing], held: Option<Thing>, room: Room) -> Vec<Thing> {
    let mut v = all.to_vec();
    v.sort();
    v.dedup();
    // Where there is room for one the timer comes on top of it.
    let most = if room == Room::One && v.contains(&Thing::Timer) { MOST } else { room.most() };
    while v.len() > most {
        let i = v.iter().rposition(|t| Some(*t) != held && *t != Thing::Timer).unwrap_or(v.len() - 1);
        v.remove(i);
    }
    v
}

/// How much room there is for them. On a full bar they step down before anything else has to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Room {
    /// None at all: how wide the bar is without them.
    Off,
    /// One, in few words.
    One,
    /// Two, in few words.
    Short,
    #[default]
    Full,
}
impl Room {
    pub const DOWN: [Room; 3] = [Room::Full, Room::Short, Room::One];
    pub fn most(self) -> usize {
        match self {
            Room::Off => 0,
            Room::One => 1,
            _ => MOST,
        }
    }
}

/// An event is worth a place from a quarter of an hour before it to five minutes into it.
const BEFORE: i64 = 15 * 60;
const INTO: i64 = 5 * 60;
/// The minutes until something begins, while that is worth a place; 0 once it has begun.
pub fn soon(start: i64, now: i64) -> Option<i64> {
    let left = start - now;
    (-INTO..=BEFORE).contains(&left).then(|| ((left + 59).div_euclid(60)).max(0))
}

/// Whether somebody who has a meeting then wants to go in: from two minutes before until it is no longer beside the clock.
pub fn joins(start: i64, now: i64) -> bool {
    (-INTO..=2 * 60).contains(&(start - now))
}

/// A number that never gets wide.
pub fn count(n: usize) -> String {
    if n > 99 {
        "99+".into()
    } else {
        n.to_string()
    }
}

/// What the one line of the centre adds.
#[derive(Clone, Debug, PartialEq)]
pub enum Added {
    /// So many seconds; without them the usual time to focus.
    Timer(Option<i64>, bool),
    Event(OwnEvent),
    Todo {
        text: String,
        day: Date,
        /// The text says which day.
        named: bool,
    },
}

const TIMER: &[&str] = &["timer", "minuteur", "minuterie", "minutnik", "odliczanie"];
const FOCUS: &[&str] = &["focus", "concentration", "skupienie"];

/// `page`: the day that is looked at, which is meant when the text names none.
pub fn line(text: &str, today: Date, page: Date) -> Option<Added> {
    let text = text.trim();
    // "13:00" alone is a time without anything to do then.
    if !text.contains(':') || text.contains(char::is_whitespace) {
        if let Some(s) = quickadd::duration(text) {
            return Some(Added::Timer(Some(s), false));
        }
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let is = |w: &str, of: &[&str]| of.contains(&w.trim_end_matches(':').to_lowercase().as_str());
    let named = |w: &str| is(w, TIMER).then_some(false).or(is(w, FOCUS).then_some(true));
    // "timer 10 min", "10 min timer"
    for (word, rest) in words.split_first().into_iter().chain(words.split_last()) {
        let Some(focus) = named(word) else { continue };
        if rest.is_empty() && focus {
            return Some(Added::Timer(None, true));
        }
        if let Some(s) = quickadd::duration(&rest.join(" ")) {
            return Some(Added::Timer(Some(s), focus));
        }
    }
    let e = quickadd::parse(text, today, page)?;
    let event = |start: i64| OwnEvent { title: e.title.clone(), start, repeat: e.repeat, ..Default::default() };
    Some(match e.minutes {
        Some(m) => Added::Event(OwnEvent { minutes: e.end.map_or(0, |end| end - m), ..event(e.day.at(m)) }),
        // What comes again belongs to its days, and is not done once and for all.
        None if e.repeat.on() => Added::Event(OwnEvent { all_day: true, ..event(e.day.at(0)) }),
        None => Added::Todo { text: e.title, day: e.day, named: e.named },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Thing::*;
    #[test]
    fn two_at_most_and_the_pointer_keeps_its_own() {
        let chips = |all: &[Thing], held| chips(all, held, Room::Full);
        assert_eq!(chips(&[], None), []);
        assert_eq!(chips(&[Timer], None), [Timer]);
        assert_eq!(chips(&[Agents, Timer, Code], None), [Code, Timer]);
        assert_eq!(chips(&[Event, Message, Code], None), [Code, Message]);
        // Somebody is about to click it.
        assert_eq!(chips(&[Event, Timer, Message, Code], Some(Timer)), [Code, Timer]);
        assert_eq!(chips(&[Timer, Code], Some(Timer)), [Code, Timer]);
        assert_eq!(chips(&[Timer, Code], Some(Shot)), [Code, Timer], "it is over");
        assert_eq!(chips(&[Event, Message, Code], Some(Event)), [Code, Event]);
    }
    #[test]
    fn a_timer_that_runs_can_always_be_seen() {
        for held in [None, Some(Message), Some(Code), Some(Timer), Some(Agents)] {
            for room in [Room::Full, Room::Short, Room::One] {
                let v = chips(&[Agents, Event, Timer, Shot, Message, Code], held, room);
                assert!(v.contains(&Timer) && v.len() == 2, "{held:?} {room:?}: {v:?}");
                assert!(held.is_none_or(|h| v.contains(&h)));
            }
        }
        assert_eq!(chips(&[Event, Code], None, Room::One), [Code]);
        assert_eq!(chips(&[Event, Code], Some(Event), Room::One), [Event]);
        assert_eq!(chips(&[Timer, Code], None, Room::Off), [], "how wide the bar is without them");
    }
    #[test]
    fn an_event_has_its_place_only_when_it_is_near() {
        let goes = |left: i64| joins(100_000 + left, 100_000);
        assert_eq!([121, 120, 0, -300, -301].map(goes), [false, true, true, true, false]);
        let at = |left: i64| soon(100_000 + left, 100_000);
        assert_eq!((at(901), at(900), at(61), at(60), at(1)), (None, Some(15), Some(2), Some(1), Some(1)));
        assert_eq!((at(0), at(-300), at(-301)), (Some(0), Some(0), None));
    }
    #[test]
    fn numbers_stay_short() {
        assert_eq!([1, 99, 100, 5000].map(count), ["1", "99", "99+", "99+"]);
    }
    #[test]
    fn one_line_knows_what_it_is_about() {
        let today = Date::new(2026, 5, 14);
        let page = today.add(3);
        let to = |t: &str| line(t, today, today);
        for (t, secs) in [("10 min", 600), ("25", 1500), ("1h 30m", 5400), ("timer 10 min", 600), ("minuteur 10 min", 600), ("Minutnik: 1:30", 90), ("5 min timer", 300)] {
            assert_eq!(to(t), Some(Added::Timer(Some(secs), false)), "{t}");
        }
        assert_eq!(to("focus"), Some(Added::Timer(None, true)));
        assert_eq!(to("focus 50 min"), Some(Added::Timer(Some(3000), true)));
        let lunch = |start| Some(Added::Event(OwnEvent { title: "Lunch".into(), start, ..Default::default() }));
        let todo = |text: &str, day, named| Some(Added::Todo { text: text.into(), day, named });
        assert_eq!(to("Lunch 13:00"), lunch(today.at(780)));
        assert_eq!(line("Lunch 13:00", today, page), lunch(page.at(780)));
        assert_eq!(line("Lunch tomorrow 13:00", today, page), lunch(today.add(1).at(780)));
        assert_eq!(to("buy bread"), todo("buy bread", today, false));
        assert_eq!(line("buy bread", today, page), todo("buy bread", page, false));
        assert_eq!(line("buy bread tomorrow", today, page), todo("buy bread", today.add(1), true));
        assert_eq!(to("buy a timer"), todo("buy a timer", today, false), "no time to set");
        let films = OwnEvent { title: "Films".into(), start: today.at(0), all_day: true, repeat: crate::store::Repeat::new(crate::store::Often::Monthly, 1), ..Default::default() };
        assert_eq!(to("Films every month"), Some(Added::Event(films)));
        assert!(matches!(to("Lunch 13:00-14:30"), Some(Added::Event(e)) if e.minutes == 90));
        for t in ["", "  ", "13:00"] {
            assert_eq!(to(t), None, "{t:?}");
        }
    }
}
