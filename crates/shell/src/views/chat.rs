// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The chat: a page to read, a place to write under it, and the conversations of before
//! beside it. Who answers is said once, in a quiet line where the question is written. The words of the conversation are
//! on layers of their own (`speech.rs`); here is what stands between them.
use super::begin;
use super::home::ago;
use crate::chat::{helps, says, Chat, Chatting, Copied, MOST, WRITE};
use crate::sheet::{Ground, Sheet, Stand};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::chat::{Maker, Trouble};
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::{inner, rect, Rect};
use smooth_platform::chat::Way;

/// How wide the words are, and the page around them.
const COLUMN: f32 = 640.0;
const SIDE: f32 = 32.0;
const PAGE: f32 = COLUMN + 2.0 * SIDE;
/// The conversations beside it.
pub const LIST: f32 = 252.0;
const ROW: f32 = 50.0;
const HIGH: f32 = 780.0;
const HEAD: f32 = 60.0;
/// The place to write: how far it is from the edge, and what is around its words.
const AIR: f32 = 12.0;
const Q: f32 = inner(PANEL, AIR);
const IN: f32 = 16.0;
const LINES: f32 = 8.0;
const FOOT: f32 = 34.0;
const THUMB: f32 = 60.0;
/// In front of the first question.
const HELLO: f32 = 92.0;
/// One of those that can be asked, and one of its models.
const MODEL: f32 = 34.0;
const FEW: usize = 6;

fn tall(st: &State) -> bool {
    st.chat.open.is_some() || st.chat.list
}
fn wide(st: &State) -> f32 {
    PAGE + if st.chat.list { LIST } else { 0.0 }
}
/// How wide the words of the question may get.
fn write_width(ctx: Ctx, st: &State) -> f32 {
    wide(st).min(ctx.w - 24.0) - if st.chat.list { LIST } else { 0.0 } - 2.0 * (AIR + IN)
}
fn text(st: &State) -> String {
    let on = st.field == Some(Field::Chat);
    st.drafts.get(&Field::Chat).map_or(String::new(), |t| if on { t.display_text() } else { t.text.clone() })
}
fn lines(st: &State, sh: &Shared, w: f32) -> f32 {
    let h = st.chat.composed(sh, &text(st), w).map_or(WRITE.line, |r| r.h.max(WRITE.line));
    h.min(LINES * WRITE.line)
}
fn models(st: &State) -> Vec<&smooth_core::chat::Model> {
    let Some(m) = st.chat.who(&st.cfg.chat) else { return vec![] };
    let all = st.chat.models(m);
    if st.chat.more {
        return all.iter().collect();
    }
    // The first ones, and the one that is chosen wherever it is.
    let now = st.chat.model(&st.cfg.chat, m);
    let mut few: Vec<_> = all.iter().take(FEW).collect();
    if let Some(n) = now.filter(|n| !few.iter().any(|f| f.id == n.id)) {
        few.pop();
        few.push(n);
    }
    few
}
/// In how many columns they stand.
fn cols(n: usize) -> usize {
    if n > 3 {
        2
    } else {
        1
    }
}
fn choice_high(st: &State) -> f32 {
    if !st.chat.choosing {
        return 0.0;
    }
    let m = st.chat.who(&st.cfg.chat);
    let (n, all) = (models(st).len(), m.map_or(0, |m| st.chat.models(m).len()));
    let rows = if n == 0 { 1 } else { n.div_ceil(cols(n)) } + (all > FEW) as usize;
    8.0 + 38.0 + 8.0 + rows as f32 * MODEL + 8.0
}
fn write_high(st: &State, sh: &Shared, w: f32) -> f32 {
    let pictures = if st.chat.pictures.is_empty() && st.chat.bringing == 0 { 0.0 } else { THUMB + 12.0 };
    let editing = if st.chat.editing.is_some() { 28.0 } else { 0.0 };
    IN - 2.0 + editing + pictures + lines(st, sh, w) + 10.0 + FOOT + 10.0 + choice_high(st)
}
pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let most = ctx.h - 24.0;
    if st.chat.first_time(&st.cfg.chat) && !st.chat.list {
        return (PAGE.min(ctx.w - 24.0), (HEAD + begin::HIGH + write_high(st, sh, write_width(ctx, st)) + AIR).min(most));
    }
    let w = wide(st).min(ctx.w - 24.0);
    if tall(st) {
        return (w, HIGH.min(most));
    }
    (w, (HEAD + HELLO + write_high(st, sh, write_width(ctx, st)) + AIR).min(most))
}
/// What it is about: another conversation is another page under the same place to write.
pub fn key(st: &State) -> (String, String) {
    ("chat".into(), st.chat.open.clone().unwrap_or_else(|| if st.chat.first_time(&st.cfg.chat) { "setup".into() } else { "new".into() }))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    // While somebody writes, all that moves is what makes room for the words.
    ui.out.settled = true;
    let side = a.cut_left(if st.chat.list { LIST } else { 0.0 });
    let (first, talk) = (st.chat.first_time(&st.cfg.chat), st.chat.talk());
    head(ui, a.cut_top(HEAD), talk.map_or("", |t| t.title.as_str()));
    if st.chat.list {
        // It comes in from the side along with its sign, which is what was painted last.
        let was = ui.unfold("list");
        list(ui, side);
        ui.leave(was);
    }
    let w = a.w - 2.0 * (AIR + IN);
    let high = write_high(st, ui.p.shared(), w).min(a.h - AIR);
    let foot = a.cut_bottom(high + AIR);
    let foot = rect(foot.x + AIR, foot.y, foot.w - 2.0 * AIR, high);
    if first {
        // Below the signs at the top, but in the middle of all that is free.
        begin::centre(ui, rect(a.x, a.y - if tall(st) { 0.0 } else { 26.0 }, a.w, a.h + if tall(st) { 0.0 } else { 26.0 }));
        return write(ui, foot);
    }
    if talk.is_none() {
        let r = a.center(a.w - 40.0, 36.0).offset(0.0, if tall(st) { -20.0 } else { -14.0 });
        let hello = tr("What would you like to know?");
        ui.part("hello", r, |ui| ui.center(hello, r, 26.0, 600, ui.c.text));
        return write(ui, foot);
    }
    write(ui, foot);
    if begin::needed(st) {
        let r = a.cut_bottom(begin::STRIP + 8.0);
        begin::strip(ui, rect(r.x + AIR, r.y, r.w - 2.0 * AIR, begin::STRIP));
    }
    a.cut_bottom(6.0);
    let view = a.center(COLUMN.min(a.w - 2.0 * 16.0), a.h);
    let sheet = st.chat.sheet(ui.p.shared(), view.w);
    ui.out.begin = st.chat.place().unwrap_or(sheet.total);
    ui.out.body = Some((view, sheet.total));
}

