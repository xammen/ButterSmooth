// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What becomes of the parts of a page when it changes. A page is a tree of parts, each with a name of its own
//! and a mark of what is painted in it. From the parts before and after, `plan` says which stay, which move,
//! which come and go, and cuts both pictures into pieces accordingly. Who moves them is not known here.
use crate::{rect, Rect};
use std::collections::{HashMap, HashSet};

/// Something on a page that keeps its identity between two pictures of it. The first one is the page itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    /// Its name; the page itself has 0.
    pub key: u64,
    pub r: Rect,
    /// What it lies in.
    pub up: usize,
    /// Its heading, if it has one: when this is new, it comes along with that. 0 is none.
    pub with: usize,
    /// What is written in it, whatever the colours.
    pub words: u64,
    /// Everything that is painted in it.
    pub ink: u64,
    /// It changes all the time or under somebody's fingers: never fade it, only move it.
    pub live: bool,
    /// A picture that fills it. Another one comes over the old one, which stays until then: together they never get darker.
    pub solid: bool,
    /// Out of sight it was not painted in full, so nothing can be said about a change.
    pub unsure: bool,
    /// How many milliseconds after the others it changes, for things that happen one after another.
    pub late: u16,
    /// It lies on something that is turned page by page, such as a month (`Strip`): the old page goes one way, and the new one
    /// comes from the other. 0 is nothing like that.
    pub strip: u64,
}
/// Something that is turned page by page while the rest of the view stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub key: u64,
    /// Which page is on show. A higher number lies further on.
    pub page: i64,
    /// How far the next page comes from.
    pub step: (f32, f32),
}
impl Strip {
    /// Where the new page of a strip comes from. The old one goes the other way.
    pub fn way(old: &[Strip], new: &[Strip], key: u64) -> (f32, f32) {
        let find = |of: &[Strip]| of.iter().find(|s| s.key == key).copied();
        match (find(old), find(new)) {
            (Some(o), Some(n)) if key != 0 => {
                let d = (n.page - o.page).signum() as f32;
                (n.step.0 * d, n.step.1 * d)
            }
            _ => (0.0, 0.0),
        }
    }
}

/// Where a part of the page before is right now, in the coordinates of the page to come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub at: (f32, f32),
    pub speed: (f32, f32),
    /// How much of it can be seen, 0 to 1.
    pub light: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The same picture, perhaps in another place.
    Same,
    /// The same words in other colours: one picture dissolves into the other.
    Melt,
    /// Other words: the old ones are nearly gone before the new ones appear, so nobody sees both.
    Turn,
    /// It was not there.
    Come,
}

/// A piece of the new picture, or several that move as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub part: usize,
    /// Where it was, if it was there.
    pub was: Option<Now>,
    pub how: How,
    /// What of the picture belongs to it.
    pub cut: Vec<Rect>,
}
/// A piece of the old picture that fades.
#[derive(Clone, Debug, PartialEq)]
pub struct Rest {
    pub part: usize,
    pub was: Now,
    /// The part of the new page it goes along with. Without one it leaves.
    pub to: Option<usize>,
    pub melts: bool,
    /// It stays under what comes in its place, until that is there.
    pub stays: bool,
    pub cut: Vec<Rect>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The page itself comes first.
    pub items: Vec<Item>,
    pub gone: Vec<Rest>,
    /// For each new part the item it is shown by.
    pub by: Vec<usize>,
}

/// What a plan has to respect.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Another page rather than news on this one: then what belongs to no part changes as well.
    pub swap: bool,
    /// Somebody is typing: pictures are replaced at once.
    pub brisk: bool,
    /// What can be seen of the new page.
    pub view: Rect,
    /// What of it is painted, which may be more.
    pub drawn: Rect,
    /// Something further away than this does not travel; it goes here and comes there.
    pub far: f32,
}

