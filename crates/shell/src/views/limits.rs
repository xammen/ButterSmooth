// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The panel of the AI limits. At rest each subscription has one line with one number: that of the limit which stops it
//! first. All the others are under it, for whoever unfolds it.
use super::bar::{percent, tone, utc};
use super::widgets::window_name;
use crate::marks;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Count, Seat};
use smooth_core::date::DAY;
use smooth_core::i18n::{colon, span, tr};
use smooth_core::usage::{seats, sorted, subscriptions, Access, Plan, Standing, Subscription, Window, LITTLE};
use smooth_core::{inner, rect, Rect};

/// How long after somebody has used an account it counts as being used, and how long a limit that is back is news.
const USING: i64 = 600;
const NEWS: i64 = 900;
/// Numbers written down this close to each other are of the same age.
const SAME_AGE: i64 = 600;

/// How far the light behind a line reaches beyond what stands on it.
const LIT: f32 = 10.0;
/// The ring with the mark in it, and where the words beside it begin.
const RING: f32 = 48.0;
const TEXT: f32 = RING + 13.0;
const HEAD: f32 = 54.0;
const ROW: f32 = 60.0;
const LOW: f32 = 68.0;
const PACE: f32 = 18.0;
const LOST: f32 = 52.0;
/// One of the limits that are unfolded, one of the sentences after them, and the room around them.
const LIMIT: f32 = 39.0;
const FACT: f32 = 20.0;
const OVER: f32 = 6.0;
const UNDER: f32 = 12.0;
const AGE: f32 = 18.0;
const APART: f32 = 12.0;
/// The chevron after a name, with its distance.
const SIGN: f32 = 17.0;

/// One thing on the sheet.
enum Block {
    Low(Subscription),
    /// It can be used, or not at all for now.
    Plain(Subscription, Standing),
    /// Whose mark, what it is called, and what is wrong.
    Lost(String, String, &'static str),
    /// How old numbers are. Said once for all that are.
    Age(String),
    Gap(f32),
}

/// The accounts of the panel, each subscription once.
fn plans(st: &State) -> Vec<Subscription> {
    let seen = st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0);
    subscriptions(seen, utc(st))
}
fn sheet(st: &State) -> Vec<Block> {
    let now = utc(st);
    let all = plans(st);
    let mut out = vec![];
    for (s, p) in sorted(all.iter().map(|s| &s.plan), now) {
        let sub = all.iter().find(|a| a.plan.id == p.id).unwrap().clone();
        out.push(match s {
            Standing::Low => Block::Low(sub),
            Standing::Fine | Standing::Out => Block::Plain(sub, s),
            Standing::Unknown => Block::Lost(p.maker.clone(), p.name.clone(), if p.access == Access::SignedOut { tr("Signed out") } else { tr("No answer") }),
        });
    }
    // What was named in the settings and has nothing to say.
    for (source, _) in st.cfg.ai.sources.iter().zip(&st.found.own).filter(|x| *x.1 == 0) {
        out.push(Block::Lost(String::new(), super::settings::source_name(source), tr("No limits in there")));
    }
    let ages = ages(&all, now);
    if !ages.is_empty() {
        out.push(Block::Gap(APART));
        out.extend(ages.into_iter().map(Block::Age));
    }
    out
}
/// How old the numbers are that nobody has renewed for a while, in one sentence for all that were written down together.
fn ages(all: &[Subscription], now: i64) -> Vec<String> {
    let known: Vec<_> = all.iter().filter(|s| s.plan.seen > 0 && !s.plan.windows.is_empty()).collect();
    let mut groups: Vec<(i64, Vec<&str>)> = vec![];
    for s in known.iter().filter(|s| s.plan.stale(now)) {
        match groups.iter_mut().find(|g| (g.0 - s.plan.seen).abs() < SAME_AGE) {
            Some(g) => g.1.push(&s.names[0]),
            None => groups.push((s.plan.seen, vec![&s.names[0]])),
        }
    }
    let one = groups.len() == 1 && groups[0].1.len() == known.len();
    groups.iter().map(|(t, names)| if one { aged(now - t) } else { tr("Numbers from {} ago for {names}").replace("{}", &brief(now - t)).replace("{names}", &listed(names)) }).collect()
}
fn aged(secs: i64) -> String {
    tr("Numbers from {} ago").replace("{}", &brief(secs))
}
/// "A", "A and B", "A, B and C".
fn listed(names: &[impl AsRef<str>]) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().into(),
        [first @ .., last] => {
            let first = first.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
            tr("{a} and {b}").replace("{a}", &first).replace("{b}", last.as_ref())
        }
    }
}
fn open(st: &State, s: &Subscription, now: i64) -> bool {
    folds(s, now) && st.limits_open.contains(&s.plan.id)
}
/// Whether there is more to say than its line does.
fn folds(s: &Subscription, now: i64) -> bool {
    s.plan.windows.len() > 1 || !facts(s, now).is_empty()
}
/// The limits to unfold. One alone is on the line already.
fn all_limits(p: &Plan) -> &[Window] {
    if p.windows.len() > 1 {
        &p.windows
    } else {
        &[]
    }
}
fn high(b: &Block, st: &State, now: i64) -> f32 {
    let more = |s: &Subscription| if open(st, s, now) { fold_high(s, now) } else { 0.0 };
    match b {
        Block::Low(s) => {
            let line = if big(&s.plan, now) { LOW } else { ROW };
            line + if hurry(&s.plan, now).is_some() { PACE } else { 0.0 } + more(s)
        }
        Block::Plain(s, _) => ROW + more(s),
        Block::Lost(..) => LOST,
        Block::Age(_) => AGE,
        Block::Gap(h) => *h,
    }
}
fn fold_high(s: &Subscription, now: i64) -> f32 {
    OVER + all_limits(&s.plan).len() as f32 * LIMIT + facts(s, now).len() as f32 * FACT + UNDER
}

