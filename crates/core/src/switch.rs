// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Alt+Tab in the bar: the order of the windows, moving through them, what they are called there, and how they fit.
use std::collections::HashMap;

/// How long Alt has to stay down before the windows show, in milliseconds. A quick press is mostly over by then, and with the
/// second press nobody waits for it.
pub const HOLD: u64 = 80;

/// Windows in the order they were used, the last one first. The order they lie in on the screen is not the same:
/// what always stays on top would come first there, used or not.
#[derive(Clone, Debug, Default)]
pub struct Recent(Vec<isize>);

impl Recent {
    pub fn touch(&mut self, h: isize) {
        if self.0.first() != Some(&h) {
            self.0.retain(|x| *x != h);
            self.0.insert(0, h);
            // Nobody asks for the order while Alt+Tab is left to Windows, and closed windows are only forgotten then.
            self.0.truncate(200);
        }
    }
    /// The open windows by last use. `open` is front to back, and decides for those never seen in use.
    /// `front` is the one in use now. Windows that are gone are forgotten.
    pub fn order(&mut self, open: &[isize], front: Option<isize>) -> Vec<isize> {
        self.0.retain(|h| open.contains(h));
        if let Some(h) = front.filter(|h| open.contains(h)) {
            self.touch(h);
        }
        self.0.iter().copied().chain(open.iter().copied().filter(|h| !self.0.contains(h))).collect()
    }
}

/// What the first press chooses. `inside`: the last in the list is the window in use, so going there is no use.
pub fn first(n: usize, inside: bool, back: bool) -> usize {
    match back {
        true => n.saturating_sub(1 + (inside && n > 1) as usize),
        false => 0,
    }
}
/// The window in use goes last: whoever holds Alt sees it already and wants another one.
pub fn away(mut list: Vec<isize>, inside: bool) -> Vec<isize> {
    if inside && !list.is_empty() {
        list.rotate_left(1);
    }
    list
}
/// What Alt+Tab goes through, and what it chooses first. `list`: all windows by last use, `front` the one in use, if there is one.
/// Only those that are `here` count. The order is made of all of them before, for `Recent` forgets what it is not told of.
pub fn begin(mut list: Vec<isize>, front: Option<isize>, back: bool, here: impl Fn(isize) -> bool) -> (Vec<isize>, usize) {
    list.retain(|h| here(*h));
    let inside = front.is_some() && list.first().copied() == front;
    let at = first(list.len(), inside, back);
    (away(list, inside), at)
}

/// One further or back, around the ends.
pub fn step(n: usize, at: usize, by: isize) -> usize {
    if n == 0 {
        return 0;
    }
    (at as isize + by).rem_euclid(n as isize) as usize
}

/// The title of a window without the name of its program at the end: the icon says that already.
pub fn title(t: &str, app: &str) -> String {
    // Edge has a space of no width in its name.
    let plain = |s: &str| s.chars().filter(|c| !matches!(c, '\u{200b}' | '\u{200e}' | '\u{feff}')).collect::<String>().trim().to_lowercase();
    let t = t.trim();
    let app = plain(app);
    let end = [" - ", " – ", " — ", " | "].iter().filter_map(|s| t.rfind(s).map(|i| (i, i + s.len()))).max();
    let Some((i, rest)) = end else { return t.into() };
    let last = plain(&t[rest..]);
    let same = !last.is_empty() && !app.is_empty() && (last == app || last.ends_with(&format!(" {app}")) || app.ends_with(&format!(" {last}")));
    if same && !t[..i].trim().is_empty() {
        t[..i].trim_end().into()
    } else {
        t.into()
    }
}