fn head(ui: &mut Ui, a: Rect, title: &str) {
    let (st, c) = (ui.st, ui.c);
    let mut r = a.inset(16.0, 0.0);
    r = rect(r.x, r.y + 14.0, r.w, 36.0);
    let on = st.chat.list;
    let sign = r.cut_left(36.0);
    if st.chat.open.is_some() {
        let b = r.cut_right(36.0);
        let new = tr("New conversation");
        ui.icon_button(b, g::ADD, new, Act::Chat(Chatting::New)).tip = Some(new.into());
    } else {
        let b = r.cut_right(36.0);
        ui.icon_button(b, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Chat))).tip = Some(tr("Settings").into());
    }
    let r = r.inset(10.0, 0.0);
    if !title.is_empty() {
        ui.part("title", r, |ui| {
            let w = ui.p.measure(title, 14.0, 600).min(r.w);
            // Over the middle of the words, as long as that is free on both sides.
            let mid = rect(a.cx() - w / 2.0, r.y, w + 1.0, r.h);
            let q = if mid.x >= r.x && mid.right() <= r.right() { mid } else { r };
            ui.p.text_fading(title, q, Ui::style(14.0, 600, c.text, Align::Left), 24.0)
        });
    }
    ui.part("list sign", sign, |ui| {
        // A page with a side, and the side is what this is about.
        let q = sign.center(18.0, 15.0);
        ui.p.stroke(q, 4.0, 1.5, c.dim);
        ui.p.fill(rect(q.x + 6.0, q.y + 1.0, 1.5, q.h - 2.0), 0.0, c.dim);
        if on {
            ui.p.fill(rect(q.x + 1.0, q.y + 1.0, 5.5, q.h - 2.0), 2.0, c.dim.alpha(c.dim.a * 0.5));
        }
    });
    let s = ui.spot(sign, tr("Conversations"), soft(36.0), Act::Chat(Chatting::List));
    s.role = Role::Toggle(on);
    s.tip = Some(tr("Conversations").into());
}

