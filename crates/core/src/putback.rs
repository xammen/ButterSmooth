// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Putting windows back: which program to start when, which of the windows that appear is which, and what to do about those
//! that move on their own. It is told what is open and says what to do; it knows neither Windows nor the time.
use crate::places::{Goal, Stands};
use crate::resume::{remembers, Noted, Opens};
use std::collections::HashMap;

/// An open window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub hwnd: isize,
    pub app: String,
    pub words: Vec<u32>,
    /// What Explorer shows in it.
    pub folder: Option<String>,
    pub fixed: bool,
    pub goal: Goal,
    /// Somebody has it in their hand.
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    /// Open this one of the noted windows.
    Start(usize),
    /// This window belongs there.
    Put(isize, Goal),
}

/// Why an app is not back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is not on this computer any more.
    Gone,
    /// It did not want to begin.
    Refused,
    /// No window came.
    Late,
}

/// So long a program has to show a window. Big ones take half a minute when the computer has just begun.
pub const LIMIT: f32 = 45.0;
/// If nothing else is going on any more it has the computer to itself, and this is enough: so long since it was started, and so
/// long since anything happened.
const ALONE: (f32, f32) = (30.0, 12.0);
/// So many at once: together they are quicker than one after the other, but not all of them.
const ABREAST: usize = 3;
/// Between two starts, so that they do not all want the disk in the same moment.
const APART: f32 = 0.35;
/// A window that goes so soon was only the picture shown while the program starts.
const SPLASH: f32 = 12.0;
/// Some programs put their window where they had it themselves, a moment after it is there. So it is looked at again.
const AGAIN: [f32; 3] = [0.3, 1.2, 3.0];
/// An app that opens all its windows by itself gets so long after the first of them.
const REST: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Waits,
    /// It was asked for, then.
    Asked(f32),
    /// Its window is there since then, was put in its place so often, and is looked at again at that time.
    Here {
        hwnd: isize,
        since: f32,
        puts: usize,
        next: Option<f32>,
    },
    /// Nothing more to do. The window, if it is known.
    Done(Option<isize>),
    Failed(Why),
}
impl Phase {
    fn window(self) -> Option<isize> {
        match self {
            Phase::Here { hwnd, .. } => Some(hwnd),
            Phase::Done(h) => h,
            _ => None,
        }
    }
    fn over(self) -> bool {
        matches!(self, Phase::Done(_) | Phase::Failed(_))
    }
    /// It is where it belongs, as far as anybody can see.
    fn there(self) -> bool {
        matches!(self, Phase::Done(_)) || matches!(self, Phase::Here { puts, .. } if puts > 0)
    }
}

/// How far it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// Apps that are back, of how many.
    pub done: usize,
    pub of: usize,
    /// The one that is awaited, by its place in `apps`.
    pub opening: Option<usize>,
}
/// How it went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct End {
    pub done: usize,
    pub of: usize,
    /// The names of those that are not back.
    pub failed: Vec<String>,
    /// Somebody has stopped it.
    pub stopped: bool,
}

#[derive(Clone, Debug)]
pub struct Putting {
    noted: Vec<Noted>,
    goals: Vec<Option<Goal>>,
    /// The apps in the order they are counted, and the windows of each.
    apps: Vec<(String, Vec<usize>)>,
    phases: Vec<Phase>,
    /// Windows that were open before and are none of ours.
    others: Vec<isize>,
    began: Option<f32>,
    /// When something was last started or came.
    news: f32,
    stopped: bool,
}