impl Plan {
    /// Everything is where it belongs already.
    pub fn still(&self, new: &[Part]) -> bool {
        self.gone.is_empty() && self.items.iter().all(|i| i.how == How::Same && i.was.is_some_and(|w| rests(&w, new[i.part].r)))
    }
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x < b.right() && a.right() > b.x && a.y < b.bottom() && a.bottom() > b.y
}
fn holds(a: Rect, b: Rect) -> bool {
    a.x <= b.x && a.right() >= b.right() && a.y <= b.y && a.bottom() >= b.bottom()
}
fn rests(w: &Now, r: Rect) -> bool {
    (w.at.0 - r.x).abs() < 0.05 && (w.at.1 - r.y).abs() < 0.05 && w.speed.0.abs() < 1.0 && w.speed.1.abs() < 1.0 && w.light > 0.995
}
/// Whether both are equally far from where they belong and equally bright.
fn alike(a: (&Now, Rect), b: (&Now, Rect)) -> bool {
    let off = |(w, r): (&Now, Rect)| (w.at.0 - r.x, w.at.1 - r.y);
    let (p, q) = (off(a), off(b));
    let near = |x: f32, y: f32, e: f32| (x - y).abs() < e;
    near(p.0, q.0, 0.05) && near(p.1, q.1, 0.05) && near(a.0.speed.0, b.0.speed.0, 1.0) && near(a.0.speed.1, b.0.speed.1, 1.0) && near(a.0.light, b.0.light, 0.005)
}

/// `r` without the `holes`, in as few rectangles as rows allow. No two of them overlap.
pub fn around(r: Rect, holes: &[Rect]) -> Vec<Rect> {
    let holes: Vec<Rect> = holes.iter().copied().filter(|h| meets(*h, r)).collect();
    if r.w <= 0.0 || r.h <= 0.0 {
        return vec![];
    }
    let mut ys: Vec<f32> = holes.iter().flat_map(|h| [h.y, h.bottom()]).filter(|y| *y > r.y && *y < r.bottom()).chain([r.y, r.bottom()]).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    let mut out: Vec<Rect> = vec![];
    // The pieces of the row above, which may go on.
    let mut open: Vec<usize> = vec![];
    for y in ys.windows(2) {
        let mut x: Vec<(f32, f32)> = holes.iter().filter(|h| h.y < y[1] && h.bottom() > y[0]).map(|h| (h.x, h.right())).collect();
        x.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut from, mut row) = (r.x, vec![]);
        for (a, b) in x.into_iter().chain([(r.right(), r.right())]) {
            if a > from {
                row.push((from, a.min(r.right())));
            }
            from = from.max(b);
        }
        let goes_on = row.len() == open.len() && row.iter().zip(&open).all(|(a, i)| (out[*i].x, out[*i].right()) == *a);
        if goes_on {
            open.iter().for_each(|i| out[*i].h = y[1] - out[*i].y);
        } else {
            open = (out.len()..out.len() + row.len()).collect();
            out.extend(row.into_iter().map(|(a, b)| rect(a, y[0], b - a, y[1] - y[0])));
        }
    }
    out
}

/// Which pieces of the picture belong to each of the `chosen` parts: its place without those of the others in it.
/// Where two of them overlap, the first one has it, so no pixel is shown twice.
fn cuts(parts: &[Part], chosen: &[usize]) -> Vec<Vec<Rect>> {
    let inside = |mut i: usize, of: usize| {
        while i != 0 && i != of {
            i = parts[i].up;
        }
        i == of
    };
    chosen
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let holes: Vec<Rect> = chosen.iter().enumerate().filter(|(m, j)| **j != *i && (inside(**j, *i) || *m < n && !inside(*i, **j))).map(|(_, j)| parts[*j].r).collect();
            around(parts[*i].r, &holes)
        })
        .collect()
}

/// What of a cut has anything on it. The page itself is mostly bare between its parts, and falls into more pieces than all of
/// those together.
fn painted(parts: &[Part], mut cut: Vec<Rect>) -> Vec<Rect> {
    cut.retain(|r| parts.iter().any(|p| (p.ink != 0 || p.unsure) && meets(p.r, *r)));
    cut
}

