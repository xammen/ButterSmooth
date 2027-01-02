// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The notifications that wait. They open from the bell beside the clock, which is there for as long as there are any.
use crate::logo::Still;
use crate::notes::Noting;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::i18n::tr;
use smooth_core::tips::Tip;
use smooth_core::{rect, Rect};
use smooth_platform::notify::Note;
use std::collections::HashMap;

const W: f32 = 372.0;
const SIDE: f32 = 22.0;
const TOP: f32 = 16.0;
const HEAD: f32 = 32.0;
const UNDER: f32 = 6.0;
const NOTE: f32 = 52.0;
/// More of them are scrolled.
const MOST: f32 = 8.5;
/// The line that takes something back.
const FOOT: f32 = 44.0;
/// The tip there.
const SAYS: f32 = 34.0;
/// So many of one app, when there are others too. One more than that is shown as well instead of being announced.
const FEW: usize = 3;
/// Where the words of one begin, what its cross takes on the right, and the sign that it says more.
const WORDS: f32 = 42.0;
const CROSS: f32 = 24.0;
const SIGN: f32 = 22.0;
/// How much of a very long text is shown at most.
const TALL: f32 = 204.0;
const REST: f32 = 150.0;
const ROW: f32 = 40.0;
/// How far the light of a row reaches past its words.
const REACH: f32 = 8.0;

/// A new version of the program has a row of its own, over the others.
fn news(st: &State) -> f32 {
    if st.update.newer().is_some() {
        ROW
    } else {
        0.0
    }
}
fn foot(st: &State) -> f32 {
    if st.noted.muted.is_some() {
        FOOT
    } else if st.tip == Some(Tip::Mute) {
        SAYS
    } else {
        0.0
    }
}
fn end(st: &State) -> f32 {
    if st.notes_denied {
        ROW
    } else {
        0.0
    }
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let w = W.min(ctx.w - 24.0);
    let list = if st.notes.is_empty() { REST } else { tall(st, sh, w - 2.0 * SIDE).min(MOST * NOTE) };
    (w, (TOP + HEAD + UNDER + news(st) + list + foot(st) + end(st) + TOP - 4.0).min(ctx.h - 24.0))
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(SIDE, 0.0);
    a.cut_top(TOP);
    a.cut_bottom(TOP - 4.0);
    let mut head = a.cut_top(HEAD);
    a.cut_top(UNDER);
    if !st.notes.is_empty() {
        super::home::link(ui, head.right(), head.y, head.h, tr("Clear everything"), Act::NotesClear);
        head.cut_right(ui.p.measure(tr("Clear everything"), 12.0, 400).ceil() + 14.0);
    }
    ui.title(tr("Notifications"), head);
    if let Some(r) = st.update.newer() {
        let mut q = a.cut_top(ROW);
        let text = tr("Update to {}").replace("{}", &r.version.to_string());
        ui.spot(rect(q.x - REACH, q.y + 2.0, q.w + REACH * 2.0, q.h - 4.0), &text, 12.0, Act::Open(What::Update));
        ui.part("update", q, |ui| {
            ui.p.icon(g::DOWNLOAD, q.cut_left(30.0), 14.0, c.accent);
            q.cut_left(12.0);
            ui.text(&text, q, 13.0, 600, c.text);
        });
    }
    if st.notes_denied {
        // Why nothing comes, and what to do about it.
        let mut r = a.cut_bottom(ROW);
        let what = tr("Open the Windows settings");
        super::home::link(ui, r.right(), r.y, r.h, what, Act::Url("ms-settings:privacy-notifications".into()));
        r.cut_right(ui.p.measure(what, 12.0, 400).ceil() + 14.0);
        ui.part("denied", r, |ui| ui.para(tr("Windows is not sharing notifications"), r.center(r.w, 34.0), 12.0, c.dim));
    }
    if let Some((_, name)) = &st.noted.muted {
        let mut r = a.cut_bottom(FOOT);
        r.cut_top(6.0);
        undo(ui, r, name);
    } else if st.tip == Some(Tip::Mute) {
        let mut r = a.cut_bottom(SAYS);
        r.cut_top(6.0);
        crate::tips::line(ui, Tip::Mute, r, Align::Left);
    }
    let list = rect(a.x - REACH, a.y, a.w + REACH * 2.0, a.h);
    if st.notes.is_empty() {
        ui.rest(list, Still::Whole, tr("All quiet"), tr("You have no notifications"));
    } else {
        ui.out.body = Some((list, tall(st, ui.p.shared(), a.w)));
    }
}
/// A right click, or the key for it.
fn more(n: &Note) -> Act {
    if n.aumid.is_empty() {
        Act::None
    } else {
        Act::Open(What::Menu(Menu::Note(n.id)))
    }
}
/// Who was muted a moment ago, and the way back.
fn undo(ui: &mut Ui, r: Rect, name: &str) {
    let (c, says) = (ui.c, crate::notes::muted(name));
    ui.part(("muted", name), r, |ui| {
        let mut q = r;
        let label = tr("Undo");
        let w = ui.p.measure(label, 13.0, 600).ceil() + 28.0;
        let key = q.cut_right(w).center(w, 30.0);
        let s = ui.button(key, None, label, Kind::Normal, Act::Noting(Noting::Undo));
        (s.detail, s.tip) = (says.clone(), Some("Ctrl + Z".into()));
        q.cut_right(10.0);
        ui.text(&says, q, 13.0, 400, c.dim);
    });
}