// The conversations.

/// How high the line is that brings one back, with the gap above it.
const BACK: f32 = 42.0;
/// How many rows of them there is room for.
pub fn rows(st: &State) -> usize {
    ((HIGH - HEAD - 52.0 - 16.0 - if st.chat.gone.is_some() { BACK } else { 0.0 }) / ROW) as usize
}
fn list(ui: &mut Ui, all: Rect) {
    let (st, c) = (ui.st, ui.c);
    // One shade away from the page, with corners that go along with those around it.
    let ground = all.inset(8.0, 8.0);
    let ground = rect(ground.x, ground.y, ground.w + 4.0, ground.h);
    ui.plate("side", ground, inner(PANEL, 8.0), c.card.alpha(c.card.a * 0.6));
    let mut a = ground.inset(8.0, 8.0);
    let find = a.cut_top(38.0);
    ui.field(find, Field::ChatFind, tr("Search"), Some(g::SEARCH), 13.0);
    a.cut_top(8.0);
    undo(ui, &mut a);
    if st.chat.found.is_empty() {
        let none = if st.chat.talks.is_empty() { tr("No conversation yet") } else { tr("Nothing found") };
        let r = rect(a.x, a.y + 26.0, a.w, 20.0);
        return ui.part(none, r, |ui| ui.center(none, r, 12.5, 400, c.faint));
    }
    let room = (a.h / ROW).floor().max(1.0) as usize;
    let first = st.chat.first.min(st.chat.found.len().saturating_sub(room));
    let shown = || st.chat.found.iter().skip(first).take(room).filter_map(|i| st.chat.talks.get(*i));
    if let Some(n) = shown().position(|t| Some(&t.id) == st.chat.open.as_ref()) {
        let r = rect(a.x, a.y + n as f32 * ROW, a.w, ROW).inset(0.0, 1.0);
        ui.light("open", a, r, 13.0, c.track);
    }
    for t in shown() {
        let r = a.cut_top(ROW).inset(0.0, 1.0);
        let q = r.inset(12.0, 0.0);
        if st.chat.naming.as_ref() == Some(&t.id) {
            ui.part(("naming", &t.id), r, |ui| {
                ui.live();
                ui.p.fill(r, 13.0, c.raised);
                let s = ui.spot(r, tr("Name"), 13.0, Act::Field(Field::ChatName));
                (s.role, s.glow) = (Role::Field, None);
                ui.edit(q, Field::ChatName, tr("Name"), 13.0);
            });
            continue;
        }
        let coming = st.chat.answers(&t.id);
        let who = t.messages.last().map_or("", |m| m.maker.name());
        let when = if coming { tr("is answering…").to_string() } else { ago(st, t.used) };
        let sub = format!("{who} · {when}");
        ui.part(("talk", &t.id), r, |ui| {
            ui.p.text_fading(&t.title, rect(q.x, q.y + 6.0, q.w, 19.0), Ui::style(13.0, 500, c.text, Align::Left), 18.0);
            ui.text(&sub, rect(q.x, q.y + 25.0, q.w - 52.0, 17.0), 11.5, 400, if coming { c.accent } else { c.dim });
        });
        let s = ui.spot(r, &t.title, 13.0, Act::Chat(Chatting::Open(t.id.clone())));
        (s.role, s.detail) = (Role::Radio(Some(&t.id) == st.chat.open.as_ref()), sub);
        let of = ui.out.spots.len() - 1;
        for (n, (glyph, label, act)) in [(g::DELETE, tr("Delete"), Chatting::Delete(t.id.clone())), (g::EDIT, tr("Rename"), Chatting::Name(t.id.clone()))].into_iter().enumerate() {
            let b = rect(r.right() - 30.0 - 26.0 * n as f32, r.bottom() - 27.0, 25.0, 25.0);
            let s = ui.spot(b, label, soft(25.0), Act::Chat(act));
            (s.detail, s.tip) = (t.title.clone(), Some(label.into()));
            let at = ui.out.spots.len() - 1;
            ui.out.reveals.push(Reveal { of, at, glyph, look: Look::Plain });
        }
    }
}
/// A conversation can be had back for a moment. That is said where it was.
fn undo(ui: &mut Ui, a: &mut Rect) {
    let c = ui.c;
    if ui.st.chat.gone.is_none() {
        return;
    }
    let r = a.cut_bottom(BACK).cut_bottom(BACK - 6.0);
    let (says, back) = (tr("Conversation deleted"), tr("Undo"));
    let b = ui.p.measure(back, 12.5, 600).ceil() + 20.0;
    ui.part("undo", r, |ui| {
        ui.p.fill(r, 13.0, c.track);
        let q = rect(r.right() - b - 4.0, r.y + 5.0, b, r.h - 10.0);
        ui.text(says, rect(r.x + 12.0, r.y, q.x - r.x - 14.0, r.h), 12.5, 400, c.dim);
        ui.center(back, q, 12.5, 600, c.text);
        ui.spot(q, back, 10.0, Act::Chat(Chatting::Undo));
    });
}