/// How many letters such a name has at most.
const SHORT: usize = 12;
/// What tells the windows of one program apart, for a program that has several: the first word that not all of them begin with.
/// `list`: whose each window is, and its title. Whoever is alone needs no name.
pub fn names(list: &[(&str, &str)]) -> Vec<String> {
    let mut groups: HashMap<&str, Vec<Vec<&str>>> = HashMap::new();
    for (app, t) in list {
        groups.entry(app).or_default().push(words(t));
    }
    list.iter()
        .map(|(app, t)| {
            let all = &groups[app];
            if all.len() < 2 {
                return String::new();
            }
            let same = (0..).take_while(|i| all[0].get(*i).is_some_and(|w| all.iter().all(|o| o.get(*i) == Some(w)))).count();
            let mine = words(t);
            // All of them are called the same, so nothing tells them apart.
            let rest = mine.get(same..).filter(|r| !r.is_empty()).unwrap_or(&mine);
            // An article says nothing.
            let word = rest.iter().find(|w| w.chars().count() > 3 || w.chars().any(|c| c.is_numeric())).or(rest.first()).copied().unwrap_or_default();
            if word.chars().count() <= SHORT {
                word.into()
            } else {
                word.chars().take(SHORT - 1).chain(['…']).collect()
            }
        })
        .collect()
}
fn words(t: &str) -> Vec<&str> {
    let edge = |c: char| !c.is_alphanumeric();
    t.split(|c: char| c.is_whitespace() || matches!(c, '/' | '\\' | '|')).map(|w| w.trim_matches(edge)).filter(|w| !w.is_empty()).collect()
}

/// How the windows stand in the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lay {
    /// How wide one without a name is.
    pub slot: f32,
    /// Those that need one have a name.
    pub named: bool,
    /// How many there is room for, and how wide all of these are.
    pub seen: usize,
    pub w: f32,
}
/// `named`: how wide each is with its name, `slot` without one, at `least` that wide in a crowd. First the names go, then the
/// slots get smaller, and only then not all of them can be seen.
pub fn lay(named: &[f32], slot: f32, least: f32, room: f32) -> Lay {
    let (n, all) = (named.len(), named.iter().sum::<f32>());
    if all <= room {
        return Lay { slot, named: true, seen: n, w: all };
    }
    let slot = (room / n as f32).floor().clamp(least.min(slot), slot);
    let seen = ((room / slot) as usize).clamp(1, n);
    Lay { slot, named: false, seen, w: seen as f32 * slot }
}
/// The first one that can be seen. It goes on by whole pages, so mostly nothing but the mark moves.
pub fn page(n: usize, at: usize, seen: usize) -> usize {
    (at / seen.max(1) * seen).min(n.saturating_sub(seen))
}

/// Which pieces of the bar make room for the windows. `row`: from where to where each of them goes, `apps`: the one with the apps,
/// `clock`: the one that goes last. Returns the first and the last. It is as few as will do, and always whole ones.
pub fn cover(row: &[(f32, f32)], apps: usize, clock: Option<usize>, need: f32) -> (usize, usize) {
    let (mut a, mut b) = (apps, apps);
    while row[b].1 - row[a].0 < need {
        let free = |i: usize| Some(i) != clock;
        if b + 1 < row.len() && free(b + 1) {
            b += 1;
        } else if a > 0 && free(a - 1) {
            a -= 1;
        } else if b + 1 < row.len() {
            b += 1;
        } else if a > 0 {
            a -= 1;
        } else {
            break;
        }
    }
    (a, b)
}