/// What one app has sent, the newest first.
struct Group<'a> {
    who: String,
    all: Vec<&'a Note>,
}
/// The apps in the order of the newest thing they had to say.
fn groups(st: &State) -> Vec<Group<'_>> {
    let mut ids: HashMap<(&str, &str), String> = HashMap::new();
    let mut out: Vec<Group> = vec![];
    for n in &st.notes {
        // Those that do not say who they are belong to nobody.
        let who = if n.aumid.is_empty() { format!("?{}", n.app) } else { ids.entry((&n.aumid, &n.app)).or_insert_with(|| st.sender(n)).clone() };
        match out.iter_mut().find(|g| g.who == who) {
            Some(g) => g.all.push(n),
            None => out.push(Group { who, all: vec![n] }),
        }
    }
    out
}
/// All of whoever sent this one, itself among them.
pub fn alike(st: &State, id: u32) -> Vec<u32> {
    groups(st).into_iter().find(|g| g.all.iter().any(|n| n.id == id)).map_or(vec![], |g| g.all.iter().map(|n| n.id).collect())
}

enum Line<'a> {
    Gap,
    /// The name of an app over several of its own, one of them for the way to all.
    Head(String, u32),
    Note(&'a Note, Long),
    /// So many more of this app, or the way back to few.
    More(String, Option<usize>),
}
/// Whether a notification says more than one line can hold.
#[derive(Clone, Copy, PartialEq)]
enum Long {
    No,
    Cut,
    /// All of it is shown: how high the title is and how high the text.
    Open(f32, f32),
}
fn long(st: &State, sh: &Shared, n: &Note, w: f32) -> Long {
    let words = w - WORDS;
    let title = if n.title.is_empty() { &n.app } else { &n.title };
    let room = words - sh.measure(&super::home::ago(st, n.at), 11.5, 400, None).0.ceil() - 8.0;
    if sh.measure(title, 13.0, 600, None).0 <= room && sh.measure(&flat(&n.body), 12.5, 400, None).0 <= words - CROSS {
        Long::No
    } else if st.noted.open.contains(&n.id) {
        let high = |s: &str, size, weight, w| if s.is_empty() { 0.0 } else { sh.measure(s, size, weight, Some(w)).1.ceil() };
        Long::Open(high(title, 13.0, 600, room).clamp(18.0, 54.0), high(&n.body, 12.5, 400, words - CROSS - SIGN).clamp(17.0, TALL))
    } else {
        Long::Cut
    }
}
fn flat(s: &str) -> String {
    s.replace('\n', " ")
}
impl Line<'_> {
    fn high(&self) -> f32 {
        match self {
            Line::Gap => 10.0,
            Line::Head(..) => 28.0,
            Line::Note(_, Long::Open(title, body)) => 6.0 + title + body + 11.0,
            Line::Note(..) => NOTE,
            Line::More(..) => 34.0,
        }
    }
}
/// What stands in a list so wide. With one app, or with one of each, it is only the notifications.
fn lines<'a>(st: &'a State, sh: &Shared, w: f32) -> Vec<Line<'a>> {
    let groups = groups(st);
    let several = groups.len() > 1;
    let mut out = vec![];
    let mut before = false;
    for (i, g) in groups.into_iter().enumerate() {
        let many = several && g.all.len() > 1;
        if i > 0 && (many || before) {
            out.push(Line::Gap);
        }
        before = many;
        if many {
            out.push(Line::Head(st.note_app(g.all[0]), g.all[0].id));
        }
        let whole = !many || g.all.len() <= FEW + 1;
        let shown = if whole || st.noted.whole.contains(&g.who) { g.all.len() } else { FEW };
        out.extend(g.all[..shown].iter().map(|n| Line::Note(n, long(st, sh, n, w))));
        if !whole {
            out.push(Line::More(g.who, Some(g.all.len() - shown).filter(|n| *n > 0)));
        }
    }
    out
}
fn tall(st: &State, sh: &Shared, w: f32) -> f32 {
    lines(st, sh, w).iter().map(Line::high).sum()
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(REACH, 0.0);
    for l in lines(st, ui.p.shared(), a.w) {
        let r = a.cut_top(l.high());
        match l {
            Line::Gap => {}
            Line::Head(name, id) => head(ui, r, &name, id),
            Line::Note(n, long) => note(ui, r, n, long),
            Line::More(who, n) => rest(ui, r, who, n),
        }
    }
}
/// The name of an app over what it sent, and the way to clear just that.
fn head(ui: &mut Ui, mut r: Rect, name: &str, id: u32) {
    let c = ui.c;
    ui.within(("group", name), |ui| {
        let label = tr("Clear these");
        let w = ui.p.measure(label, 12.0, 400).ceil();
        let q = r.cut_right(w);
        let s = ui.spot(rect(q.x - 6.0, q.cy() - 11.0, w + 12.0, 22.0), &tr("Clear the notifications of {}").replace("{}", name), 9.0, Act::Noting(Noting::Clear(id)));
        s.alt = Act::Open(What::Menu(Menu::Note(id)));
        ui.part("clear", q, |ui| ui.right(label, q, 12.0, 400, c.faint));
        r.cut_right(12.0);
        ui.part("name", r, |ui| ui.text(name, r, 12.0, 600, c.dim));
    });
}
fn note(ui: &mut Ui, mut r: Rect, n: &Note, long: Long) {
    let (st, c) = (ui.st, ui.c);
    ui.begin(("note", n.id), r);
    ui.spot(rect(r.x - REACH, r.y + 1.0, r.w + REACH * 2.0, r.h - 2.0), &format!("{}: {}. {}", n.app, n.title, n.body), 14.0, Act::NoteOpen(n.id)).alt = more(n);
    super::home::cross(ui, r.right(), r.y + 33.0, tr("Dismiss"), Act::NoteDismiss(n.id));
    ui.sender(n, r.cut_left(30.0).cut_top(NOTE).center(30.0, 30.0));
    r.cut_left(12.0);
    let (title, body) = if let Long::Open(t, b) = long { (t, b) } else { (18.0, 17.0) };
    // It gets older all the time.
    let age = super::home::ago(st, n.at);
    let w = ui.p.measure(&age, 11.5, 400).ceil();
    let aged = rect(r.right() - 56.0, r.y + 6.0, 56.0, 18.0);
    ui.begin("age", aged);
    ui.live();
    ui.right(&age, aged, 11.5, 400, c.faint);
    ui.end();
    let open = matches!(long, Long::Open(..));
    let above = rect(r.x, r.y + 6.0, r.w - w - 8.0, title);
    let below = rect(r.x, above.bottom(), r.w - CROSS - if long == Long::No { 0.0 } else { SIGN }, body);
    let name = if n.title.is_empty() { &n.app } else { &n.title };
    let words = if n.body.is_empty() { n.app.clone() } else { n.body.clone() };
    // One line of it stays as it is, and does not come anew.
    if open && title > 20.0 {
        ui.part("title", above, |ui| ui.p.text(name, rect(above.x, above.y, above.w, above.h + 1.0), TextStyle { wrap: true, ..Ui::style(13.0, 600, c.text, Align::Left) }));
    } else {
        ui.part("title", above, |ui| ui.text(name, above, 13.0, 600, c.text));
    }
    if open {
        ui.part("words", below, |ui| _ = ui.para(&words, below, 12.5, c.dim));
    } else {
        ui.part("words", below, |ui| ui.text(&flat(&words), below, 12.5, 400, c.dim));
    }
    if long != Long::No {
        let at = rect(below.right() - 1.0, r.y + 21.0, 24.0, 24.0);
        let s = ui.spot(at, tr("Read all of it"), soft(24.0), Act::Noting(Noting::Unfold(n.id)));
        (s.role, s.detail) = (Role::Fold(open), name.clone());
        ui.part("sign", at, |ui| ui.p.icon(if open { g::UP } else { g::DOWN }, at, 9.0, c.faint));
    }
    ui.end();
}
/// More of the same app than are shown, or fewer again.
fn rest(ui: &mut Ui, r: Rect, who: String, n: Option<usize>) {
    let c = ui.c;
    ui.within(("rest", &who), |ui| {
        let says = n.map_or(tr("Show less").to_string(), |n| tr("{} more").replace("{}", &n.to_string()));
        let w = ui.p.measure(&says, 12.5, 400).ceil();
        let q = rect(r.x + 42.0, r.y + 2.0, w + 20.0, 26.0);
        ui.spot(q.inset(-8.0, 0.0), &says, 9.0, Act::Noting(Noting::Whole(who.clone()))).role = Role::Fold(n.is_none());
        ui.part("says", rect(q.x, q.y, w, q.h), |ui| ui.text(&says, q, 12.5, 400, c.dim));
        let sign = rect(q.right() - 14.0, q.y, 14.0, q.h);
        ui.part("sign", sign, |ui| ui.p.icon(if n.is_none() { g::UP } else { g::DOWN }, sign, 9.0, c.faint));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_is_as_tall_as_what_waits_and_then_it_scrolls() {
        let ctx = |h| Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let mut st = crate::render::demo(true, None, None);
        let one = st.notes[0].clone();
        let tall = |st: &mut State, n: usize| {
            st.notes = vec![one.clone(); n];
            size(st, &sh, ctx(1000.0)).1
        };
        assert_eq!(tall(&mut st, 3) - tall(&mut st, 2), NOTE);
        assert_eq!(tall(&mut st, 40), tall(&mut st, 90));
        assert!(tall(&mut st, 0) > 150.0, "something is there to be seen");
        st.notes = vec![one.clone(); 40];
        assert_eq!(size(&st, &sh, ctx(300.0)).1, 276.0);
    }
    /// What stands in the list, line by line.
    fn said(st: &State) -> Vec<String> {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let line = |l: &Line| match l {
            Line::Gap => "-".into(),
            Line::Head(name, _) => format!("# {name}"),
            Line::Note(n, l) => format!("{}{}", n.id, ["", " cut", " open"][if *l == Long::No { 0 } else { 1 + (*l != Long::Cut) as usize }]),
            Line::More(_, n) => format!("{n:?}"),
        };
        lines(st, &sh, W - 2.0 * SIDE).iter().map(line).collect()
    }
    #[test]
    fn those_of_one_app_stand_together_and_only_if_there_are_several() {
        smooth_core::i18n::set_language("en");
        let mut st = crate::render::demo(true, None, None);
        let before = said(&st);
        assert!(before.len() == 2 && before[0].starts_with('1') && before[1].starts_with('2'), "one of each is as it always was: {before:?}");
        crate::notes::made(&mut st, "apps");
        let name = st.note_app(&st.notes[0]);
        assert_eq!(said(&st), [format!("# {name}").as_str(), "11 cut", "13", "15", "Some(2)", "-", "12", "14"]);
        assert_eq!((alike(&st, 15), alike(&st, 12), alike(&st, 99)), (vec![11, 13, 15, 16, 17], vec![12], vec![]));
        (st.noted.open, st.noted.whole) = ([11, 12].into(), [st.sender(&st.notes[0])].into());
        assert_eq!(said(&st)[1..7], ["11 open", "13", "15", "16", "17", "None"], "and what fits has nothing to unfold");
        // The announcement of one more would be as high as that one.
        st.notes.retain(|n| n.id != 17);
        assert!(!said(&st).iter().any(|l| l.starts_with("None") || l.starts_with("Some")));
        // Alone, an app needs no name over it, however much it has to say.
        let first = st.notes[0].aumid.clone();
        st.notes.retain(|n| n.aumid == first);
        assert_eq!(said(&st), ["11 open", "13", "15", "16"]);
        // Whoever does not say who they are is not thrown together with others.
        for (n, app) in st.notes.iter_mut().zip(["A", "B", "A", "C"]) {
            (n.aumid, n.app) = (String::new(), app.into());
        }
        assert_eq!(said(&st), ["# A", "11 open", "15", "-", "13", "16"]);
    }
}