// Where one writes.

fn write(ui: &mut Ui, card: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.plate("write", card, Q, c.card);
    let mut a = rect(card.x + IN, card.y + IN - 2.0, card.w - 2.0 * IN, card.h - IN + 2.0 - 10.0);
    let pick = a.cut_bottom(choice_high(st));
    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(10.0);
    if st.chat.editing.is_some() {
        let mut r = a.cut_top(28.0);
        r.h = 20.0;
        ui.part("editing", r, |ui| {
            ui.text(tr("Your last question. What follows is answered again."), rect(r.x, r.y, r.w - 90.0, r.h), 12.0, 400, c.dim);
            let leave = tr("Cancel");
            let w = ui.p.measure(leave, 12.0, 600).ceil() + 16.0;
            let b = rect(r.right() - w + 8.0, r.y - 2.0, w, 24.0);
            ui.center(leave, b, 12.0, 600, c.dim);
            ui.spot(b, leave, 12.0, Act::Chat(Chatting::Leave));
        });
    }
    if !st.chat.pictures.is_empty() || st.chat.bringing > 0 {
        let mut r = a.cut_top(THUMB + 12.0);
        for (i, (p, b)) in st.chat.pictures.iter().enumerate() {
            let w = (THUMB * p.w as f32 / p.h.max(1) as f32).clamp(38.0, 100.0);
            let q = r.cut_left(w);
            r.cut_left(8.0);
            let q = rect(q.x, q.y, q.w, THUMB);
            ui.part(("picture", &p.file), q, |ui| ui.p.image(b, q, 10.0, 1.0));
            let drop = tr("Remove the picture");
            let x = rect(q.right() - 23.0, q.y + 3.0, 20.0, 20.0);
            ui.part(("remove", &p.file), x, |ui| {
                // It lies on a picture, which can have any colour.
                let (white, shade) = (Color::WHITE, Color::BLACK.alpha(0.6)); // typed
                ui.p.fill(x, 10.0, shade);
                ui.p.icon(g::CLOSE, x, 9.0, white);
            });
            ui.spot(x, drop, 10.0, Act::Chat(Chatting::Drop(i))).tip = Some(drop.into());
        }
        for i in 0..st.chat.bringing.min(MOST) {
            let q = r.cut_left(THUMB);
            r.cut_left(8.0);
            let q = rect(q.x, q.y, q.w, THUMB);
            ui.part(("coming", i), q, |ui| ui.p.fill(q, 10.0, c.track));
        }
    }
    words(ui, a);
    let mut r = foot;
    // Send, or stop what is coming.
    let b = r.cut_right(FOOT);
    let b = rect(b.x + 6.0, b.y, FOOT, FOOT);
    let ready = !st.draft(Field::Chat).trim().is_empty() || !st.chat.pictures.is_empty();
    let answering = st.chat.answering();
    let (label, act) = if answering { (tr("Stop"), Chatting::Stop) } else { (tr("Send"), Chatting::Send) };
    let on = answering || ready;
    ui.plate("send", b, FOOT / 2.0, if on { c.primary } else { c.track });
    ui.part(("send", answering), b, |ui| {
        let ink = if on { c.on_primary } else { c.faint };
        if answering {
            ui.p.fill(b.center(10.0, 10.0), 2.5, ink);
        } else {
            arrow(ui, b, ink);
        }
    });
    let s = ui.spot(b, label, FOOT / 2.0, Act::Chat(act));
    (s.off, s.tip) = (!on, Some(label.into()));
    if !on {
        s.glow = None;
    }
    r.cut_right(8.0);
    who(ui, rect(r.x - 12.0, r.y, r.w + 12.0, r.h));
    if st.chat.choosing {
        // What there is to choose from rides along with the line it opens under.
        let was = ui.unfold("choose");
        choose(ui, pick);
        ui.leave(was);
    }
}
/// An arrow that points up, with round ends.
fn arrow(ui: &Ui, r: Rect, ink: smooth_core::color::Color) {
    let (x, y) = (r.cx(), r.cy());
    ui.p.line((x, y + 6.0), (x, y - 5.5), 2.0, ink);
    ui.p.line((x - 5.0, y - 1.0), (x, y - 6.0), 2.0, ink);
    ui.p.line((x + 5.0, y - 1.0), (x, y - 6.0), 2.0, ink);
}
/// The words of the question, as many lines as they take. Beyond that the caret stays in view.
fn words(ui: &mut Ui, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let shown = text(st);
    let Some(r) = st.chat.composed(ui.p.shared(), &shown, a.w) else { return };
    ui.begin("words", a);
    ui.live();
    let who = st.chat.who(&st.cfg.chat);
    let hint = match who {
        Some(m) => tr("Ask {}").replace("{}", m.name()),
        None => tr("Write your question").into(),
    };
    let s = ui.spot(a.inset(-IN + 4.0, -6.0), &hint, 0.0, Act::Field(Field::Chat));
    (s.role, s.glow) = (Role::Field, None);
    if shown.is_empty() {
        ui.text(&hint, rect(a.x + 2.0, a.y, a.w, WRITE.line), WRITE.size, 400, c.faint);
    }
    ui.written(a, Field::Chat, &shown, &r, WRITE.size);
    ui.end();
}
/// The name of a model beside that of its maker: "Opus 5.6".
fn short(m: Maker, name: &str) -> &str {
    name.strip_prefix(m.name()).map(str::trim_start).filter(|s| !s.is_empty()).unwrap_or(name)
}
/// Who is asked, and which of its models.
fn who(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(m) = st.chat.who(&st.cfg.chat) else {
        // For those who have a key of their own.
        let set = tr("Other ways");
        let w = ui.p.measure(set, 13.0, 600).ceil() + 24.0;
        ui.button(rect(r.x, r.y + 2.0, w, 30.0), None, set, Kind::Quiet, Act::Chat(Chatting::SetUp(Maker::Router)));
        return;
    };
    let site = &st.chat.sites[m as usize];
    let model = match (st.chat.model(&st.cfg.chat, m), &site.models) {
        (Some(x), _) => short(m, &x.name).into(),
        (_, Some(Err(Trouble::Offline))) => tr("No connection").into(),
        _ => String::new(),
    };
    let a = ui.p.measure(m.name(), 13.0, 600).ceil() + 1.0;
    let b = if model.is_empty() { 0.0 } else { ui.p.measure(&model, 13.0, 400).ceil() + 8.0 };
    let q = rect(r.x, r.y + 2.0, (12.0 + a + b + 24.0).min(r.w), 30.0);
    ui.part("who", q, |ui| {
        ui.text(m.name(), rect(q.x + 12.0, q.y, a, q.h), 13.0, 600, c.text);
        ui.text(&model, rect(q.x + 12.0 + a + 7.0, q.y, q.w - 12.0 - a - 7.0 - 22.0, q.h), 13.0, 400, c.dim);
        ui.p.icon(if st.chat.choosing { g::UP } else { g::DOWN }, rect(q.right() - 22.0, q.y + 0.5, 12.0, q.h), 8.0, c.dim);
    });
    let s = ui.spot(q, &format!("{} {model}", m.name()), 15.0, Act::Chat(Chatting::Choose));
    (s.role, s.detail) = (Role::Fold(st.chat.choosing), tr("Who answers").into());
    // What a question costs is said where it is asked.
    let paid = st.chat.model(&st.cfg.chat, m).and_then(|x| x.paid);
    let (label, act) = match (m, st.chat.way(&st.cfg.chat, m), paid) {
        (Maker::ChatGpt, Way::Account | Way::Program, _) => (tr("Your ChatGPT plan"), Some(Chatting::Usage)),
        (Maker::Router, _, Some(false)) => (tr("Free"), None),
        (Maker::Router, _, Some(true)) => (tr("Paid with your credit"), None),
        _ => return,
    };
    let w = ui.p.measure(label, 12.0, 400).ceil() + 1.0;
    let b = rect(r.right() - w - 10.0, q.y, w + 10.0, q.h);
    if b.x < q.right() + 8.0 {
        return;
    }
    ui.part(("costs", label), b, |ui| ui.text(label, rect(b.x + 5.0, b.y, w, b.h), 12.0, 400, c.faint));
    if let Some(a) = act {
        let s = ui.spot(b, label, 10.0, Act::Chat(a));
        (s.role, s.detail, s.tip) = (Role::Link, tr("See my usage").into(), Some(tr("See my usage").into()));
    }
}
fn choose(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(8.0);
    let Some(now) = st.chat.who(&st.cfg.chat) else { return };
    let top = a.cut_top(38.0);
    // Only those who can be asked, and one more place to add somebody.
    let there: Vec<Maker> = Maker::ALL.into_iter().filter(|m| st.chat.ready(&st.cfg.chat, *m)).collect();
    let more = there.len() < Maker::ALL.len();
    let cells = top.inset(3.0, 3.0).columns(there.len() + more as usize, 3.0);
    ui.plate("makers", top, 13.0, c.well);
    if let Some(i) = there.iter().position(|m| *m == now) {
        ui.light("maker", top, cells[i], 10.0, c.raised);
    }
    for (m, r) in there.iter().zip(&cells) {
        let (m, r) = (*m, *r);
        ui.part(("maker", m.name()), r, |ui| ui.center(m.name(), r, 13.0, if m == now { 600 } else { 400 }, if m == now { c.text } else { c.dim }));
        ui.spot(r, m.name(), 10.0, Act::Chat(Chatting::Ask(m))).role = Role::Radio(m == now);
    }
    if let Some(r) = cells.get(there.len()).copied() {
        let add = tr("Add another");
        ui.part("add", r, |ui| ui.center(add, r, 13.0, 400, c.faint));
        ui.spot(r, add, 10.0, Act::Open(What::Settings(Page::Chat)));
    }
    a.cut_top(8.0);
    let all = models(st);
    let chosen = st.chat.model(&st.cfg.chat, now).map(|m| m.id.clone());
    ui.within(now.name(), |ui| {
        if all.is_empty() {
            let r = a.cut_top(MODEL);
            let says = match &st.chat.sites[now as usize].models {
                Some(Err(t)) => t.says(now, |_| String::new()),
                _ => tr("Asking for the models…").into(),
            };
            return ui.part(&says, r, |ui| ui.text(&says, r.inset(10.0, 0.0), 12.5, 400, c.dim));
        }
        let n = cols(all.len());
        for row in all.chunks(n) {
            let r = a.cut_top(MODEL);
            for (x, q) in row.iter().zip(r.columns(n, 6.0)) {
                let on = chosen.as_ref() == Some(&x.id);
                ui.part(("model", &x.id), q, |ui| {
                    let mut t = q.inset(12.0, 0.0);
                    if on {
                        ui.p.icon(g::CHECK, t.cut_right(16.0), 12.0, c.chosen);
                    }
                    if let Some(p) = x.paid {
                        // Nobody finds out afterwards that something was not free.
                        let says = if p { tr("Paid") } else { tr("Free") };
                        let w = ui.p.measure(says, 12.0, 400).ceil() + 1.0;
                        ui.text(says, t.cut_right(w), 12.0, 400, if p { c.dim } else { c.faint });
                        t.cut_right(8.0);
                    }
                    ui.text(short(now, &x.name), t, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
                });
                ui.spot(q, short(now, &x.name), 10.0, Act::Chat(Chatting::Model(now, x.id.clone())));
                let s = ui.out.spots.last_mut().unwrap();
                s.role = Role::Radio(on);
                if let Some(p) = x.paid {
                    s.detail = if p { tr("Paid") } else { tr("Free") }.into();
                }
            }
        }
        if st.chat.models(now).len() > FEW {
            let r = a.cut_top(MODEL);
            let more = if st.chat.more { tr("Show fewer") } else { tr("All models") };
            ui.part("more", r, |ui| ui.text(more, r.inset(12.0, 0.0), 12.5, 400, c.faint));
            ui.spot(r, more, 10.0, Act::Chat(Chatting::More)).role = Role::Fold(st.chat.more);
        }
    });
}

// What was said.

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let a = ui.p.area();
    let sheet = st.chat.sheet(ui.p.shared(), a.w);
    let talk = st.chat.talk();
    // For those who hear it: every message is one thing. Words are marked and read below that.
    for ((y, h), m) in sheet.messages.iter().zip(talk.iter().flat_map(|t| &t.messages)) {
        let label = if m.mine { tr("You").to_string() } else { m.maker.name().to_string() };
        let s = ui.spot(rect(0.0, *y, a.w, *h), &label, 0.0, Act::None);
        (s.role, s.glow, s.detail) = (Role::Text, None, m.text.clone());
    }
    if ui.staged {
        ui.out.sheet = Some(sheet.clone());
    } else {
        still(ui, &sheet);
    }
    for (r, to) in sheet.links() {
        let s = ui.spot(r.inset(-2.0, -1.0), to, 5.0, Act::Chat(Chatting::Link(to.into())));
        (s.role, s.tip) = (Role::Link, Some(to.into()));
    }
    for (r, s) in &sheet.stands {
        stand(ui, *r, s);
    }
}
/// In a picture nothing has a layer of its own.
fn still(ui: &mut Ui, sheet: &Sheet) {
    let c = ui.c;
    for (_, y, i) in &sheet.items {
        if let Some((r, q, g)) = i.card {
            ui.p.fill(r.offset(0.0, *y), q, if g == Ground::Ask { c.card.alpha(c.card.a * 1.45) } else { c.card });
        }
        ui.p.inner(rect(0.0, *y, sheet.w, i.h), |p| i.paint(p, 0..i.len, &c));
    }
    if let Some((x, y)) = sheet.waits {
        ui.p.circle(x + 5.5, y + 11.5, 4.5, c.text.alpha(0.7));
    }
}
fn stand(ui: &mut Ui, r: Rect, s: &Stand) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = st.chat.talk() else { return };
    match s {
        Stand::Pictures(n) => {
            // From the right, where the question is.
            let mut x = r.right();
            for p in t.messages[*n].pictures.iter().rev() {
                let w = (r.h * p.w as f32 / p.h.max(1) as f32).clamp(64.0, 260.0);
                x -= w;
                let q = rect(x, r.y, w, r.h);
                x -= 8.0;
                let b = st.chat.look(p);
                ui.part(("picture", &p.file), q, |ui| match &b {
                    Some(b) => ui.p.image(b, q, 14.0, 1.0),
                    None => ui.p.fill(q, 14.0, c.card),
                });
            }
        }
        Stand::Code(n, lang) => {
            let done = st.chat.copied == Some(Copied::Code(*n));
            let (label, copy) = (if done { tr("Copied") } else { tr("Copy") }, Act::Chat(Chatting::CopyCode(*n)));
            let w = ui.p.measure(label, 12.0, 400).ceil() + 36.0;
            let name = rect(r.x + 14.0, r.y + 3.0, r.w - w - 24.0, r.h - 4.0);
            ui.part(("language", n), name, |ui| ui.text(language(lang), name, 12.0, 400, c.dim));
            let b = rect(r.right() - w - 5.0, r.y + 5.0, w, r.h - 9.0);
            ui.part(("copy code", n), b, |ui| {
                ui.p.icon(if done { g::CHECK } else { g::COPY }, rect(b.x + 9.0, b.y, 14.0, b.h), 12.0, if done { c.text } else { c.dim });
                ui.text(label, rect(b.x + 28.0, b.y, b.w - 30.0, b.h), 12.0, 400, if done { c.text } else { c.dim });
            });
            ui.spot(b, tr("Copy"), 9.0, copy).detail = language(lang).into();
        }
        Stand::Acts(n) => acts(ui, r, *n),
        Stand::Trouble(n) => {
            let m = &t.messages[*n];
            let (says, (label, act, also)) = (says(st, m), helps(st, m));
            let can = !st.chat.answering() && *n + 1 == t.messages.len() && st.chat.entry.is_none();
            let w = ui.p.measure(&label, 13.0, 600).ceil() + 30.0;
            ui.plate(("trouble", n), r, 16.0, c.card);
            // With two things to do they stand below the words, with one beside them.
            let two = crate::sheet::two(m);
            let q = if two { rect(r.x + 16.0, r.y + 6.0, r.w - 32.0, 48.0) } else { rect(r.x + 16.0, r.y, r.w - 32.0 - if can { w + 14.0 } else { 0.0 }, r.h) };
            ui.part(("trouble", n), q, |ui| {
                let h = ui.p.height(&says, 13.0, 400, q.w).min(q.h - 4.0);
                ui.para(&says, rect(q.x, q.cy() - h / 2.0, q.w, h + 1.0), 13.0, c.text);
            });
            let s = ui.spot(q, &says, 0.0, Act::None);
            (s.role, s.glow) = (Role::Text, None);
            if can {
                let b = if two { rect(r.x + 16.0, r.bottom() - 46.0, w, 32.0) } else { rect(r.right() - 16.0 - w, r.cy() - 16.0, w, 32.0) };
                ui.button(b, None, &label, if two { Kind::Primary } else { Kind::Normal }, Act::Chat(act));
                if let Some((label, act)) = also {
                    let w = ui.p.measure(&label, 13.0, 600).ceil() + 30.0;
                    ui.button(rect(b.right() + 6.0, b.y, w, 32.0), None, &label, Kind::Quiet, Act::Chat(act));
                }
            }
        }
    }
}
/// What can be done with a message: quiet signs in a row, only as many as make sense there.
fn acts(ui: &mut Ui, r: Rect, n: usize) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = st.chat.talk() else { return };
    let (m, free) = (&t.messages[n], !st.chat.answering());
    let mut v: Vec<(char, &'static str, Chatting)> = vec![];
    // Below a question that has just been asked nothing is to be done yet.
    if !m.text.is_empty() && (free || n + 2 < t.messages.len()) {
        let done = st.chat.copied == Some(Copied::Message(n));
        v.push(if done { (g::CHECK, tr("Copied"), Chatting::Copy(n)) } else { (g::COPY, tr("Copy"), Chatting::Copy(n)) });
    }
    if free && m.mine && t.last_question() == Some(n) {
        v.push((g::EDIT, tr("Edit"), Chatting::Edit));
    }
    if free && !m.mine && n + 1 == t.messages.len() && !crate::sheet::trouble(m) {
        v.push((g::REFRESH, tr("Another answer"), Chatting::Again));
    }
    // The Store wants whoever reads an answer to be able to tell about it right there.
    if st.packaged && free && !m.mine && !m.text.is_empty() {
        v.push((g::FLAG, tr("Report this answer"), Chatting::Report(n)));
    }
    const B: f32 = 30.0;
    let w = v.len() as f32 * B;
    let from = if m.mine { r.right() - w } else { r.x - 8.0 };
    for (i, (glyph, label, act)) in v.into_iter().enumerate() {
        let b = rect(from + i as f32 * B, r.y, B, B);
        let done = glyph == g::CHECK;
        ui.part(("act", n, i), b, |ui| ui.p.icon(glyph, b, 13.0, if done { c.text } else { c.faint }));
        let s = ui.spot(b, label, soft(B), Act::Chat(act));
        s.tip = Some(label.into());
    }
}
fn language(s: &str) -> &str {
    match s {
        "" => tr("Code"),
        "rust" | "rs" => "Rust",
        "python" | "py" => "Python",
        "javascript" | "js" => "JavaScript",
        "typescript" | "ts" => "TypeScript",
        "json" => "JSON",
        "html" => "HTML",
        "css" => "CSS",
        "sql" => "SQL",
        "bash" | "sh" | "shell" => "Shell",
        "powershell" | "ps1" => "PowerShell",
        "csharp" | "cs" => "C#",
        "cpp" | "c++" => "C++",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "java" => "Java",
        "go" => "Go",
        s => s,
    }
}

/// What the widget says for those who cannot see its sign.
pub fn news(c: &Chat) -> &'static str {
    if c.unseen.is_none() && c.calls() {
        return tr("Everything is there");
    }
    match (c.busy(), c.unseen.is_some()) {
        (true, _) => tr("An answer is coming"),
        (_, true) => tr("Your answer is there"),
        _ => "",
    }
}