/// Some windows closed while the list was open. What was chosen stays chosen if it is still there.
pub fn keep(list: &mut Vec<isize>, at: &mut usize, open: impl Fn(isize) -> bool) {
    let before = list.iter().take(*at).filter(|h| open(**h)).count();
    list.retain(|h| open(*h));
    *at = before.min(list.len().saturating_sub(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_press_goes_back_and_forth() {
        let mut r = Recent::default();
        let mut front = 1;
        r.touch(front);
        let mut seen = vec![];
        for _ in 0..4 {
            let list = away(r.order(&[1, 2, 3], Some(front)), true);
            assert_eq!(list.last(), Some(&front));
            front = list[first(list.len(), true, false)];
            r.touch(front);
            seen.push(front);
        }
        assert_eq!(seen, [2, 1, 2, 1]);
    }
    #[test]
    fn a_window_that_stays_on_top_does_not_come_first() {
        let mut r = Recent::default();
        for h in [9, 3, 2, 1] {
            r.touch(h);
        }
        // 9 is always on top, and so is in front of the one in use.
        assert_eq!(r.order(&[9, 1, 2, 3], Some(1)), [1, 2, 3, 9]);
    }
    #[test]
    fn unknown_windows_follow_as_they_lie_and_closed_ones_are_gone() {
        let mut r = Recent::default();
        r.touch(5);
        r.touch(4);
        assert_eq!(r.order(&[7, 4, 6], Some(6)), [6, 4, 7]);
        assert_eq!(r.0, [6, 4]);
        assert_eq!(r.order(&[7, 4, 6], Some(100)), [6, 4, 7], "ours, or the desktop");
        assert!(r.order(&[], None).is_empty());
    }
    #[test]
    fn it_does_not_grow_forever() {
        let mut r = Recent::default();
        (0..1000).for_each(|h| r.touch(h));
        assert_eq!((r.0.len(), r.0[0]), (200, 999));
    }
    #[test]
    fn the_first_press() {
        assert_eq!((first(3, true, false), first(3, true, true)), (0, 1), "back is the one used longest ago, not the one in use");
        assert_eq!((first(3, false, false), first(3, false, true)), (0, 2), "the desktop was in front");
        assert_eq!((away(vec![1, 2, 3], true), away(vec![1, 2, 3], false), away(vec![], true)), (vec![2, 3, 1], vec![1, 2, 3], vec![]));
        assert_eq!((first(1, true, true), first(0, false, true)), (0, 0));
    }
    #[test]
    fn only_the_windows_of_one_screen() {
        // Odd ones are on the first screen, even ones on the second.
        let one = |h: isize| h % 2 == 1;
        let two = |h: isize| h % 2 == 0;
        let mut r = Recent::default();
        [6, 5, 4, 3, 2, 1].into_iter().for_each(|h| r.touch(h));
        let all = [1, 2, 3, 4, 5, 6];
        let mut on = |front, back, here: fn(isize) -> bool| begin(r.order(&all, front), front, back, here);
        assert_eq!(on(Some(1), false, |_| true), (vec![2, 3, 4, 5, 6, 1], 0), "all of them, as ever");
        assert_eq!(on(Some(1), false, one), (vec![3, 5, 1], 0), "2 was used later, but is over there");
        assert_eq!(on(Some(1), true, one), (vec![3, 5, 1], 1), "back is the one used longest ago");
        assert_eq!(on(None, false, two), (vec![2, 4, 6], 0), "nothing is in front");
        // What is in front is minimised, and the pointer is on the other screen.
        assert_eq!(on(Some(1), false, two), (vec![2, 4, 6], 0));
        assert_eq!(on(Some(1), true, two), (vec![2, 4, 6], 2));
        assert_eq!(on(Some(1), false, |h| h == 1), (vec![1], 0), "alone");
        assert_eq!(on(Some(1), true, |_| false), (vec![], 0), "none");
        assert_eq!(on(Some(1), false, |_| true).0, [2, 3, 4, 5, 6, 1], "looking at one screen has forgotten nothing of the other");
    }
    #[test]
    fn a_quick_press_stays_on_its_screen() {
        let mut r = Recent::default();
        [4, 3, 2, 1].into_iter().for_each(|h| r.touch(h));
        let (mut front, mut seen) = (1, vec![]);
        for _ in 0..4 {
            let (list, at) = begin(r.order(&[1, 2, 3, 4], Some(front)), Some(front), false, |h| h % 2 == 1);
            front = list[at];
            seen.push(front);
        }
        assert_eq!(seen, [3, 1, 3, 1]);
    }
    #[test]
    fn around_the_ends() {
        assert_eq!((step(3, 2, 1), step(3, 0, -1), step(0, 0, 1)), (0, 2, 0));
    }
    #[test]
    fn a_title_does_not_repeat_the_program() {
        for (t, app, want) in [
            ("Annecy - Google Chrome", "Google Chrome", "Annecy"),
            ("Annecy - Personnel - Microsoft\u{200b} Edge", "Microsoft Edge", "Annecy - Personnel"),
            ("switch.rs - butter - Visual Studio Code", "Visual Studio Code", "switch.rs - butter"),
            ("Courses.txt – Bloc-notes", "Bloc-notes", "Courses.txt"),
            ("Rapport.docx - Word", "Microsoft Word", "Rapport.docx"),
            // Neither what only looks like it nor all there is.
            ("Lyon - Paris", "Google Chrome", "Lyon - Paris"),
            (" - Word", "Word", "- Word"),
            ("Calculatrice", "Calculatrice", "Calculatrice"),
            ("a - ", "x", "a -"),
            ("", "", ""),
        ] {
            assert_eq!(title(t, app), want, "{t}");
        }
    }
    #[test]
    fn several_windows_of_one_program_have_names() {
        let n = names(&[("edge", "Annecy : que faire"), ("code", "switch.rs"), ("edge", "La tarte aux poireaux"), ("edge", "Comparaisons-interminables 2026")]);
        assert_eq!(n, ["Annecy", "", "tarte", "Comparaison…"]);
        // What all of them begin with tells nothing.
        assert_eq!(names(&[("w", "Projet Lisière devis"), ("w", "Projet Lisière photos")]), ["devis", "photos"]);
        assert_eq!(names(&[("t", "~/a/web"), ("t", "~/a/api")]), ["web", "api"]);
        // Nor does what is the same altogether, or nothing at all.
        assert_eq!(names(&[("n", "Sans titre"), ("n", "Sans titre")]), ["Sans", "Sans"]);
        assert_eq!(names(&[("n", ""), ("n", "…")]), ["", ""]);
        assert_eq!(names(&[("j", "東京の天気予報と今週の予定について"), ("j", "x")])[0].chars().count(), 12);
    }
    #[test]
    fn names_go_first_then_air_then_the_far_ones() {
        let named = |n: usize| (0..n).map(|i| if i % 3 == 0 { 90.0 } else { 38.0 }).collect::<Vec<_>>();
        assert_eq!(lay(&named(3), 38.0, 30.0, 400.0), Lay { slot: 38.0, named: true, seen: 3, w: 166.0 });
        assert_eq!(lay(&named(8), 38.0, 30.0, 400.0), Lay { slot: 38.0, named: false, seen: 8, w: 304.0 });
        assert_eq!(lay(&named(12), 38.0, 30.0, 400.0), Lay { slot: 33.0, named: false, seen: 12, w: 396.0 });
        assert_eq!(lay(&named(30), 38.0, 30.0, 400.0), Lay { slot: 30.0, named: false, seen: 13, w: 390.0 });
        for n in 1..80 {
            for room in [30.0, 200.0, 777.0, 1500.0] {
                let l = lay(&named(n), 38.0, 30.0, room);
                assert!(l.w <= room && l.seen >= 1 && l.seen <= n, "{n} in {room}: {l:?}");
                assert!((0..n).all(|at| (page(n, at, l.seen)..page(n, at, l.seen) + l.seen).contains(&at)), "the chosen one can be seen");
            }
        }
        assert_eq!([0, 12, 13, 29].map(|at| page(30, at, 13)), [0, 0, 13, 17]);
    }
    #[test]
    fn as_little_of_the_bar_as_will_do() {
        // Apps, music, weather, signs, clock.
        let row = [(0.0, 380.0), (380.0, 590.0), (590.0, 660.0), (660.0, 780.0), (780.0, 930.0)];
        let at = |apps, need| cover(&row, apps, Some(4), need);
        assert_eq!((at(0, 300.0), at(0, 400.0), at(0, 700.0), at(0, 800.0), at(0, 5000.0)), ((0, 0), (0, 1), (0, 3), (0, 4), (0, 4)));
        // The clock goes last, on whichever side it is.
        assert_eq!((at(3, 300.0), at(3, 500.0)), ((1, 3), (0, 3)));
        assert_eq!(cover(&row, 1, Some(0), 600.0), (0, 4));
        assert_eq!(cover(&row, 1, Some(0), 540.0), (1, 4));
        assert_eq!(cover(&row[..1], 0, None, 500.0), (0, 0));
    }
    #[test]
    fn closing_keeps_the_choice() {
        let (mut l, mut at) = (vec![1, 2, 3, 4], 2);
        keep(&mut l, &mut at, |h| h != 1);
        assert_eq!((&l[..], at), (&[2, 3, 4][..], 1));
        keep(&mut l, &mut at, |h| h == 2);
        assert_eq!((&l[..], at), (&[2][..], 0));
        keep(&mut l, &mut at, |_| false);
        assert_eq!((l.len(), at), (0, 0));
    }
}