/// What a limit is called when there is room for all of it: "Fable, per week".
fn full_name(w: &Window) -> String {
    if w.label.is_empty() || w.length == 0 {
        return window_name(w);
    }
    let how = match w.length / DAY {
        0 | 1 => tr("{}, per session"),
        2..=10 => tr("{}, per week"),
        _ => tr("{}, per month"),
    };
    how.replace("{}", &w.label)
}
/// That it runs out before it is back, if things go on like this. Old numbers say nothing about that.
fn hurry(p: &Plan, now: i64) -> Option<String> {
    let w = p.tight(now).filter(|w| !w.empty() && !p.stale(now))?;
    Some(tr("At this pace, used up in {}").replace("{}", &brief(w.runs_out(now)?)))
}
fn big(p: &Plan, now: i64) -> bool {
    p.standing(now) == Standing::Low && p.tight(now).is_some_and(|w| w.used >= LITTLE)
}
/// When a limit is back, or that there is nothing to bring back.
fn when(w: &Window, now: i64) -> Option<String> {
    match w.resets_at - now {
        _ if w.used < 0.5 => Some(tr("nothing used yet").into()),
        s if s <= 0 => None,
        s if w.empty() => Some(tr("available in {}").replace("{}", &brief(s))),
        s => Some(tr("renews in {}").replace("{}", &brief(s))),
    }
}
/// What else there is to know about a subscription, a sentence each.
fn facts(s: &Subscription, now: i64) -> Vec<String> {
    let p = &s.plan;
    let mut v = vec![];
    // The line above says it already when that is urgent.
    if p.standing(now) == Standing::Fine {
        v.extend(hurry(p, now));
    }
    v.extend(match p.spare {
        0 => None,
        1 => Some(tr("You can still renew this limit yourself once").into()),
        n => Some(tr("You can still renew this limit yourself {} times").replace("{}", &n.to_string())),
    });
    let n = s.ids.len().to_string();
    match (p.tier.as_str(), s.ids.len()) {
        ("", 1) => {}
        (tier, 1) => v.push(tr("{} plan").replace("{}", tier)),
        ("", _) => v.push(tr("One subscription for these {} accounts").replace("{}", &n)),
        (tier, _) => v.push(tr("One {plan} plan for these {} accounts").replace("{plan}", tier).replace("{}", &n)),
    }
    v
}
/// All of a subscription in words, for those who cannot see it.
fn words(st: &State, s: &Subscription, now: i64) -> String {
    let limits = s.plan.windows.iter().map(|w| w.current(now)).map(|w| {
        let when = when(&w, now).map_or(String::new(), |t| format!(", {t}"));
        format!("{}{}{}{when}", full_name(&w), colon(), super::bar::limit(&st.cfg.ai, w.used))
    });
    let age = (s.plan.stale(now) && s.plan.seen > 0).then(|| aged(now - s.plan.seen));
    limits.chain(facts(s, now)).chain(age).collect::<Vec<_>>().join(". ")
}