/// How alike a noted window and an open one of the same app are.
fn alike(n: &Noted, o: &Open) -> usize {
    let words = n.words.iter().filter(|w| o.words.contains(w)).count();
    match &n.opens {
        Opens::Folder(f) => match &o.folder {
            Some(g) if g.eq_ignore_ascii_case(f) => 1000,
            _ => 0,
        },
        _ => words,
    }
}
/// Which open window each of the noted ones is, among those of `free`: the most alike first, then in the order they come.
/// `sure`: only those nobody can take for another one, because each of a folder's or document's windows is wanted.
fn pair(noted: &[Noted], who: &[usize], open: &[&Open]) -> Vec<(usize, isize)> {
    let mut all: Vec<(usize, usize, usize)> = vec![];
    for i in who {
        for (n, o) in open.iter().enumerate().filter(|(_, o)| o.app == noted[*i].app && (!o.fixed || noted[*i].fixed)) {
            all.push((alike(&noted[*i], o), *i, n));
        }
    }
    all.sort_by_key(|(s, i, n)| (std::cmp::Reverse(*s), *i, *n));
    let (mut out, mut used): (Vec<(usize, isize)>, Vec<usize>) = (vec![], vec![]);
    for (_, i, n) in all {
        if !used.contains(&n) && !out.iter().any(|o| o.0 == i) {
            used.push(n);
            out.push((i, open[n].hwnd));
        }
    }
    out
}
/// Another folder is another window, however much it is of the same app.
fn other_folder(n: &Noted, o: &Open) -> bool {
    matches!((&n.opens, &o.folder), (Opens::Folder(a), Some(b)) if !a.eq_ignore_ascii_case(b))
}

impl Putting {
    /// `goals`: where each belongs now. `open`: what is open already; of that nothing is opened again.
    pub fn new(noted: Vec<Noted>, goals: Vec<Option<Goal>>, open: &[Open]) -> Putting {
        let mut apps: Vec<(String, Vec<usize>)> = vec![];
        for (i, n) in noted.iter().enumerate() {
            match apps.iter_mut().find(|a| a.0 == n.app) {
                Some(a) => a.1.push(i),
                None => apps.push((n.app.clone(), vec![i])),
            }
        }
        let mut phases = vec![Phase::Waits; noted.len()];
        let all: Vec<usize> = (0..noted.len()).collect();
        let free: Vec<&Open> = open.iter().collect();
        for (i, h) in pair(&noted, &all, &free) {
            // A folder that is not open yet gets a window of its own.
            if !open.iter().any(|o| o.hwnd == h && other_folder(&noted[i], o)) {
                phases[i] = Phase::Here { hwnd: h, since: f32::NEG_INFINITY, puts: 0, next: Some(0.0) };
            }
        }
        let ours: Vec<isize> = phases.iter().filter_map(|p| p.window()).collect();
        let others = open.iter().map(|o| o.hwnd).filter(|h| !ours.contains(h)).collect();
        Putting { noted, goals, apps, phases, others, began: None, news: 0.0, stopped: false }
    }
    pub fn noted(&self) -> &[Noted] {
        &self.noted
    }
    /// The first window of each app, for its icon and its name.
    pub fn apps(&self) -> impl Iterator<Item = &Noted> {
        self.apps.iter().map(|a| &self.noted[a.1[0]])
    }
    /// Windows that were there before and do not belong to it.
    pub fn others(&self) -> &[isize] {
        &self.others
    }
    /// Which window is which, front to back.
    pub fn windows(&self) -> Vec<isize> {
        self.phases.iter().filter_map(|p| p.window()).collect()
    }
    pub fn window(&self, i: usize) -> Option<isize> {
        self.phases.get(i).and_then(|p| p.window())
    }
    /// Whether this window is one that was opened for it.
    pub fn owns(&self, h: isize) -> bool {
        self.phases.iter().any(|p| p.window() == Some(h))
    }
    /// Whether an app is started once, and brings all its windows along.
    fn once(&self, i: usize) -> bool {
        remembers(&self.noted[i].exe)
    }
    /// It could not be started.
    pub fn failed(&mut self, i: usize, why: Why) {
        let once = self.once(i);
        let app = self.noted[i].app.clone();
        for (n, p) in self.phases.iter_mut().enumerate() {
            if n == i || once && self.noted[n].app == app && !p.there() {
                *p = Phase::Failed(why);
            }
        }
    }
    pub fn stop(&mut self) {
        self.stopped = true;
        self.phases.iter_mut().filter(|p| !p.over()).for_each(|p| *p = if p.there() { Phase::Done(p.window()) } else { Phase::Failed(Why::Late) });
    }