/// `old` with where each part is `now`, and what is to come. Both begin with the page itself; an empty `old` is a
/// page without a past.
pub fn plan(old: &[Part], now: &[Now], new: &[Part], rules: Rules) -> Plan {
    let names: HashMap<u64, usize> = old.iter().enumerate().map(|(i, p)| (p.key, i)).collect();
    let place = |i: usize| rect(now[i].at.0, now[i].at.1, old[i].r.w, old[i].r.h);
    let mut from: Vec<Option<usize>> = vec![];
    let mut state: Vec<(How, Option<Now>)> = vec![];
    for (i, p) in new.iter().enumerate() {
        let was = names.get(&p.key).copied();
        let seen = i == 0 || meets(p.r, rules.view);
        // What nobody can see, neither before nor after, need not go anywhere.
        let idle = Some(Now { at: (p.r.x, p.r.y), speed: (0.0, 0.0), light: 1.0 });
        let way = |w: usize| (now[w].at.0 - p.r.x).hypot(now[w].at.1 - p.r.y);
        // The ground of another page is not the old one in other colours. If nothing is on it, it goes with what comes.
        let turned = i == 0 && rules.swap && old.first().is_some_and(|o| o.ink != p.ink || p.ink == 0);
        let (was, how, at) = match was {
            _ if turned => (None, How::Come, None),
            Some(w) if !seen && !meets(place(w), rules.view) => (Some(w), How::Same, idle),
            // Where nothing is painted there is no picture to move, only the old one.
            Some(w) if i > 0 && (way(w) > rules.far || !seen && !holds(rules.drawn, p.r)) => (None, if seen { How::Come } else { How::Same }, idle.filter(|_| !seen)),
            None if !seen => (None, How::Same, idle),
            None => (None, How::Come, None),
            Some(w) => {
                let o = &old[w];
                let same = o.ink == p.ink || p.live || p.unsure || o.unsure || rules.brisk || i == 0;
                (
                    Some(w),
                    if same {
                        How::Same
                    } else if o.words == p.words {
                        How::Melt
                    } else {
                        How::Turn
                    },
                    Some(now[w]),
                )
            }
        };
        from.push(was);
        state.push((how, at));
    }
    // What does as its surroundings do goes with them.
    let mut by = vec![0; new.len()];
    let mut chosen: Vec<usize> = vec![];
    for (i, p) in new.iter().enumerate() {
        let ((how, at), (above, over)) = (state[i], state[p.up]);
        // It is out of sight on a page that comes: cut out of that, it would be a piece of its own, and every gap beside it too.
        let unseen = how == How::Same && from[i].is_none() && above == How::Come && over.is_none() && !meets(p.r, rules.view);
        let as_above = || {
            how == above
                && (how == How::Same || p.late == new[p.up].late)
                && (how != How::Come || p.with == new[p.up].with && p.strip == new[p.up].strip)
                && match (at, over) {
                    (Some(a), Some(b)) => alike((&a, p.r), (&b, new[p.up].r)),
                    (None, None) => true,
                    _ => false,
                }
        };
        let along = i > 0 && (unseen || as_above());
        if along {
            by[i] = by[p.up];
        } else {
            by[i] = chosen.len();
            chosen.push(i);
        }
    }
    let items = chosen.iter().zip(cuts(new, &chosen)).map(|(i, cut)| (i, painted(new, cut))).map(|(i, cut)| Item { part: *i, was: state[*i].1, how: state[*i].0, cut }).collect();

    // The same for what is on its way out.
    let mut to: Vec<Option<Option<usize>>> = vec![Some(None); old.len()];
    let (mut melts, mut stays) = (vec![false; old.len()], vec![false; old.len()]);
    for (i, w) in from.iter().enumerate() {
        if let Some(w) = w {
            to[*w] = (state[i].0 != How::Same).then_some(Some(i));
            melts[*w] = state[i].0 == How::Melt;
            stays[*w] = melts[*w] && old[*w].solid && new[i].solid;
        }
    }
    // Something that is only out of sight on the new page goes there, and not where the rest leaves to.
    let there: HashSet<u64> = new.iter().skip(1).map(|p| p.key).collect();
    let leaves = |i: usize| to[i] == Some(None) && (i == 0 || !there.contains(&old[i].key));
    let mut chosen: Vec<usize> = vec![];
    let mut left: Vec<usize> = vec![];
    for (i, p) in old.iter().enumerate() {
        let along = i > 0 && leaves(i) && leaves(p.up) && p.strip == old[p.up].strip && alike((&now[i], p.r), (&now[p.up], old[p.up].r));
        if !along {
            chosen.push(i);
            let seen = i == 0 || meets(place(i), rules.view);
            if to[i].is_some() && seen && now[i].light > 0.01 {
                left.push(i);
            }
        }
    }
    let gone = chosen
        .iter()
        .zip(cuts(old, &chosen))
        .filter(|(i, _)| left.contains(i))
        .map(|(i, cut)| (i, painted(old, cut)))
        .map(|(i, cut)| Rest { part: *i, was: now[*i], to: to[*i].unwrap(), melts: melts[*i], stays: stays[*i], cut })
        .collect();
    Plan { items, gone, by }
}