/// `3d` and not `3d 0h`: in a column of them the noughts are all one sees.
fn brief(secs: i64) -> String {
    let s = span(secs);
    match s.split_once(' ') {
        Some((whole, rest)) if rest.starts_with('0') => whole.into(),
        _ => s,
    }
}

const WIDE: f32 = 400.0;
const PAD: f32 = 18.0;
/// While there is nothing to list.
const NOTHING: f32 = 204.0;
/// The last line ends in air of its own.
const FOOT: f32 = 14.0;
fn tall(all: &[Block], st: &State) -> f32 {
    all.iter().map(|b| high(b, st, utc(st))).sum()
}
pub fn size(st: &State, max: f32) -> (f32, f32) {
    let all = sheet(st);
    let (body, foot) = if all.is_empty() { (NOTHING, PAD) } else { (tall(&all, st), FOOT) };
    (WIDE, (PAD + HEAD + body + foot).min(max).min(700.0))
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = sheet(st);
    let mut top = a.cut_top(HEAD);
    ui.icon_button(rect(top.right() - 26.0, top.y - 3.0, 30.0, 30.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    top.cut_right(40.0);
    ui.title(tr("AI limits"), top.cut_top(24.0));
    if !all.is_empty() {
        let what = if st.cfg.ai.count == Count::Left { tr("What you have left") } else { tr("What you have used") };
        ui.text(what, top.cut_top(18.0), 12.5, 400, c.dim);
        ui.out.body = Some((rect(a.x - LIT, a.y, a.w + 2.0 * LIT, a.h + PAD - FOOT), tall(&all, st)));
    } else if !st.found.read && st.accounts.is_empty() {
        waiting(ui, a);
    } else {
        nothing(ui, a);
    }
}
/// Nobody has looked yet; that takes a moment.
fn waiting(ui: &mut Ui, mut a: Rect) {
    let c = ui.c.track.alpha(ui.c.track.a * 0.7);
    for (i, wide) in [96.0, 72.0, 110.0].into_iter().enumerate() {
        let r = a.cut_top(ROW);
        ui.plate(("wait", i), rect(r.x, r.y, RING, r.h).center(38.0, 38.0), 19.0, c);
        ui.plate(("wait-name", i), rect(r.x + TEXT, r.cy() - 14.0, wide, 10.0), 5.0, c);
        ui.plate(("wait-line", i), rect(r.x + TEXT, r.cy() + 5.0, wide + 70.0, 8.0), 4.0, c);
    }
}
fn nothing(ui: &mut Ui, mut a: Rect) {
    let (c, hidden) = (ui.c, !ui.st.accounts.is_empty());
    let foot = a.cut_bottom(36.0);
    let r = a.center(a.w, 110.0);
    ui.part("nothing", r, |ui| {
        const STEP: f32 = 40.0;
        let from = r.cx() - STEP * marks::KNOWN.len() as f32 / 2.0;
        for (i, m) in marks::KNOWN.iter().enumerate() {
            marks::draw(ui, m, rect(from + STEP * i as f32, r.y, STEP, 26.0).center(24.0, 24.0), 0.85);
        }
        ui.center(if hidden { tr("All accounts are hidden") } else { tr("No account yet") }, rect(r.x, r.y + 46.0, r.w, 20.0), 14.0, 600, c.text);
        ui.center(if hidden { tr("Choose which ones to show") } else { tr("Choose where ButterSmooth finds your limits") }, rect(r.x, r.y + 67.0, r.w, 18.0), 12.5, 400, c.dim);
    });
    ui.button(foot, None, if hidden { tr("Choose accounts") } else { tr("Choose sources") }, Kind::Normal, Act::Open(What::Settings(Page::Ai)));
}

pub fn body(ui: &mut Ui) {
    let (st, now) = (ui.st, utc(ui.st));
    let mut a = ui.p.area();
    for b in sheet(st) {
        let mut r = a.cut_top(high(&b, st, now));
        match b {
            Block::Low(s) => {
                let top = r.cut_top(r.h - if open(st, &s, now) { fold_high(&s, now) } else { 0.0 });
                account(ui, top, r, &s, Standing::Low, now);
            }
            Block::Plain(s, how) => account(ui, r.cut_top(ROW), r, &s, how, now),
            Block::Lost(maker, name, why) => lost(ui, r, &maker, &name, why),
            Block::Age(s) => {
                let q = r.inset(LIT, 0.0);
                ui.part(("age", &s), q, |ui| {
                    ui.live();
                    ui.text(&s, q, 12.0, 400, ui.c.faint);
                });
            }
            Block::Gap(_) => {}
        }
    }
}

/// When a limit has last come back, as long as that is news.
fn back(st: &State, s: &Subscription, w: &Window, now: i64) -> Option<i64> {
    s.ids.iter().filter_map(|id| st.renewed.get(&(id.clone(), w.label.clone(), w.length)).copied()).max().filter(|t| now - t < NEWS)
}
/// How much there is, on this ground: clear, and without a colour as long as nothing is wrong.
fn calm(c: &Palette) -> Color {
    c.text.alpha(c.text.a * if c.dark { 0.88 } else { 0.78 })
}

/// A subscription: the ring and the number of the limit that stops it first, and what that is. `under`: the room for the rest.
fn account(ui: &mut Ui, r: Rect, under: Rect, s: &Subscription, how: Standing, now: i64) {
    let (st, c, p) = (ui.st, ui.c, &s.plan);
    let id = &p.id;
    // With several out it is back with the last of them.
    let w = match how {
        Standing::Out => p.windows.iter().map(|w| w.current(now)).filter(Window::empty).max_by_key(|w| w.resets_at),
        _ => p.tight(now),
    };
    let Some(w) = w else { return };
    // Large only when there is little left. One that merely goes too fast is told apart by its colour.
    let (low, open) = (big(p, now), open(st, s, now));
    let col = tone(&c, p, &w, now);
    let news = back(st, s, &w, now).is_some();
    let using = s.ids.iter().any(|id| st.using.get(id).is_some_and(|t| now - t < USING));
    let whole = p.windows.iter().all(|w| w.current(now).used < 0.5);
    let pace = hurry(p, now).filter(|_| how == Standing::Low);

    let mut q = r.inset(LIT, 0.0);
    let at = q.cut_left(RING);
    q.cut_left(TEXT - RING);
    ui.part(("ring", id), at, |ui| {
        let (radius, wide) = if low { (22.0, 3.6) } else { (18.5, 3.2) };
        ui.p.ring(at.cx(), at.cy(), radius, wide, st.cfg.ai.shown(w.used / 100.0), col.unwrap_or(calm(&c)), c.track);
        let side = if low { 21.0 } else { 18.0 };
        marks::draw(ui, &p.maker, at.center(side, side), if how == Standing::Out { 0.55 } else { 1.0 });
    });
    let (size, shown) = (if low { 30.0 } else { 21.0 }, percent(st.cfg.ai.shown(w.used / 100.0)));
    let number = q.cut_right(ui.p.measure(&shown, size, 600).ceil() + 1.0);
    ui.part(("number", id), number, |ui| ui.right(&shown, number, size, 600, col.unwrap_or(c.text)));
    q.cut_right(14.0);

    // The lines beside the ring, around its middle.
    let mut lines = q.center(q.w, 21.0 + 19.0 + if pace.is_some() { PACE } else { 0.0 });
    let (name, line) = (lines.cut_top(21.0), lines.cut_top(19.0));
    ui.part(("line", id), rect(line.x, line.y, line.w, line.h + lines.h), |ui| {
        // Time goes on by itself: nothing may stir with every minute.
        ui.live();
        let mut l = line;
        if whole && !news {
            return ui.text(tr("You have not used any of it yet"), l, 12.5, 400, c.dim);
        }
        let of = window_name(&w);
        let wide = (ui.p.measure(&of, 12.5, 400).ceil() + 1.0).min(l.w);
        ui.text(&of, l.cut_left(wide), 12.5, 400, c.dim);
        let (rest, col) = if news { (Some(tr("just renewed").into()), c.accent) } else { (when(&w, now), if how == Standing::Out { c.text } else { c.dim }) };
        if let Some(t) = rest {
            ui.text(" · ", l.cut_left(12.0), 12.5, 400, c.faint);
            ui.text(&t, l, 12.5, 400, col);
        }
        if let Some(t) = &pace {
            ui.text(t, lines, 12.5, 400, c.text);
        }
    });
    // As much of the names as there is room for.
    let first_size = if low { 15.5 } else { 14.5 };
    let wide = |ui: &Ui, s: &str, size, weight| ui.p.measure(s, size, weight).ceil() + 1.0;
    let first = wide(ui, &s.names[0], first_size, 600).min(name.w - SIGN);
    let mut others = s.names[1..].iter().map(|n| format!(", {n}")).collect::<String>();
    let short = !others.is_empty() && wide(ui, &others, 13.0, 400) > name.w - SIGN - first;
    if short {
        others = format!(" +{}", s.names.len() - 1);
    }
    let mut named = first + if others.is_empty() { 0.0 } else { wide(ui, &others, 13.0, 400) };
    let word = tr("being used");
    let used_at = named;
    let using = using && name.w - SIGN - named > wide(ui, word, 12.0, 400) + 23.0;
    if using {
        named += wide(ui, word, 12.0, 400) + 22.0;
    }
    let sign = rect(name.x + named.min(name.w - SIGN) + 6.0, name.y + 1.5, SIGN - 6.0, name.h);
    let more = folds(s, now);
    if more {
        ui.part(("chevron", id), sign, |ui| ui.p.icon(if open { g::UP } else { g::DOWN }, sign, 9.0, c.faint));
    }
    let spot = ui.spot(rect(r.x, r.y + 2.0, r.w, r.h - 4.0), &listed(&s.names), CARD, if more { Act::UnfoldLimit(id.clone()) } else { Act::None });
    if more {
        spot.role = Role::Fold(open);
    } else {
        spot.glow = None;
    }
    let said = [Some(super::bar::limit(&st.cfg.ai, w.used)), Some(full_name(&w)), when(&w, now), pace.clone()];
    spot.detail = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
    spot.tip = short.then(|| listed(&s.names));
    spot.help = if open { words(st, s, now) } else { String::new() };
    // Last, because what unfolds belongs to it.
    ui.part(("account", id), name, |ui| {
        let mut n = name;
        ui.text(&s.names[0], n.cut_left(first), first_size, 600, c.text);
        ui.text(&others, n.cut_left(used_at - first), 13.0, 400, c.dim);
        if using {
            ui.p.circle(n.x + 12.0, n.cy() + 1.0, 3.0, c.accent);
            n.cut_left(21.0);
            ui.text(word, n, 12.0, 400, c.dim);
        }
    });
    if open {
        if st.limits_open.last() == Some(id) {
            ui.out.opened = Some(rect(r.x, r.y, r.w, r.h + under.h));
        }
        let scope = ui.unfold(("limits", id));
        unfolded(ui, under, s, now);
        ui.leave(scope);
    }
}
/// All limits of a subscription, and what else there is to know.
fn unfolded(ui: &mut Ui, r: Rect, s: &Subscription, now: i64) {
    let (st, c, p) = (ui.st, ui.c, &s.plan);
    let mut q = r.inset(LIT, 0.0);
    q.cut_left(TEXT);
    q.cut_top(OVER);
    for w in all_limits(p).iter().map(|w| w.current(now)) {
        let mut l = q.cut_top(LIMIT);
        let key = (&p.id, &w.label, w.length);
        let col = tone(&c, p, &w, now);
        let words = l.cut_top(19.0);
        let (news, whole) = (back(st, s, &w, now), w.used < 0.5);
        ui.part(("limit", key), words, |ui| {
            ui.live();
            let mut n = words;
            ui.right(&percent(st.cfg.ai.shown(w.used / 100.0)), n.cut_right(46.0), 13.0, 600, col.unwrap_or(if whole { c.dim } else { c.text }));
            let name = full_name(&w);
            let wide = (ui.p.measure(&name, 13.0, 400).ceil() + 1.0).min(n.w);
            ui.text(&name, n.cut_left(wide), 13.0, 400, c.text);
            n.cut_left(8.0);
            let (rest, col) = if news.is_some() { (Some(tr("just renewed").into()), c.accent) } else { (when(&w, now), c.dim) };
            if let Some(t) = rest.filter(|_| n.w > 40.0) {
                ui.text(&t, n, 12.0, 400, col);
            }
        });
        // Quieter than the ring, which says it for all of them.
        let bar = rect(l.x, l.y + 4.0, l.w, 4.0);
        ui.meter(key, bar, st.cfg.ai.shown(w.used / 100.0), col.unwrap_or(c.text.alpha(c.text.a * 0.55)), c.track, news);
    }
    for t in facts(s, now) {
        let l = q.cut_top(FACT);
        ui.part(("fact", &p.id, &t), l, |ui| ui.text(&t, l, 12.5, 400, c.dim));
    }
}

/// One without numbers.
fn lost(ui: &mut Ui, r: Rect, maker: &str, name: &str, why: &str) {
    let c = ui.c;
    let q = r.inset(LIT, 0.0);
    ui.part(("lost", name), q, |ui| {
        let mut q = q;
        let at = q.cut_left(RING);
        ui.p.ring(at.cx(), at.cy(), 18.5, 3.2, 0.0, c.track, c.track);
        marks::draw(ui, maker, at.center(18.0, 18.0), 0.45);
        q.cut_left(TEXT - RING);
        let mut lines = q.center(q.w, 40.0);
        ui.text(name, lines.cut_top(21.0), 14.5, 600, c.text);
        ui.text(why, lines, 12.5, 400, c.dim);
    });
    // Something to be read, not clicked.
    let s = ui.spot(r, name, 0.0, Act::None);
    (s.glow, s.detail) = (None, why.into());
}
/// The corners of a card inside of the panel are those of all others.
const _: () = assert!(CARD == inner(PANEL, PAD));

#[cfg(test)]
mod tests {
    use super::*;
    fn at(name: &str) -> State {
        let mut st = crate::render::demo(true, None, None);
        crate::render::pick(&mut st, name).unwrap();
        st
    }
    fn order(st: &State) -> String {
        let of = |b: &Block| match b {
            Block::Low(s) => format!("low {}", s.ids.join("+")),
            Block::Plain(s, Standing::Out) => format!("out {}", s.ids.join("+")),
            Block::Plain(s, _) => s.ids.join("+"),
            Block::Lost(_, name, _) => format!("lost {name}"),
            Block::Age(s) => format!("[{s}]"),
            Block::Gap(_) => String::new(),
        };
        sheet(st).iter().map(of).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn what_matters_most_comes_first_and_a_subscription_comes_once() {
        assert_eq!(order(&at("limits-usual")), "claude claude-2 codex");
        assert_eq!(order(&at("limits-critical")), "low claude claude-2 cursor out codex");
        assert_eq!(order(&at("limits-lost")), "claude lost Atelier lost Gemini lost limits.example.com/…");
        assert_eq!(order(&at("limits-empty")), "");
        let old = "[Numbers from 1h 24m ago for Antigravity and OpenCode]";
        assert_eq!(order(&at("limits-real")), format!("low antigravity claude claude-2 opencode-0+opencode-1+opencode-2 {old}"));
        let parted = order(&at("limits-parted"));
        assert!(parted.contains(" opencode-0+opencode-1 opencode-2 "), "{parted}");
    }
    #[test]
    fn age_is_said_once_for_all_of_the_same() {
        let mut st = at("limits-real");
        let now = utc(&st);
        st.accounts.iter_mut().for_each(|p| p.seen = now - 7200);
        assert!(order(&st).ends_with(" [Numbers from 2h ago]"), "{}", order(&st));
        st.accounts.iter_mut().for_each(|p| p.seen = now);
        assert!(!order(&st).contains('['));
        assert!(order(&at("limits-stale")).ends_with("[Numbers from 17h ago for Codex] [Numbers from 2d ago for Cursor]"));
    }
    #[test]
    fn the_usual_cases_fit_without_scrolling() {
        for name in ["one", "usual", "critical", "pace", "out", "stale", "lost", "long", "renewed", "real", "parted"] {
            let st = at(&format!("limits-{name}"));
            // The smallest screen anybody still works on.
            assert!(size(&st, 768.0 - 90.0).1 >= tall(&sheet(&st), &st) + PAD + HEAD + FOOT, "{name}");
        }
    }
    #[test]
    fn a_warning_is_only_for_what_is_known_now() {
        let st = at("limits-stale");
        let old = st.accounts.iter().find(|p| p.id == "codex").unwrap();
        assert_eq!(hurry(old, utc(&st)), None);
        let st = at("limits-pace");
        assert!(hurry(&st.accounts[0], utc(&st)).is_some());
    }
    #[test]
    fn what_is_said_of_a_subscription() {
        let mut st = at("limits-real");
        let now = utc(&st);
        let go = plans(&st).pop().unwrap();
        assert_eq!(facts(&go, now), ["One Go plan for these 3 accounts"]);
        assert_eq!(go.plan.windows.iter().map(full_name).collect::<Vec<_>>(), ["Session", "Week", "Month"]);
        assert_eq!(full_name(&st.accounts[1].windows[1]), "Fable, per week");
        // What is unfolded is all there, and takes its room.
        let shut = size(&st, 900.0).1;
        st.limits_open.push("opencode-0".into());
        assert_eq!(size(&st, 900.0).1 - shut, fold_high(&go, now));
        assert!(words(&st, &go, now).contains("Month: 65% left, renews in 26d 1h"), "{}", words(&st, &go, now));
    }
    #[test]
    fn time_has_no_empty_half() {
        assert_eq!([3 * 86400, 7200, 7500, 1500].map(brief), ["3d", "2h", "2h 5m", "25m"]);
    }
}