    /// What to do now. `open`: all windows that can be seen.
    pub fn step(&mut self, now: f32, open: &[Open]) -> Vec<Do> {
        let mut out = vec![];
        if self.stopped {
            return out;
        }
        self.began.get_or_insert(now);
        self.look_again(now, open, &mut out);
        self.welcome(now, open, &mut out);
        self.give_up(now);
        self.start(now, &mut out);
        out
    }
    /// Those that are there: still, and still where they were put?
    fn look_again(&mut self, now: f32, open: &[Open], out: &mut Vec<Do>) {
        for i in 0..self.phases.len() {
            let Phase::Here { hwnd, since, puts, next } = self.phases[i] else { continue };
            let Some(o) = open.iter().find(|o| o.hwnd == hwnd) else {
                // Only the picture it shows while it starts, or somebody has closed it.
                self.phases[i] = if now - since < SPLASH { Phase::Asked(since) } else { Phase::Done(None) };
                continue;
            };
            if o.held {
                self.phases[i] = Phase::Done(Some(hwnd));
                continue;
            }
            let Some(goal) = self.goals[i] else {
                self.phases[i] = if puts == 0 { Phase::Here { hwnd, since, puts: 1, next: Some(now + AGAIN[1]) } } else { Phase::Done(Some(hwnd)) };
                continue;
            };
            if next.is_some_and(|t| now < t) {
                continue;
            }
            let right = arrived(&goal, &o.goal);
            if !right && puts < AGAIN.len() {
                out.push(Do::Put(hwnd, goal));
            }
            self.phases[i] = match AGAIN.get(puts) {
                // One that was there all the time stays where it is put.
                Some(_) if right && since == f32::NEG_INFINITY => Phase::Done(Some(hwnd)),
                Some(wait) => Phase::Here { hwnd, since, puts: puts + 1, next: Some(now + wait) },
                None => Phase::Done(Some(hwnd)),
            };
        }
    }
    /// Windows that have come.
    fn welcome(&mut self, now: f32, open: &[Open], out: &mut Vec<Do>) {
        let free: Vec<&Open> = open.iter().filter(|o| !self.others.contains(&o.hwnd) && !self.owns(o.hwnd)).collect();
        if free.is_empty() {
            return;
        }
        let who: Vec<usize> = (0..self.phases.len()).filter(|i| matches!(self.phases[*i], Phase::Asked(_))).collect();
        for (i, h) in pair(&self.noted, &who, &free) {
            let o = free.iter().find(|o| o.hwnd == h);
            let right = o.is_some_and(|o| self.goals[i].is_none_or(|g| arrived(&g, &o.goal)));
            if let (Some(g), false) = (self.goals[i], right) {
                out.push(Do::Put(h, g));
            }
            self.phases[i] = Phase::Here { hwnd: h, since: now, puts: 1, next: Some(now + AGAIN[0]) };
            self.news = now;
        }
    }
    fn give_up(&mut self, now: f32) {
        let mut first: HashMap<&str, f32> = HashMap::new();
        for (i, p) in self.phases.iter().enumerate() {
            if let Phase::Here { since, .. } = p {
                let t = first.entry(&self.noted[i].app).or_insert(*since);
                *t = t.min(*since);
            }
        }
        let done: Vec<&str> = self.phases.iter().enumerate().filter(|(_, p)| matches!(p, Phase::Done(Some(_)))).map(|(i, _)| self.noted[i].app.as_str()).collect();
        let mut late = vec![];
        for (i, p) in self.phases.iter().enumerate() {
            let Phase::Asked(t) = p else { continue };
            let app = self.noted[i].app.as_str();
            // It has opened as many windows as it wanted to. What was in the others may be in one of them now.
            let rest = self.once(i) && (done.contains(&app) || first.get(app).is_some_and(|f| now - f > REST));
            if rest {
                late.push((i, Phase::Done(None)));
            } else if now - t > LIMIT || now - t > ALONE.0 && now - self.news > ALONE.1 {
                late.push((i, Phase::Failed(Why::Late)));
            }
        }
        late.into_iter().for_each(|(i, p)| self.phases[i] = p);
    }
    fn start(&mut self, now: f32, out: &mut Vec<Do>) {
        let busy: Vec<f32> = (0..self.phases.len())
            .filter_map(|i| if let Phase::Asked(t) = self.phases[i] { Some((i, t)) } else { None })
            // All windows of an app that is started once are one start.
            .filter(|(i, _)| !self.once(*i) || !(0..*i).any(|n| self.noted[n].app == self.noted[*i].app && matches!(self.phases[n], Phase::Asked(_))))
            .map(|x| x.1)
            .collect();
        if busy.len() >= ABREAST || busy.iter().any(|t| now - t < APART) {
            return;
        }
        // From the back, so that what was in front comes last and lies on top.
        let Some(i) = (0..self.phases.len()).rev().find(|i| self.phases[*i] == Phase::Waits) else { return };
        self.phases[i] = Phase::Asked(now);
        self.news = now;
        out.push(Do::Start(i));
        if self.once(i) {
            for n in 0..self.phases.len() {
                if self.noted[n].app == self.noted[i].app && self.phases[n] == Phase::Waits {
                    self.phases[n] = Phase::Asked(now);
                }
            }
        }
    }