/// Where a list stands after a change: where it stood, as far as possible, with the top of what the change is `about`
/// in view, and the rest of that if there is room.
pub fn stand(scroll: f32, about: Rect, view: f32, total: f32) -> f32 {
    const EDGE: f32 = 24.0;
    let mut s = scroll.max(about.bottom() + EDGE - view).min(about.y - EDGE);
    // With so little above it, all of that comes along.
    if s < 60.0 {
        s = 0.0;
    }
    s.clamp(0.0, (total - view).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Rect = rect(0.0, 0.0, 200.0, 400.0);
    fn page() -> Part {
        Part { r: PAGE, ..Default::default() }
    }
    fn part(key: u64, y: f32, words: u64) -> Part {
        Part { key, r: rect(10.0, y, 100.0, 20.0), words, ink: words, ..Default::default() }
    }
    fn resting(p: &[Part]) -> Vec<Now> {
        p.iter().map(|p| Now { at: (p.r.x, p.r.y), speed: (0.0, 0.0), light: 1.0 }).collect()
    }
    const RULES: Rules = Rules { swap: false, brisk: false, view: PAGE, drawn: PAGE, far: 300.0 };
    fn go(old: &[Part], new: &[Part], rules: Rules) -> Plan {
        plan(old, &resting(old), new, rules)
    }
    /// Every pixel of the page exactly once, or not at all where nothing is painted.
    fn whole(plan: &Plan, of: &[Part]) {
        for (x, y) in (0..400).flat_map(|y| (0..200).map(move |x| (x as f32 + 0.5, y as f32 + 0.5))) {
            let n = plan.items.iter().flat_map(|i| &i.cut).filter(|c| c.contains(x, y)).count();
            let bare = !of.iter().any(|p| p.ink != 0 && p.r.contains(x, y));
            assert!(n == 1 || bare && n == 0, "{x} {y}: {n}");
        }
    }

    #[test]
    fn the_pieces_around_holes_are_the_rest_and_nothing_twice() {
        let r = rect(0.0, 0.0, 60.0, 40.0);
        for holes in [vec![], vec![rect(10.0, 10.0, 20.0, 10.0)], vec![rect(-5.0, 0.0, 20.0, 90.0), rect(5.0, 5.0, 30.0, 8.0), rect(40.0, 20.0, 5.0, 5.0)], vec![r]] {
            let cut = around(r, &holes);
            for y in 0..40 {
                for x in 0..60 {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    let free = !holes.iter().any(|h| h.contains(x, y));
                    assert_eq!(cut.iter().filter(|c| c.contains(x, y)).count(), free as usize);
                }
            }
        }
        assert_eq!(around(r, &[]).len(), 1);
        assert_eq!(around(r, &[rect(10.0, 10.0, 20.0, 10.0)]).len(), 4);
    }

    #[test]
    fn nothing_new_is_nothing_to_do() {
        let p = [page(), part(1, 10.0, 7), part(2, 40.0, 8)];
        let plan = go(&p, &p, RULES);
        assert!(plan.still(&p) && plan.items.len() == 1);
    }

    #[test]
    fn a_row_that_comes_moves_the_ones_below_it_and_nothing_else() {
        let old = [page(), part(1, 10.0, 1), part(2, 40.0, 2)];
        let new = [page(), part(1, 10.0, 1), part(3, 40.0, 3), part(2, 70.0, 2)];
        let plan = go(&old, &new, RULES);
        let how: Vec<_> = plan.items.iter().map(|i| (i.part, i.how, i.was.map(|w| w.at.1))).collect();
        assert_eq!(how, [(0, How::Same, Some(0.0)), (2, How::Come, None), (3, How::Same, Some(40.0))]);
        assert!(plan.gone.is_empty() && !plan.still(&new));
        assert_eq!(plan.by, [0, 0, 1, 2]);
        whole(&plan, &new);
    }

    #[test]
    fn a_picture_stays_under_the_one_that_comes() {
        let page = |ink: u64, solid: bool| [Part { r: rect(0.0, 0.0, 100.0, 100.0), ..Default::default() }, Part { key: 5, r: rect(10.0, 10.0, 50.0, 50.0), ink, solid, ..Default::default() }];
        let at = |p: &[Part]| p.iter().map(|p| Now { at: (p.r.x, p.r.y), speed: (0.0, 0.0), light: 1.0 }).collect::<Vec<_>>();
        let view = rect(0.0, 0.0, 100.0, 100.0);
        let rules = Rules { swap: false, brisk: false, view, drawn: view, far: 50.0 };
        let stays = |a: &[Part], b: &[Part]| plan(a, &at(a), b, rules).gone.iter().map(|g| (g.melts, g.stays)).collect::<Vec<_>>();
        assert_eq!(stays(&page(1, true), &page(2, true)), [(true, true)]);
        // The small sign that stands for a missing one does not fill anything.
        assert_eq!(stays(&page(1, false), &page(2, true)), [(true, false)]);
        assert!(stays(&page(1, true), &page(1, true)).is_empty());
    }
    #[test]
    fn other_words_turn_and_other_colours_melt() {
        let old = [page(), part(1, 10.0, 1), part(2, 40.0, 2)];
        let new = [page(), part(1, 10.0, 9), Part { ink: 5, ..part(2, 40.0, 2) }];
        let plan = go(&old, &new, RULES);
        assert_eq!(plan.items.iter().map(|i| i.how).collect::<Vec<_>>(), [How::Same, How::Turn, How::Melt]);
        assert_eq!(plan.gone.iter().map(|g| (g.to, g.melts)).collect::<Vec<_>>(), [(Some(1), false), (Some(2), true)]);
        // Under somebody's fingers nothing waits for a fade.
        assert!(go(&old, &new, Rules { brisk: true, ..RULES }).still(&new));
        let live = new.map(|p| Part { live: true, ..p });
        assert!(go(&old, &live, RULES).still(&live));
    }

    #[test]
    fn what_belongs_to_no_part_changes_with_the_page_only() {
        let (old, new) = ([page()], [Part { words: 3, ink: 3, ..page() }]);
        assert!(go(&old, &new, RULES).still(&new));
        assert_eq!(go(&old, &new, Rules { swap: true, ..RULES }).items[0].how, How::Come);
        // What looks the same stays, on whatever page.
        assert!(go(&new, &new, Rules { swap: true, ..RULES }).still(&new));
    }

    #[test]
    fn what_goes_takes_only_its_own_pixels_along() {
        // A row with a picture in it that stays.
        let old = [page(), part(1, 10.0, 1), Part { up: 1, r: rect(12.0, 12.0, 8.0, 8.0), ..part(2, 0.0, 2) }];
        let new = [page(), Part { r: rect(50.0, 50.0, 8.0, 8.0), ..part(2, 0.0, 2) }];
        let plan = go(&old, &new, RULES);
        assert_eq!(plan.gone.len(), 1);
        assert!(!plan.gone[0].cut.iter().any(|r| r.contains(15.0, 15.0)) && plan.gone[0].cut.iter().any(|r| r.contains(90.0, 15.0)));
        assert_eq!(plan.items[1].was.unwrap().at, (12.0, 12.0));
        // A whole row goes as one piece.
        assert_eq!(go(&old, &[page()], RULES).gone.len(), 1);
    }

    #[test]
    fn a_change_halfway_starts_from_where_things_are() {
        let p = [page(), part(1, 100.0, 1)];
        let half = [resting(&p)[0], Now { at: (10.0, 60.0), speed: (0.0, 400.0), light: 0.4 }];
        let plan = plan(&p, &half, &p, RULES);
        assert_eq!(plan.items[1].was, Some(half[1]));
        assert_eq!(plan.items[1].how, How::Same);
        // Leaving again it is no brighter than it was.
        let back = super::plan(&p, &half, &[page()], RULES);
        assert_eq!((back.gone[0].was.light, back.gone[0].to), (0.4, None));
    }

    #[test]
    fn nobody_travels_across_the_whole_list_or_out_of_sight() {
        let tall = Part { r: rect(0.0, 0.0, 200.0, 4000.0), ..page() };
        let rules = Rules { far: 100.0, ..RULES };
        let far = go(&[tall, part(1, 10.0, 1)], &[tall, part(1, 300.0, 1)], rules);
        assert_eq!((far.items[1].how, far.gone[0].to), (How::Come, None));
        let below = [tall, part(1, 2000.0, 1), part(2, 2100.0, 2)];
        assert!(go(&below, &[tall, part(1, 3000.0, 1), part(3, 3100.0, 2)], rules).gone.is_empty());
        // One that slides out of the view leaves as the picture it was.
        let out = go(&[tall, part(1, 380.0, 1)], &[tall, part(1, 440.0, 1)], rules);
        assert!(out.items.len() == 1 && out.gone.len() == 1);
        // Unless it is painted there too: then it goes itself, and can be called back on the way.
        let near = go(&[tall, part(1, 380.0, 1)], &[tall, part(1, 440.0, 1)], Rules { drawn: rect(0.0, 0.0, 200.0, 600.0), ..rules });
        assert!(near.gone.is_empty() && near.items[1].how == How::Same && near.items[1].was.unwrap().at.1 == 380.0);
        // Also when all of the page goes: it does not leave with that.
        let ground = |ink| Part { ink, ..tall };
        let old = [ground(1), part(1, 380.0, 1), part(2, 40.0, 2)];
        let out = go(&old, &[ground(5), part(1, 440.0, 1)], Rules { swap: true, ..rules });
        assert_eq!(out.gone.iter().map(|g| g.part).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn what_opens_under_a_heading_is_not_part_of_what_comes_with_the_page() {
        let new = [page(), part(1, 10.0, 1), Part { with: 1, ..part(2, 40.0, 2) }, Part { with: 1, ..part(3, 70.0, 3) }];
        let plan = go(&[page(), part(1, 90.0, 1)], &new, Rules { swap: true, ..RULES });
        // The heading moves, and each thing under it is free to go along with it.
        assert_eq!(plan.items.iter().map(|i| (i.part, i.how)).collect::<Vec<_>>(), [(0, How::Come), (1, How::Same), (2, How::Come), (3, How::Come)]);
    }

    #[test]
    fn what_nobody_sees_of_a_page_that_comes_is_not_cut_out_of_it() {
        // Another page in the same place, and it goes on far below what can be seen.
        let rules = Rules { swap: true, view: rect(0.0, 0.0, 200.0, 100.0), ..RULES };
        let row = |key, y, words, up| Part { up, ..part(key, y, words) };
        let new = [Part { ink: 1, ..page() }, part(5, 10.0, 5), part(6, 90.0, 6), part(7, 200.0, 7), row(8, 205.0, 8, 3), part(9, 300.0, 9)];
        let p = go(&[page(), part(1, 10.0, 1)], &new, rules);
        assert_eq!((p.items.len(), &p.by[..]), (1, &[0; 6][..]));
        assert_eq!((p.items[0].how, &p.items[0].cut[..]), (How::Come, &[PAGE][..]), "one picture, one piece");
        // The page stays, so what is out of sight stays with it, and what comes takes along what lies in it.
        let new = [page(), Part { r: rect(10.0, 50.0, 100.0, 200.0), ..part(5, 50.0, 5) }, row(6, 60.0, 6, 1), row(7, 180.0, 7, 1), part(8, 300.0, 8)];
        let p = go(&[page()], &new, Rules { swap: false, ..rules });
        assert_eq!(p.by, [0, 1, 1, 1, 0]);
        whole(&p, &new);
    }
    #[test]
    fn a_page_of_a_strip_comes_and_goes_by_itself() {
        let on = |key, y| Part { strip: 7, ..part(key, y, key) };
        let (old, new) = ([page(), on(1, 10.0), on(2, 40.0)], [page(), on(3, 10.0), on(4, 40.0)]);
        // With another page as well, or without.
        for swap in [false, true] {
            let plan = go(&old, &new, Rules { swap, ..RULES });
            assert_eq!((plan.items.iter().filter(|i| i.how == How::Come && i.part > 0).count(), plan.gone.iter().filter(|g| g.part > 0).count()), (2, 2));
        }
        let at = |page| [Strip { key: 7, page, step: (30.0, 0.0) }];
        assert_eq!([Strip::way(&at(5), &at(9), 7), Strip::way(&at(5), &at(4), 7), Strip::way(&at(5), &at(5), 7)], [(30.0, 0.0), (-30.0, 0.0), (0.0, 0.0)]);
        assert_eq!((Strip::way(&[], &at(5), 7), Strip::way(&at(5), &at(6), 0)), ((0.0, 0.0), (0.0, 0.0)));
    }
    #[test]
    fn overlapping_parts_share_no_pixels() {
        let a = [page(), part(1, 10.0, 1), Part { r: rect(60.0, 15.0, 100.0, 20.0), ..part(2, 0.0, 2) }];
        let plan = go(&[page()], &a, RULES);
        whole(&plan, &a);
        assert!(plan.items[0].cut.is_empty(), "the page is bare");
        let a = [Part { ink: 1, ..page() }, a[1], a[2]];
        whole(&go(&[page()], &a, RULES), &a);
    }

    #[test]
    fn a_list_keeps_its_place_and_shows_what_changed() {
        let card = |y, h| rect(0.0, y, 100.0, h);
        // It fits, and is in view already.
        assert_eq!(stand(0.0, card(90.0, 200.0), 500.0, 900.0), 0.0);
        assert_eq!(stand(120.0, card(200.0, 200.0), 500.0, 900.0), 120.0);
        // From the end of a long step to the top of the next.
        assert_eq!(stand(400.0, card(150.0, 300.0), 500.0, 1000.0), 126.0);
        // Further down than can be seen.
        assert_eq!(stand(0.0, card(400.0, 200.0), 500.0, 1000.0), 124.0);
        // Longer than the view: its beginning counts. And never beyond the end.
        assert_eq!(stand(0.0, card(200.0, 900.0), 500.0, 1300.0), 176.0);
        assert_eq!(stand(300.0, card(300.0, 50.0), 500.0, 400.0), 0.0);
    }
}