    pub fn progress(&self) -> Progress {
        let back = |a: &(String, Vec<usize>)| a.1.iter().all(|i| self.phases[*i].there()) && a.1.iter().any(|i| self.phases[*i].window().is_some());
        // The one that was started last of those that are not there yet: one that hangs would hide all the others.
        let asked = |a: &(String, Vec<usize>)| a.1.iter().filter_map(|i| if let Phase::Asked(t) = self.phases[*i] { Some(t) } else { None }).reduce(f32::min);
        let opening = self.apps.iter().enumerate().filter_map(|(n, a)| Some((n, asked(a)?))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        Progress { done: self.apps.iter().filter(|a| back(a)).count(), of: self.apps.len(), opening }
    }
    /// How it went, once every app is back or has been given up. Those that are back may still be looked at (`busy`).
    pub fn end(&self) -> Option<End> {
        if !self.phases.iter().all(|p| p.over() || p.there()) {
            return None;
        }
        // An app counts as back with at least one of its windows.
        let back = |a: &&(String, Vec<usize>)| a.1.iter().any(|i| self.phases[*i].there());
        let failed = self.apps.iter().filter(|a| !back(a)).map(|a| self.noted[a.1[0]].name.clone()).collect();
        Some(End { done: self.apps.iter().filter(back).count(), of: self.apps.len(), failed, stopped: self.stopped })
    }
    /// Whether there is still something to look at.
    pub fn busy(&self) -> bool {
        !self.phases.iter().all(|p| p.over())
    }
    /// Those that failed, by their number in the list, and why.
    pub fn why(&self, i: usize) -> Option<Why> {
        match self.phases.get(i) {
            Some(Phase::Failed(w)) => Some(*w),
            _ => None,
        }
    }
}

/// Is it where it belongs?
fn arrived(to: &Goal, is: &Goal) -> bool {
    to.stands == is.stands
        && match to.stands {
            Stands::Normal => to.at == is.at,
            Stands::Maximised => to.screen == is.screen,
            // Nobody sees the difference before it is opened, and then it is where it was put.
            Stands::Minimised => true,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::{area, Area};
    use crate::resume::tests::noted;

    fn goal(x: i32) -> Goal {
        Goal { at: area(x, 100, 800, 600), ..Default::default() }
    }
    fn open(hwnd: isize, app: &str, at: Goal) -> Open {
        Open { hwnd, app: app.into(), goal: at, ..Default::default() }
    }
    /// A desktop on which programs do what they are told, more or less.
    struct Desk {
        t: f32,
        p: Putting,
        open: Vec<Open>,
        /// App, seconds until its window, how many windows.
        slow: HashMap<&'static str, (f32, usize)>,
        coming: Vec<(f32, String)>,
        started: Vec<(f32, String)>,
        number: isize,
    }
    impl Desk {
        fn new(apps: &[&'static str], open: Vec<Open>) -> Desk {
            let n: Vec<Noted> = apps.iter().map(|a| noted(a)).collect();
            let goals = (0..n.len()).map(|i| Some(goal(100 * i as i32))).collect();
            Desk { t: 0.0, p: Putting::new(n, goals, &open), open, slow: HashMap::new(), coming: vec![], started: vec![], number: 100 }
        }
        fn turn(&mut self) {
            for d in self.p.step(self.t, &self.open) {
                match d {
                    Do::Start(i) => {
                        let app = self.p.noted()[i].app.clone();
                        self.started.push((self.t, app.clone()));
                        let (wait, n) = self.slow.get(app.as_str()).copied().unwrap_or((0.5, 1));
                        (0..n).for_each(|k| self.coming.push((self.t + wait + k as f32 * 0.4, app.clone())));
                    }
                    Do::Put(h, g) => self.open.iter_mut().filter(|o| o.hwnd == h).for_each(|o| o.goal = g),
                }
            }
            self.t += 0.1;
            for (at, app) in std::mem::take(&mut self.coming) {
                if at <= self.t {
                    self.number += 1;
                    self.open.push(open(self.number, &app, goal(-5)));
                } else {
                    self.coming.push((at, app));
                }
            }
        }
        fn run(&mut self, secs: f32) {
            let to = self.t + secs;
            while self.t < to {
                self.turn();
            }
        }
        fn at(&self, app: &str) -> Vec<Area> {
            self.open.iter().filter(|o| o.app == app).map(|o| o.goal.at).collect()
        }
    }

    #[test]
    fn everything_comes_back_to_its_place() {
        let mut d = Desk::new(&["A", "B", "C", "D", "E"], vec![]);
        assert_eq!(d.p.progress(), Progress { done: 0, of: 5, opening: None });
        d.turn();
        assert_eq!(d.p.progress().opening, Some(4), "from the back");
        d.run(6.0);
        assert_eq!(d.p.end(), Some(End { done: 5, of: 5, ..Default::default() }));
        for (i, a) in ["A", "B", "C", "D", "E"].iter().enumerate() {
            assert_eq!(d.at(a), [goal(100 * i as i32).at]);
        }
        assert_eq!(d.started.last().unwrap().1, "A", "what was in front comes last");
        assert!(d.p.busy(), "some move once more by themselves");
        d.run(2.0);
        assert!(!d.p.busy());
        assert!(d.p.step(99.0, &d.open).is_empty(), "nothing is left to do");
    }
    #[test]
    fn a_slow_one_holds_up_nobody() {
        let mut d = Desk::new(&["A", "B", "Slow"], vec![]);
        d.slow.insert("Slow", (20.0, 1));
        d.run(5.0);
        assert_eq!(d.p.progress(), Progress { done: 2, of: 3, opening: Some(2) });
        assert!(d.p.end().is_none());
        d.run(20.0);
        assert_eq!(d.p.end().unwrap().done, 3);
        // And there are never more than a few under way.
        let mut d = Desk::new(&["A", "B", "C", "D", "E", "F"], vec![]);
        ["A", "B", "C", "D", "E", "F"].iter().for_each(|a| _ = d.slow.insert(a, (5.0, 1)));
        d.run(4.0);
        assert_eq!(d.started.len(), ABREAST);
    }
    #[test]
    fn one_that_never_comes_is_named() {
        let mut d = Desk::new(&["A", "Blender", "C", "D"], vec![]);
        d.slow.insert("Blender", (9999.0, 1));
        d.run(LIMIT + 5.0);
        assert_eq!(d.p.end(), Some(End { done: 3, of: 4, failed: vec!["Blender".into()], stopped: false }));
        // With nothing else to wait for the end is said sooner.
        let mut d = Desk::new(&["A", "Blender", "C", "D"], vec![]);
        d.slow.insert("Blender", (9999.0, 1));
        d.run(ALONE.0 - 2.0);
        assert!(d.p.end().is_none());
        d.run(4.0);
        assert_eq!(d.p.end().unwrap().failed, ["Blender"]);
        // And it does not stand in front of the others that are opening.
        let mut d = Desk::new(&["A", "B", "C", "Blender"], vec![]);
        d.slow.insert("Blender", (9999.0, 1));
        d.slow.insert("A", (10.0, 1));
        d.run(5.0);
        assert_eq!(d.p.progress().opening, Some(0));
        // One that is not there any more does not take any time.
        let mut d = Desk::new(&["A", "Blender"], vec![]);
        d.p.failed(1, Why::Gone);
        d.run(3.0);
        assert_eq!((d.p.end().unwrap().failed, d.p.why(1), d.started.len()), (vec!["Blender".to_string()], Some(Why::Gone), 1));
    }
    #[test]
    fn what_is_open_is_not_opened_again() {
        let mut d = Desk::new(&["A", "B"], vec![open(1, "A", goal(777)), open(2, "Other", goal(5))]);
        d.run(3.0);
        assert_eq!(d.started.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(), ["B"]);
        assert_eq!(d.at("A"), [goal(0).at], "but it goes to its place");
        assert_eq!((d.at("Other"), d.p.others()), (vec![goal(5).at], [2].as_slice()));
    }
    #[test]
    fn a_splash_screen_is_not_the_window() {
        let mut d = Desk::new(&["A"], vec![]);
        d.slow.insert("A", (99.0, 0));
        d.turn();
        // One that cannot be resized is not touched.
        d.open.push(Open { fixed: true, ..open(50, "A", goal(-1)) });
        d.run(1.0);
        assert_eq!((d.at("A"), d.p.progress().done), (vec![goal(-1).at], 0));
        // One that looks like a real one goes again, and the next is taken for it.
        d.open = vec![open(51, "A", goal(-1))];
        d.run(1.0);
        assert_eq!(d.p.progress().done, 1);
        d.open.clear();
        d.turn();
        assert_eq!(d.p.progress().done, 0);
        d.open.push(open(52, "A", goal(-1)));
        d.run(1.0);
        assert_eq!((d.at("A"), d.p.window(0)), (vec![goal(0).at], Some(52)));
    }
    #[test]
    fn one_that_moves_by_itself_is_put_back_and_one_in_a_hand_is_left() {
        let mut d = Desk::new(&["A", "B"], vec![]);
        d.run(1.5);
        d.open.iter_mut().for_each(|o| o.goal = goal(999));
        d.run(2.0);
        assert_eq!((d.at("A"), d.at("B")), (vec![goal(0).at], vec![goal(100).at]));
        let mut d = Desk::new(&["A"], vec![]);
        d.run(1.0);
        d.open[0].held = true;
        d.open[0].goal = goal(999);
        d.turn();
        d.open[0].held = false;
        d.run(5.0);
        assert_eq!(d.at("A"), [goal(999).at]);
        // Nobody fights with a program for ever.
        let mut d = Desk::new(&["A"], vec![]);
        let mut puts = 0;
        for _ in 0..200 {
            d.turn();
            puts += d.open.iter().filter(|o| o.goal != goal(-5)).count();
            d.open.iter_mut().for_each(|o| o.goal = goal(-5));
        }
        assert!(puts <= AGAIN.len() + 1 && !d.p.busy(), "{puts}");
    }
    #[test]
    fn a_browser_is_started_once_and_brings_what_it_wants() {
        let browser = |n: usize| {
            let v = (0..n).map(|_| Noted { exe: "chrome.exe".into(), ..noted("Chrome") }).collect::<Vec<_>>();
            let mut d = Desk::new(&[], vec![]);
            d.p = Putting::new(v, (0..n as i32).map(|i| Some(goal(100 * i))).collect(), &[]);
            d
        };
        let mut d = browser(3);
        d.slow.insert("Chrome", (1.0, 3));
        d.run(4.0);
        assert_eq!(d.started.len(), 1);
        assert_eq!(d.at("Chrome").len(), 3);
        assert_eq!(d.p.end(), Some(End { done: 1, of: 1, ..Default::default() }));
        // It was told to begin with an empty page: one window is all there is.
        let mut d = browser(3);
        d.run(8.0);
        assert_eq!((d.started.len(), d.p.end()), (1, Some(End { done: 1, of: 1, ..Default::default() })));
    }
    #[test]
    fn windows_of_one_app_are_told_apart() {
        let doc = |title: &str| Noted { words: crate::resume::words(title), ..noted("Word") };
        let v = vec![doc("Letter to Paul - Word"), doc("Invoice March - Word")];
        let o = |h, title: &str| Open { words: crate::resume::words(title), ..open(h, "Word", goal(-1)) };
        let p = Putting::new(v, vec![Some(goal(0)), Some(goal(100))], &[o(1, "Invoice March - Word"), o(2, "Letter to Paul - Word")]);
        assert_eq!((p.window(0), p.window(1)), (Some(2), Some(1)));
    }
    #[test]
    fn a_folder_gets_a_window_of_its_own() {
        let folder = |f: &str| Noted { opens: Opens::Folder(f.into()), ..noted("Explorer") };
        let there = |h, f: &str| Open { folder: Some(f.into()), ..open(h, "Explorer", goal(-1)) };
        let mut p = Putting::new(vec![folder(r"D:\A"), folder(r"D:\B")], vec![Some(goal(0)), Some(goal(100))], &[there(1, r"D:\C"), there(2, r"d:\b")]);
        assert_eq!((p.window(0), p.window(1), p.others()), (None, Some(2), [1].as_slice()));
        assert!(p.step(0.0, &[there(1, r"D:\C"), there(2, r"d:\b")]).contains(&Do::Start(0)));
    }
    #[test]
    fn it_can_be_stopped() {
        let mut d = Desk::new(&["A", "B", "C", "D", "E", "F"], vec![]);
        d.run(0.9);
        let started = d.started.len();
        d.p.stop();
        d.run(5.0);
        assert_eq!(d.started.len(), started);
        let e = d.p.end().unwrap();
        assert!(e.stopped && e.done < 6 && e.of == 6);
    }
    #[test]
    fn an_app_without_a_place_opens_where_it_likes() {
        let mut d = Desk::new(&["A"], vec![]);
        d.p = Putting::new(vec![noted("A")], vec![None], &[]);
        d.run(5.0);
        assert_eq!((d.at("A"), d.p.end().unwrap().done, d.p.busy()), (vec![goal(-5).at], 1, false));
    }
    #[test]
    fn minimised_ones_do_not_have_to_be_seen_anywhere() {
        let to = Goal { stands: Stands::Minimised, ..goal(5) };
        assert!(arrived(&to, &Goal { stands: Stands::Minimised, ..goal(900) }) && !arrived(&to, &goal(5)));
        let max = Goal { stands: Stands::Maximised, screen: 1, ..goal(5) };
        assert!(arrived(&max, &Goal { at: area(0, 0, 9, 9), ..max }) && !arrived(&max, &Goal { screen: 0, ..max }));
    }
}
