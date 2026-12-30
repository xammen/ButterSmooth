//! What was copied: a row of cards under Win+V, the newest first, with a closer look at one of them; and the card of a
//! screenshot that was just taken. What the row does when it moves is in `cards.rs`; here is what it looks like.
use super::home::ago;
use crate::cards::Stage;
use crate::icons::{BIG, CARD_PICTURE, LARGE};
use crate::logo::Still;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::mark;
use smooth_compose::rich::Voice;
use smooth_compose::{Align, TextStyle};
use smooth_core::color::{ink_on, Color};
use smooth_core::config::Edge;
use smooth_core::i18n::{plural, tr};
use smooth_core::secret::Kind as Secrecy;
use smooth_core::stash::{Look, Sort, StashItem, StashKind, Veil};
use smooth_core::tips::Tip;
use smooth_core::{inner, outer, rect, Rect};

pub const PAD: f32 = 18.0;
const HEAD: f32 = 40.0;
const FOOT: f32 = 26.0;
/// Between the search, the cards and the line below them.
const BETWEEN: f32 = 14.0;
const WIDE: f32 = 1280.0;
/// A card, and how far it is from one to the next.
pub const CARD_W: f32 = 216.0;
pub const CARD_H: f32 = 200.0;
pub const PITCH: f32 = CARD_W + 12.0;
/// Room above and below the cards for the frame around the chosen one.
const AIR: f32 = 8.0;
/// How far that frame is from its card, with its line.
pub const RING: f32 = 4.0;
/// The line at the foot of a card.
const LINE_H: f32 = 34.0;
/// The part above the row in which one is shown closer.
const CLOSER: f32 = 380.0;
const SIDE: f32 = 232.0;

/// Where everything is on the panel.
struct Plan {
    head: Rect,
    /// The window onto the row, from edge to edge.
    row: Rect,
    foot: Rect,
    /// One of them from close by, and what can be done with it.
    closer: Option<(Rect, Rect)>,
}
const LOW: f32 = PAD + HEAD + BETWEEN + CARD_H + 10.0 + FOOT + 12.0;

fn closer_height(ctx: Ctx) -> f32 {
    CLOSER.min(ctx.h - LOW - BETWEEN - 100.0).max(120.0)
}
/// Whether one of them is shown closer right now.
pub fn closer(st: &State) -> Option<&StashItem> {
    st.stash.get(*st.clips.get(st.selected)?).filter(|_| st.closer && st.picked.is_empty())
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let more = if closer(st).is_some() { closer_height(ctx) + BETWEEN } else { 0.0 };
    (WIDE.min(ctx.w - 24.0), LOW + more)
}
fn plan(st: &State, a: Rect, ctx: Ctx) -> Plan {
    let more = closer(st).map(|_| closer_height(ctx));
    // The row stays where it is, beside the bar. What is shown closer comes in on the other side.
    let above = st.cfg.bar.edge == Edge::Bottom;
    let top = if above { more.map_or(0.0, |h| h + BETWEEN) } else { 0.0 };
    let w = a.w - 2.0 * PAD;
    let row = top + PAD + HEAD + BETWEEN - AIR;
    Plan {
        head: rect(PAD, top + PAD, w, HEAD),
        row: rect(0.0, row, a.w, CARD_H + 2.0 * AIR),
        foot: rect(PAD, row + CARD_H + 2.0 * AIR + 2.0, w, FOOT),
        closer: more.map(|h| {
            let mut all = rect(PAD, if above { PAD } else { LOW - 12.0 + BETWEEN }, w, h);
            let side = all.cut_right(SIDE);
            all.cut_right(BETWEEN);
            (all, side)
        }),
    }
}
/// Where a card is in the row, seen from the window onto it.
pub fn place(i: usize) -> Rect {
    rect(PAD + i as f32 * PITCH, AIR, CARD_W, CARD_H)
}
/// How far all of them reach.
pub fn total(n: usize) -> f32 {
    2.0 * PAD + (n as f32 * PITCH - (PITCH - CARD_W)).max(0.0)
}

fn typing(st: &State) -> bool {
    !st.draft(Field::Clips).trim().is_empty()
}
/// The filters there are at the moment.
pub fn sorts(st: &State) -> impl Iterator<Item = Sort> + '_ {
    let kept = st.sort == Sort::Kept || st.stash.items.iter().any(|i| i.pinned);
    Sort::ALL.into_iter().filter(move |s| *s != Sort::Kept || kept)
}
/// All that the panel says around the row. As long as it is the same, only cards have to be looked after.
pub fn steady(st: &State) -> u64 {
    let near = closer(st).map(|i| {
        let reading = st.reading.as_ref().filter(|r| r.id == i.id).map(|r| r.why.as_ref().map(|w| w.says()));
        (i.id, i.pinned, ago(st, i.at), reading, i.veil.as_ref().map(|v| (v.lifted, v.whole)))
    });
    let t = st.drafts.get(&Field::Clips);
    let written = t.map(|t| (t.display_text(), t.display_caret(), t.selection(), t.preedit_range()));
    let picked = (st.picked.len(), st.stash.joined(&st.picked).is_some(), all_kept(st));
    let deleted = st.deleted.iter().map(|d| d.len()).sum::<usize>();
    let some = (st.clips.is_empty(), st.stash.items.iter().any(|i| i.pinned), st.stash.items.iter().any(|i| !i.pinned));
    mark((near, format!("{written:?}{:?}{:?}", st.field, st.sort), picked, deleted, some, (st.cfg.feeds.clipboard, st.tip)))
}
fn all_kept(st: &State) -> bool {
    st.picked.iter().all(|id| st.stash.get(*id).is_some_and(|i| i.pinned))
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let a = ui.p.area();
    let mut p = plan(st, a, ui.ctx);
    super::emoji::places(ui, &mut p.head);
    if st.emoji.on {
        return super::emoji::draw(ui, p.head, p.row, p.foot);
    }
    ui.out.place.0 = Sort::ALL.iter().position(|s| *s == st.sort).unwrap_or(0) as i32;
    (ui.out.brisk, ui.out.settled) = (typing(st), st.settled);
    ui.out.steady = Some(steady(st));

    let mut top = p.head;
    let sorts: Vec<_> = sorts(st).map(|s| (sort_name(s).to_string(), s == st.sort, Act::Sort(s))).collect();
    let w: f32 = sorts.iter().map(|s| ui.p.measure(&s.0, 12.5, 600) + 24.0).fold(0.0, f32::max) * sorts.len() as f32;
    ui.segments(top.cut_right(w.min(top.w * 0.62)), &sorts);
    top.cut_right(10.0);
    // On a wide screen a field as long as the rest of the panel would look like a page of its own.
    ui.field(rect(top.x, top.y, top.w.min(420.0), top.h), Field::Clips, tr("Search what you copied"), Some(g::SEARCH), 15.0);
    foot(ui, p.foot);

    let r = p.row;
    if st.clips.is_empty() {
        if typing(st) {
            return ui.rest(r, Still::Dish, tr("Nothing found"), &tr("Nothing matches “{}”").replace("{}", st.draft(Field::Clips).trim()));
        }
        if !st.cfg.feeds.clipboard {
            ui.empty(rect(r.x, r.y, r.w, r.h - 44.0), g::STASH, tr("What you copy is not remembered"), tr("You decide that in the settings, under Privacy"));
            ui.button(rect(r.cx() - 80.0, r.cy() + 30.0, 160.0, 32.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Privacy)));
            return;
        }
        return ui.rest(r, Still::Slice, tr("Nothing copied yet"), tr("What you copy appears here"));
    }
    let look = closer(st).zip(p.closer);
    let stage = Stage { area: r, closer: look.map(|(i, (at, _))| sheet_place(ui, i, at)) };
    ui.out.cards = Some(stage);
    if let Some((i, (_, side))) = look {
        ui.part("beside", side, |ui| {
            ui.live();
            beside(ui, i, side);
        });
    }
    // On glass the row has a life of its own. In a picture it is just painted.
    if !ui.staged {
        still(ui, stage);
    }
}

/// The row as it stands, for pictures of it.
fn still(ui: &mut Ui, stage: Stage) {
    let st = ui.st;
    let shift = (place(st.selected).right() + PAD - stage.area.w).max(0.0);
    ui.p.clip(stage.area);
    for (n, id) in st.clips.iter().enumerate() {
        let r = place(n).offset(stage.area.x - shift, stage.area.y);
        let Some(i) = st.stash.get(*id).filter(|_| ui.p.sees(r)) else { continue };
        ui.p.inner(r, |p| {
            let mut ui = Ui::new(p, st, ui.ctx);
            face(&mut ui, i);
            let line = rect(0.0, CARD_H - LINE_H, CARD_W, LINE_H);
            ui.p.inner(line, |p| {
                let mut ui = Ui::new(p, st, ui.ctx);
                if st.pointing && n == st.selected {
                    tools(&mut ui, i);
                } else {
                    caption(&mut ui, i);
                }
            });
        });
        if st.picked.contains(id) {
            ui.p.stroke(r, CARD, 2.0, ui.c.accent);
        }
        if n == st.selected {
            ui.p.stroke(r.inset(-RING, -RING), outer(CARD, RING), 2.0, ui.c.chosen);
        }
    }
    ui.p.unclip();
    if let Some((i, r)) = closer(st).zip(stage.closer) {
        ui.p.inner(r, |p| sheet(&mut Ui::new(p, st, ui.ctx), i));
    }
}

/// A small button with its name, for the line at the foot.
fn chip<'o>(ui: &'o mut Ui, r: Rect, glyph: Option<char>, label: &str, ink: Color, act: Act) -> &'o mut Spot {
    let c = ui.c;
    ui.p.fill(r, r.h / 2.0, c.track);
    let mut row = r.inset(11.0, 0.0);
    if let Some(glyph) = glyph {
        ui.p.icon(glyph, row.cut_left(13.0), 12.0, ink);
        row.cut_left(6.0);
    }
    ui.text(label, row, 11.5, 600, ink);
    ui.spot(r, label, r.h / 2.0, act)
}
fn chip_width(ui: &Ui, glyph: bool, label: &str) -> f32 {
    ui.p.measure(label, 11.5, 600) + 24.0 + if glyph { 19.0 } else { 0.0 }
}
fn count(ui: &mut Ui, r: &mut Rect, n: &str) {
    let w = ui.p.measure(n, 12.0, 600) + 14.0;
    ui.text(n, r.cut_left(w), 12.0, 600, ui.c.text);
}

/// One line: what the keys do, or what can be done with all that is selected, or the way back from what was just deleted.
fn foot(ui: &mut Ui, mut r: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.picked.is_empty() && st.stash.items.iter().any(|i| !i.pinned) {
        let clear = tr("Clear everything");
        let b = r.cut_right(ui.p.measure(clear, 11.5, 400) + 20.0);
        // Its words end where the cards do.
        let b = b.offset(10.0, 0.0);
        ui.part("clear", b, |ui| {
            ui.center(clear, b, 11.5, 400, c.dim);
            ui.spot(b, clear, 9.0, Act::StashClear).tip = Some(tr("What you keep stays").into());
        });
        r.cut_right(6.0);
    }
    if !st.picked.is_empty() {
        ui.part("together", r, |ui| {
            let mut r = r;
            count(ui, &mut r, &plural(st.picked.len() as u64, "selected item", "selected items"));
            let mut all = vec![];
            if st.stash.joined(&st.picked).is_some() {
                all.extend([(Some(g::PASTE), tr("Paste"), Act::PickPaste), (Some(g::COPY), tr("Only copy"), Act::PickCopy)]);
            }
            all.push(if all_kept(st) { (Some(g::UNPIN), tr("Unpin"), Act::PickPin) } else { (Some(g::PIN), tr("Keep"), Act::PickPin) });
            all.push((Some(g::DELETE), tr("Delete"), Act::PickDelete));
            if st.picked.len() < st.clips.len() {
                all.push((None, tr("Select all"), Act::PickAll));
            }
            all.push((None, tr("Deselect"), Act::PickNone));
            for (glyph, label, act) in all {
                let w = chip_width(ui, glyph.is_some(), label);
                if w > r.w {
                    break;
                }
                chip(ui, r.cut_left(w), glyph, label, if glyph.is_some() { c.text } else { c.dim }, act);
                r.cut_left(6.0);
            }
        });
    } else if !st.deleted.is_empty() {
        ui.part("deleted", r, |ui| {
            let mut r = r;
            count(ui, &mut r, &plural(st.deleted.iter().map(|d| d.len() as u64).sum(), "item deleted", "items deleted"));
            let w = chip_width(ui, false, tr("Undo"));
            chip(ui, r.cut_left(w), None, tr("Undo"), c.text, Act::StashUndo);
        });
    } else if !st.clips.is_empty() {
        let near = closer(st).is_some();
        if st.tip == Some(Tip::Several) && crate::tips::line(ui, Tip::Several, r.inset(2.0, 0.0), Align::Left).is_some() {
            return;
        }
        ui.part(("hint", near), r, |ui| {
            let says = if near { tr("{} to paste · {} to go back") } else { tr("{} to paste · {} to look closer") };
            let says = says.replacen("{}", tr("Enter"), 1).replacen("{}", tr("Space"), 1);
            ui.text(&says, r.inset(2.0, 0.0), 11.5, 400, c.faint);
        });
    }
}

fn sort_name(s: Sort) -> &'static str {
    match s {
        Sort::All => tr("All"),
        Sort::Texts => tr("Texts"),
        Sort::Pictures => tr("Pictures"),
        Sort::Links => tr("Links"),
        Sort::Files => tr("Files"),
        Sort::Kept => tr("Kept"),
    }
}

// One card.

/// What lies under the line at the foot of a card, and so in which colours it is written.
#[derive(Clone, Copy, PartialEq)]
enum Ground {
    Card,
    /// A picture can have any colour. Its foot is shaded, and written on in white.
    Picture,
    Color(Color),
}
impl Ground {
    fn of(st: &State, i: &StashItem) -> Ground {
        match i.look() {
            Look::Color(c) => Ground::Color(c),
            Look::Picture if st.icon(&card_picture(i)).is_some_and(|b| fills(i, b.w, b.h)) => Ground::Picture,
            _ => Ground::Card,
        }
    }
    /// The colour of the words, and of a light behind them.
    fn inks(self, c: &smooth_core::color::Palette) -> (Color, Color) {
        match self {
            Ground::Card => (c.dim, c.track),
            Ground::Picture => (Color::WHITE.alpha(0.88), Color::WHITE.alpha(0.2)), // typed
            Ground::Color(k) => (ink_on(k).alpha(0.75), ink_on(k).alpha(0.14)),
        }
    }
}
fn card_picture(i: &StashItem) -> String {
    format!("{CARD_PICTURE}{}", i.face().unwrap_or_default())
}
/// Whether a picture can be cut to the shape of a card. Of something very long or very small nothing would be left.
fn fills(i: &StashItem, w: u32, h: u32) -> bool {
    let (w, h) = i.picture.map_or((w, h), |p| (p.w, p.h));
    let shape = w as f32 / h.max(1) as f32;
    (0.42..=2.7).contains(&shape) && w as f32 >= CARD_W * 0.7 && h as f32 >= CARD_H * 0.6
}

/// Changes whenever a card has to be painted again: another picture, other colours.
pub fn face_mark(st: &State, i: &StashItem) -> u64 {
    let b = |k: String| st.icon(&k).map_or(0, |b| std::rc::Rc::as_ptr(&b) as usize);
    let seen = match i.look() {
        Look::Picture => b(card_picture(i)),
        Look::Files => match &i.kind {
            StashKind::Files(f) => f.iter().take(ROWS).fold(0, |h, f| h ^ b(f.clone())),
            _ => 0,
        },
        _ => 0,
    };
    mark((seen, i.id, i.veil.as_ref().map(|v| (v.lifted, v.whole)), colours(st)))
}
fn colours(st: &State) -> u64 {
    let c = &st.pal;
    mark([c.text, c.card, c.accent, c.dim, c.track, c.well].map(|c| [c.r, c.g, c.b, c.a].map(f32::to_bits)))
}
pub fn caption_mark(st: &State, i: &StashItem) -> u64 {
    let icon = i.source.as_ref().filter(|s| !s.program.is_empty()).and_then(|s| st.icon(&s.program)).map_or(0, |b| std::rc::Rc::as_ptr(&b) as usize);
    let ground = Ground::of(st, i).inks(&st.pal).0;
    let icon = (icon, i.veil.as_ref().map(secret_name));
    mark((icon, ago(st, i.at), i.pinned, st.picked.is_empty(), st.picked.contains(&i.id), [ground.r, ground.g, ground.b].map(f32::to_bits), colours(st)))
}

/// An address may go on in the next line after its signs, and nowhere else.
fn supple(link: &str) -> String {
    let mut out = String::with_capacity(link.len() * 2);
    for c in link.chars() {
        // Not before this one, which begins something.
        if c == '%' {
            out.push('\u{2060}');
        }
        out.push(c);
        if matches!(c, '/' | '?' | '&' | '=' | '-' | '_') {
            out.push('\u{200B}');
        }
    }
    out
}
/// What a password is called.
fn secret_name(v: &Veil) -> &'static str {
    match v.kind {
        Secrecy::Password => tr("Password"),
        Secrecy::Key => tr("Secret key"),
    }
}
/// A password in letters that cannot be taken for one another, as large as it fits into one line, or in several small ones.
fn spell(ui: &mut Ui, t: &str, a: Rect, sizes: &[f32], middle: bool) {
    for (n, &size) in sizes.iter().enumerate() {
        let line = (size * 1.4).round();
        let voice = Voice { size, weight: 500, line, align: if middle { Align::Center } else { Align::Left }, mono: true };
        let Ok(r) = ui.p.shared().rich(t, voice, &[], a.w) else { return };
        if r.h > line * 1.5 && n + 1 < sizes.len() {
            continue;
        }
        let h = r.h.min((a.h / line).floor().max(1.0) * line);
        ui.p.clip(rect(a.x, a.y, a.w, a.h));
        ui.p.rich(&r, (a.x, if middle { a.cy() - h / 2.0 } else { a.y }), &[ui.c.text], None);
        return ui.p.unclip();
    }
}
/// As many whole lines of a text as there is room for.
fn para(ui: &Ui, t: &str, a: Rect, size: f32, weight: u16, color: Color) -> f32 {
    let line = ui.p.height("Hg", size, weight, 1000.0).max(1.0);
    let h = ui.p.height(t, size, weight, a.w).min((a.h / line).floor().max(1.0) * line);
    ui.p.text(t, rect(a.x, a.y, a.w, h + 0.5), TextStyle { size, weight, align: Align::Left, color, wrap: true });
    h
}
/// Without empty lines at its ends, in between at most none, and no more of it than fits on a card.
fn tight(t: &str, most: usize) -> String {
    let head: String = t.trim().chars().take(most).collect();
    head.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}
/// Lines of a program without what all of them are set in by.
fn flush(t: &str, lines: usize) -> String {
    let t: String = t.trim_matches(['\r', '\n']).replace('\t', "    ").chars().take(6000).collect();
    let all: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).take(lines).collect();
    let set_in = all.iter().map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    all.iter().map(|l| l.get(set_in..).unwrap_or(l).trim_end()).collect::<Vec<_>>().join("\n")
}
/// How many files a card names.
const ROWS: usize = 4;

/// All of a card but the line at its foot.
pub fn face(ui: &mut Ui, i: &StashItem) {
    let (st, c) = (ui.st, ui.c);
    ui.p.bend = c.bend;
    let all = ui.p.area();
    let ground = Ground::of(st, i);
    if let Ground::Card = ground {
        ui.p.fill(all, CARD, c.card);
    }
    let mut a = rect(all.x + 16.0, all.y + 14.0, all.w - 32.0, all.h - 14.0 - LINE_H - 2.0);
    match i.look() {
        Look::Picture => {
            let Some(b) = st.icon(&card_picture(i)) else { return ui.p.icon(g::PICTURE, a, 26.0, c.faint) };
            let named = matches!(i.kind, StashKind::Files(_));
            if ground == Ground::Picture {
                ui.p.image(&b, all, CARD, 1.0);
                let (white, dark) = (Color::WHITE, |a: f32| Color::BLACK.alpha(a)); // typed
                let from = if named { 0.42 } else { 0.58 };
                ui.p.fill_gradient(all, CARD, &[(from, dark(0.0)), (0.84, dark(0.42)), (1.0, dark(0.62))], false);
                ui.p.stroke(all, CARD, 1.0, c.line);
                if named {
                    ui.p.text_fading(&title(i), rect(a.x, a.bottom() - 18.0, a.w, 20.0), Ui::style(13.0, 600, white, Align::Left), 20.0);
                }
                return;
            }
            if named {
                let t = a.cut_bottom(22.0);
                ui.p.text_fading(&title(i), t, Ui::style(13.0, 600, c.text, Align::Left), 20.0);
            }
            let k = (a.w / b.w as f32).min(a.h / b.h as f32).min(1.0);
            let r = a.center(b.w as f32 * k, b.h as f32 * k);
            ui.p.image(&b, r, 6.0f32.min(r.h / 4.0), 1.0);
        }
        Look::Color(k) => {
            ui.p.fill(all, CARD, k);
            // One that is like the panel would have no end.
            ui.p.stroke(all, CARD, 1.0, c.line);
            let Some(t) = i.text() else { return };
            ui.text(&t.trim().to_uppercase().replace("RGB", "rgb").replace("rgbA", "rgba"), a.cut_top(30.0), if t.trim().len() > 9 { 17.0 } else { 22.0 }, 600, ink_on(k));
            let of = |v: f32| (v * 255.0).round() as u8;
            let other = if t.trim().starts_with('#') { format!("rgb({}, {}, {})", of(k.r), of(k.g), of(k.b)) } else { format!("#{:02X}{:02X}{:02X}", of(k.r), of(k.g), of(k.b)) };
            ui.text(&other, a.cut_top(20.0), 12.0, 400, ink_on(k).alpha(0.7));
        }
        Look::Link(site, path) => {
            let t = a.cut_top(36.0);
            let t = rect(t.x, t.y, 36.0, 36.0);
            ui.p.fill(t, 10.0, c.track);
            ui.p.icon(g::GLOBE, t, 17.0, c.text);
            a.cut_top(12.0);
            let size = (17.0 * a.w / ui.p.measure(&site, 17.0, 600).max(1.0)).clamp(13.0, 17.0);
            ui.p.text_fading(&site, a.cut_top(24.0), Ui::style(size, 600, c.text, Align::Left), 24.0);
            a.cut_top(3.0);
            if !path.is_empty() {
                para(ui, &supple(&path.chars().take(200).collect::<String>()), a, 12.5, 400, c.dim);
            }
        }
        Look::Short(t) => {
            let from = match &i.kind {
                StashKind::Code { .. } => Some(about(i)),
                _ => None,
            };
            let t = if from.is_some() { super::bar::spaced(&t) } else { t };
            let size = (46.0 * a.w / ui.p.measure(&t, 46.0, 600).max(1.0)).clamp(20.0, 46.0);
            let m = a.center(a.w, 60.0);
            ui.text(&t, m, size, 600, c.text);
            if let Some(from) = from {
                ui.text(&from, rect(a.x, m.bottom() + 2.0, a.w, 18.0), 12.0, 400, c.dim);
            }
        }
        Look::Secret(t) => spell(ui, &t.lines().collect::<String>(), a, &[22.0, 18.0, 15.0, 13.0], false),
        Look::Code => {
            let Some(t) = i.text() else { return };
            let t = flush(t, 12);
            let long = !t.contains('\n');
            // Up to the edge of the card, which cuts them.
            let line = if long { 18.0 } else { 16.0 };
            let voice = Voice { size: if long { 13.0 } else { 12.0 }, weight: 400, line, align: Align::Left, mono: true };
            // Its lines go on behind the edge, only a single one is broken.
            let Ok(r) = ui.p.shared().rich(&t, voice, &[], if long { a.w } else { 4000.0 }) else { return };
            ui.p.clip(rect(a.x, a.y, if long { a.w } else { all.right() - a.x }, (a.h / line).floor() * line));
            ui.p.rich(&r, (a.x, a.y), &[c.text], None);
            ui.p.unclip();
        }
        Look::Text => {
            let Some(t) = i.text() else { return };
            let mut t = tight(t, 420);
            // An address with a password in it has no spaces to be broken at.
            if i.veil.is_some() && !t.contains(char::is_whitespace) {
                t = supple(&t);
                para(ui, &t, a, 15.0, 400, c.text);
                return;
            }
            // A few words may be large, many have to be read.
            let (size, weight) = match t.chars().count() {
                0..=22 => (22.0, 600),
                23..=56 => (18.0, 500),
                57..=120 => (15.0, 400),
                _ => (13.5, 400),
            };
            // One long word would be cut into pieces.
            let long = t.split_whitespace().map(|w| ui.p.measure(w, size, weight)).fold(0.0, f32::max);
            para(ui, &t, a, if long > a.w { (size * a.w / long).max(13.0) } else { size }, weight, c.text);
        }
        Look::Files => {
            let StashKind::Files(f) = &i.kind else { return };
            if let [one] = f.as_slice() {
                let t = a.cut_top(48.0);
                ui.picture(&IconRef::File(one.clone()), rect(t.x - 2.0, t.y, 48.0, 48.0));
                a.cut_top(12.0);
                let h = para(ui, base(one), rect(a.x, a.y, a.w, 58.0), 15.0, 600, c.text);
                a.cut_top(h + 3.0);
                if a.h >= 16.0 {
                    ui.p.text_fading(&about(i), a.cut_top(17.0), Ui::style(12.0, 400, c.dim, Align::Left), 16.0);
                }
                return;
            }
            let more = f.len() > ROWS;
            for f in f.iter().take(if more { ROWS - 1 } else { ROWS }) {
                let mut r = a.cut_top(36.0);
                ui.picture(&IconRef::File(f.clone()), r.cut_left(24.0).center(24.0, 24.0));
                r.cut_left(10.0);
                ui.p.text_fading(base(f), r, Ui::style(13.0, 500, c.text, Align::Left), 20.0);
            }
            if more {
                let n = plural((f.len() + 1 - ROWS) as u64, "more file", "more files");
                let mut r = a.cut_top(30.0);
                r.cut_left(34.0);
                ui.text(&n, r, 12.5, 400, c.dim);
            }
        }
    }
}

/// The line at the foot of a card: where it was copied, and how long ago.
pub fn caption(ui: &mut Ui, i: &StashItem) {
    let (st, c) = (ui.st, ui.c);
    let ground = Ground::of(st, i);
    let (ink, _) = ground.inks(&c);
    let a = ui.p.area();
    let mut r = rect(a.x + 16.0, a.y, a.w - 32.0, a.h - 6.0);
    if !st.picked.is_empty() {
        let m = r.cut_left(20.0).center(18.0, 18.0);
        check(ui, m, st.picked.contains(&i.id), ink);
        r.cut_left(8.0);
    }
    let when = ago(st, i.at);
    let w = ui.p.measure(&when, 11.5, 400) + 1.0;
    ui.right(&when, r.cut_right(w), 11.5, 400, ink);
    r.cut_right(8.0);
    if i.pinned {
        ui.p.icon(g::PIN, r.cut_right(14.0), 11.5, if ground == Ground::Card { c.accent } else { ink });
        r.cut_right(6.0);
    }
    let name = match &i.source {
        _ if i.veil.is_some() => {
            ui.p.icon(g::KEY, r.cut_left(15.0), 12.0, ink);
            r.cut_left(6.0);
            i.veil.as_ref().map(secret_name).unwrap_or_default().to_string()
        }
        Some(s) if !s.name.is_empty() => {
            if let Some(b) = (!s.program.is_empty()).then(|| st.icon(&s.program)).flatten() {
                ui.p.image_fit(&b, r.cut_left(15.0).center(15.0, 15.0), 1.0);
                r.cut_left(6.0);
            }
            s.name.clone()
        }
        // On its face there is more about these already.
        _ if matches!(i.look(), Look::Files | Look::Short(_)) => String::new(),
        _ => about(i),
    };
    ui.p.text_fading(&name, r, Ui::style(11.5, 400, ink, Align::Left), 16.0);
}
/// The mark of what is selected, or the place for it.
fn check(ui: &mut Ui, m: Rect, on: bool, ink: Color) {
    if on {
        ui.p.fill(m, m.h / 2.0, ui.c.accent);
        ui.p.icon(g::CHECK, m, 9.5, ui.c.on_accent);
    } else {
        ui.p.stroke(m, m.h / 2.0, 1.5, ink);
    }
}

/// How large a button at the foot of a card is.
const TOOL: f32 = 30.0;
/// In place of that line while the pointer is on the card: what can be done with it.
fn tool_list(st: &State, i: &StashItem) -> Vec<(char, &'static str, Act)> {
    let mut all = vec![(g::CHECK, tr("Select"), Act::StashCheck(i.id))];
    all.extend(eye(i));
    all.extend([
        (g::COPY, tr("Only copy"), Act::StashCopy(i.id)),
        if i.pinned { (g::UNPIN, tr("Unpin"), Act::StashPin(i.id)) } else { (g::PIN, tr("Keep"), Act::StashPin(i.id)) },
        if st.closer { (g::SMALLER, tr("Go back"), Act::StashCloser(i.id)) } else { (g::LARGER, tr("Look closer"), Act::StashCloser(i.id)) },
        (g::DELETE, tr("Delete"), Act::StashDelete(i.id)),
    ]);
    all
}
/// Looks behind the dots, if there are any.
fn eye(i: &StashItem) -> Option<(char, &'static str, Act)> {
    let v = i.veil.as_ref()?;
    Some(if v.lifted { (g::HIDE, tr("Hide"), Act::StashSee(i.id)) } else { (g::EYE, tr("Show"), Act::StashSee(i.id)) })
}
/// What a button says when the pointer rests on it.
fn tip(label: &str, act: &Act) -> String {
    if matches!(act, Act::StashSee(_)) {
        format!("{label} ({})", tr("Ctrl+E"))
    } else {
        label.into()
    }
}
/// Where they are on a card, of `all`. The first one stands apart: it is where the mark of a selected card is.
fn tool_place(n: usize, all: usize) -> Rect {
    let y = CARD_H - LINE_H - 1.0;
    match n {
        0 => rect(11.0, y, TOOL, TOOL),
        n => rect(CARD_W - 9.0 - (all - n) as f32 * (TOOL + 1.0), y, TOOL, TOOL),
    }
}
pub fn tools_mark(st: &State, i: &StashItem) -> u64 {
    let (ink, _) = Ground::of(st, i).inks(&st.pal);
    mark((i.pinned, i.veil.as_ref().map(|v| v.lifted), st.closer, st.picked.contains(&i.id), [ink.r, ink.g, ink.b].map(f32::to_bits), colours(st)))
}
pub fn tools(ui: &mut Ui, i: &StashItem) {
    let st = ui.st;
    let (ink, _) = Ground::of(st, i).inks(&ui.c);
    let all = tool_list(st, i);
    for (n, (glyph, ..)) in all.iter().enumerate() {
        let r = tool_place(n, all.len()).offset(0.0, LINE_H - CARD_H);
        if n == 0 {
            check(ui, r.center(18.0, 18.0), st.picked.contains(&i.id), ink);
        } else {
            ui.p.icon(*glyph, r, 13.5, ink);
        }
    }
}
/// The light behind the one that is pointed at.
pub fn tool_light(st: &State, i: &StashItem) -> Color {
    Ground::of(st, i).inks(&st.pal).1
}

/// The places of the row that can be used: every card, and then what is at the foot of the one the pointer is on.
pub fn spots(st: &State) -> Vec<Spot> {
    let all = st.clips.iter().enumerate().filter_map(|(n, id)| Some((n, st.stash.get(*id)?)));
    let selecting = !st.picked.is_empty();
    let mut out: Vec<Spot> = all
        .map(|(n, i)| {
            let mut s = Spot::new(place(n), &format!("{}, {}", title(i), ago(st, i.at)), None, Act::StashRow(i.id));
            s.role = if selecting { Role::Toggle(st.picked.contains(&i.id)) } else { Role::Radio(n == st.selected) };
            s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
            s.take = Some(i.id);
            s
        })
        .collect();
    if let Some(i) = tooled(st) {
        let at = place(st.selected);
        let tools = tool_list(st, i);
        let all = tools.len();
        out.extend(tools.into_iter().enumerate().map(|(n, (_, label, act))| {
            let says = tip(label, &act);
            let mut s = Spot::new(tool_place(n, all).offset(at.x, at.y), label, Some(soft(TOOL)), act);
            s.tip = Some(says);
            s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
            s
        }));
    }
    out
}
/// The card that shows its buttons.
pub fn tooled(st: &State) -> Option<&StashItem> {
    st.stash.get(*st.clips.get(st.selected)?).filter(|_| st.pointing && st.picked.is_empty())
}

// From close by.

/// How large the picture is, or what stands for it until it is there.
fn sheet_picture(st: &State, i: &StashItem) -> Option<std::rc::Rc<smooth_compose::Bitmap>> {
    let p = i.face().filter(|_| i.look() == Look::Picture)?;
    // The small one stands in until the large one is there.
    st.icon(&format!("{LARGE}{p}")).or_else(|| st.icon(&card_picture(i)))
}
/// What it takes of the room there is.
fn sheet_place(ui: &Ui, i: &StashItem, a: Rect) -> Rect {
    if let Some(b) = sheet_picture(ui.st, i) {
        let (w, h) = i.picture.map_or((b.w, b.h), |p| (p.w, p.h));
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        // A small one is not blown up much.
        let k = (a.w / w).min(a.h / h).min(2.0);
        return a.center((w * k).round().max(24.0), (h * k).round().max(24.0));
    }
    a
}
pub fn sheet_mark(st: &State, i: &StashItem) -> u64 {
    mark((i.id, sheet_picture(st, i).map_or(0, |b| std::rc::Rc::as_ptr(&b) as usize), face_mark(st, i)))
}
/// It fills the place it was given.
pub fn sheet(ui: &mut Ui, i: &StashItem) {
    let c = ui.c;
    ui.p.bend = c.bend;
    let a = ui.p.area();
    if i.look() == Look::Picture {
        return match sheet_picture(ui.st, i) {
            Some(b) => {
                let q = CARD.min(a.w.min(a.h) / 4.0);
                ui.p.image(&b, a, q, 1.0);
                ui.p.stroke(a, q, 1.0, c.line);
            }
            None => {
                ui.p.fill(a, CARD, c.card);
                ui.p.icon(g::PICTURE, a, 34.0, c.faint);
            }
        };
    }
    if let Look::Color(k) = i.look() {
        ui.p.fill(a, CARD, k);
        ui.p.stroke(a, CARD, 1.0, c.line);
        let Some(t) = i.text() else { return };
        return ui.center(t.trim(), a, 34.0, 600, ink_on(k));
    }
    ui.p.fill(a, CARD, c.card);
    let mut a = a.inset(24.0, 20.0);
    match (&i.kind, i.look()) {
        (_, Look::Secret(t)) => spell(ui, &t.lines().collect::<String>(), a, &[44.0, 34.0, 26.0, 20.0, 16.0], true),
        (StashKind::Text(_), Look::Code) => {
            let t = i.text().unwrap_or_default();
            let line = 20.0;
            let voice = Voice { size: 14.0, weight: 400, line, align: Align::Left, mono: true };
            let Ok(r) = ui.p.shared().rich(&flush(t, 60), voice, &[], a.w) else { return };
            ui.p.clip(rect(a.x, a.y, a.w, (a.h / line).floor() * line));
            ui.p.rich(&r, (a.x, a.y), &[c.text], None);
            ui.p.unclip();
        }
        (_, Look::Short(t)) => {
            let t = if matches!(i.kind, StashKind::Code { .. }) { super::bar::spaced(&t) } else { t };
            let size = (92.0 * a.w / ui.p.measure(&t, 92.0, 600).max(1.0)).min(92.0);
            ui.center(&t, a, size, 600, c.text);
        }
        (StashKind::Text(_), look) => {
            let t = i.text().unwrap_or_default();
            let t = if matches!(look, Look::Link(..)) { supple(t.trim()) } else { t.trim_matches(['\r', '\n']).replace('\t', "    ").chars().take(5000).collect() };
            let size = match t.chars().count() {
                0..=90 => 24.0,
                91..=400 => 18.0,
                _ => 15.0,
            };
            // Longer lines than this are hard to follow back to the next one.
            let w = a.w.min(size * 46.0);
            let h = ui.p.height(&t, size, 400, w);
            // What does not fill the sheet stands in the middle of it.
            if h < a.h {
                a = a.center(w, h + 1.0);
            } else {
                a = rect(a.cx() - w / 2.0, a.y, w, a.h);
            }
            para(ui, &t, a, size, 400, c.text);
        }
        (StashKind::Files(f), _) => {
            const STEP: f32 = 38.0;
            let rows = (a.h / STEP).floor() as usize;
            let cols = f.len().div_ceil(rows).clamp(1, (a.w / 230.0).floor().max(1.0) as usize);
            let most = rows * cols;
            let shown = if f.len() > most { most - 1 } else { f.len() };
            for (n, col) in a.columns(cols, 20.0).into_iter().enumerate() {
                let mut col = col;
                for (k, f) in f.iter().enumerate().skip(n * rows).take(rows).filter(|(k, _)| *k <= shown) {
                    let mut r = col.cut_top(STEP);
                    if k == shown {
                        r.cut_left(38.0);
                        ui.text(&plural((f.len() - shown) as u64, "more file", "more files"), r, 13.0, 400, c.dim);
                        break;
                    }
                    ui.picture(&IconRef::File(f.clone()), r.cut_left(26.0).center(26.0, 26.0));
                    r.cut_left(12.0);
                    ui.p.text_fading(base(f), r, Ui::style(14.0, 400, c.text, Align::Left), 24.0);
                }
            }
        }
        _ => {}
    }
}

/// What it is, and all that can be done with it.
fn beside(ui: &mut Ui, i: &StashItem, a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut a = a;
    let mut row = a.cut_bottom(36.0);
    let pin = if i.pinned { (g::UNPIN, tr("Unpin")) } else { (g::PIN, tr("Keep")) };
    let tools = [(g::DELETE, tr("Delete"), Act::StashDelete(i.id)), (pin.0, pin.1, Act::StashPin(i.id)), (g::COPY, tr("Only copy"), Act::StashCopy(i.id))];
    for (glyph, label, act) in tools.into_iter().chain(eye(i)) {
        let says = tip(label, &act);
        ui.icon_button(row.cut_right(36.0).center(34.0, 34.0), glyph, label, act).tip = Some(says);
    }
    row.cut_right(6.0);
    ui.button(row, None, tr("Paste"), Kind::Primary, Act::Paste(i.id));
    a.cut_bottom(10.0);
    let mut more = vec![];
    match &i.kind {
        StashKind::Image(p) => more.extend([(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), (g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))]),
        StashKind::Files(f) => more.extend(f.first().map(|f| (g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())))),
        StashKind::Text(_) => more.extend(i.link().map(|l| (g::GLOBE, tr("Open link"), Act::Url(l.into())))),
        StashKind::Code { .. } => {}
    }
    for (glyph, label, act) in more.into_iter().rev() {
        ui.button(a.cut_bottom(34.0), Some(glyph), label, Kind::Normal, act);
        a.cut_bottom(6.0);
    }
    if matches!(i.kind, StashKind::Image(_)) {
        let r = a.cut_bottom(34.0);
        // A part of its own, so that what it says fades into what it says next.
        ui.part("words", r, |ui| copy_words(ui, i.id, r));
    }

    a.cut_top(4.0);
    let name = match i.look() {
        _ if i.veil.is_some() => i.veil.as_ref().map(secret_name).unwrap_or_default().to_string(),
        Look::Text => tr("Text").to_string(),
        Look::Code => tr("Program code").to_string(),
        Look::Color(_) => tr("Colour").to_string(),
        Look::Link(site, _) => site,
        _ => title(i),
    };
    let h = para(ui, &name, rect(a.x, a.y, a.w, 48.0), TITLE, 600, c.text);
    a.cut_top(h + 6.0);
    let mut facts = vec![];
    if let Some(s) = i.source.as_ref().filter(|s| !s.name.is_empty()) {
        facts.push(tr("Copied in {}").replace("{}", &s.name));
    }
    let size = i.picture.filter(|p| p.bytes > 0).map(|p| bytes(p.bytes));
    facts.push([Some(about(i)).filter(|s| !s.is_empty()), size].into_iter().flatten().collect::<Vec<_>>().join(" · "));
    facts.push(ago(st, i.at));
    for f in facts.into_iter().filter(|f| !f.is_empty()) {
        ui.p.text_fading(&f, a.cut_top(20.0), Ui::style(12.5, 400, c.dim, Align::Left), 20.0);
    }
}

/// The way to the words of a picture, and what came of it.
fn copy_words(ui: &mut Ui, id: u64, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(reading) = st.reading.as_ref().filter(|x| x.id == id) else {
        ui.button(r, Some(g::TEXT), tr("Copy the text"), Kind::Normal, Act::StashRead(id));
        return;
    };
    let Some(why) = &reading.why else {
        ui.p.fill(r, (r.h / 2.0).min(CARD), c.track);
        return ui.center(tr("Reading the picture…"), r, 13.0, 600, c.dim);
    };
    let (title, more) = why.says();
    match why {
        // What Windows answered is not for this narrow place.
        NoWords::None | NoWords::Unreadable(_) => ui.center(title, r, 12.5, 400, c.dim),
        // The way to what is missing.
        NoWords::NoLanguage => {
            ui.center(title, rect(r.x, r.y, r.w, 18.0), 12.0, 600, c.dim);
            ui.center(&more, rect(r.x, r.y + 17.0, r.w, 17.0), 11.5, 400, c.accent);
            ui.spot(r, &format!("{title}. {more}"), CARD, Act::Url("ms-settings:regionlanguage".into()));
        }
    }
}

fn base(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path)
}
/// What a copied thing is called.
pub fn title(i: &StashItem) -> String {
    match &i.kind {
        StashKind::Text(_) => match i.text().filter(|_| i.link().is_some() && !matches!(i.look(), Look::Secret(_))).map(str::trim) {
            Some(l) => l.split_once("://").map_or(l, |x| x.1).trim_start_matches("www.").trim_end_matches('/').to_string(),
            None => i.line(),
        },
        StashKind::Files(f) => {
            let first = f.first().map(|f| base(f)).unwrap_or_default();
            if f.len() > 1 {
                format!("{first} +{}", f.len() - 1)
            } else {
                first.to_string()
            }
        }
        StashKind::Image(_) if i.shot() => tr("Screenshot").into(),
        StashKind::Image(_) => tr("Picture").into(),
        StashKind::Code { code, .. } => super::bar::spaced(code),
    }
}
/// A few words more.
pub fn about(i: &StashItem) -> String {
    match &i.kind {
        StashKind::Image(_) => i.picture.map_or(String::new(), |p| format!("{} × {}", p.w, p.h)),
        StashKind::Code { from, .. } => tr("Code from {}").replace("{}", from),
        // Not even how long it is.
        StashKind::Text(_) if i.veil.is_some() => String::new(),
        StashKind::Text(t) => match t.chars().filter(|c| !c.is_whitespace()).count() {
            n if n > 60 && i.link().is_none() => plural(n as u64, "character", "characters"),
            _ => String::new(),
        },
        StashKind::Files(f) => f.first().and_then(|f| f.rsplit_once(['\\', '/'])).map(|(dir, _)| base(dir).to_string()).unwrap_or_default(),
    }
}
/// The small picture of it: itself, its icon, its colour, or a sign.
pub fn tile(ui: &Ui, i: &StashItem, r: Rect, radius: f32) {
    let c = ui.c;
    if !ui.p.sees(r) {
        return;
    }
    let sign = match &i.kind {
        _ if i.face().is_some() => match i.face().and_then(|p| ui.st.icon(&format!("preview:{p}"))) {
            Some(b) => {
                ui.p.image(&b, r, radius, 1.0);
                return ui.p.stroke(r, radius, 1.0, c.line);
            }
            None => g::PICTURE,
        },
        StashKind::Text(_) if i.veil.is_some() => g::KEY,
        StashKind::Text(_) if i.link().is_some() => g::LINK,
        StashKind::Text(_) => match i.color() {
            Some(col) => {
                ui.p.fill(r, radius, col);
                return ui.p.stroke(r, radius, 1.0, c.line);
            }
            None => g::TEXT,
        },
        StashKind::Code { .. } => g::KEY,
        StashKind::Files(f) => {
            let s = (r.h * 0.74).min(34.0);
            return ui.picture(&IconRef::File(f.first().cloned().unwrap_or_default()), r.center(s, s));
        }
        StashKind::Image(_) => g::PICTURE,
    };
    ui.p.fill(r, radius, c.track);
    ui.p.icon(sign, r, (r.h * 0.4).min(22.0), c.dim);
}

const SHOT_W: f32 = 380.0;
const SHOT_PAD: f32 = 10.0;
const SHOT_FOOT: f32 = 40.0;

fn shot_item(st: &State) -> Option<&StashItem> {
    st.stash.get(st.shot?.id)
}
pub fn shot_size(st: &State) -> (f32, f32) {
    let shape = shot_item(st).and_then(|i| i.picture).map_or(0.6, |p| p.h as f32 / p.w.max(1) as f32);
    (SHOT_W, SHOT_PAD + ((SHOT_W - 2.0 * SHOT_PAD) * shape).clamp(96.0, 250.0).round() + 8.0 + SHOT_FOOT + SHOT_PAD)
}
/// The screenshot preview, ready to drag away, draw on, keep or delete.
pub fn shot(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(i) = shot_item(st) else { return };
    let Some(p) = i.face() else { return };
    let mut a = ui.p.area().inset(SHOT_PAD, SHOT_PAD);
    let mut foot = a.cut_bottom(SHOT_FOOT);
    a.cut_bottom(8.0);
    let round = inner(PANEL, SHOT_PAD);
    ui.p.fill(a, round, c.well);
    if let Some(b) = st.icon(&format!("{BIG}{p}")) {
        let (w, h) = (b.w as f32, b.h as f32);
        let k = (a.w / w).min(a.h / h).min(2.0);
        let r = a.center(w * k, h * k);
        ui.p.image(&b, r, if r.h > a.h - 2.0 && r.w > a.w - 2.0 { round } else { 6.0 }, 1.0);
    }
    let s = ui.spot(a, &format!("{}: {}", tr("Screenshot"), tr("Draw on it")), round, Act::Edit(p.into()));
    s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
    s.take = Some(i.id);
    // Light over it would only dull the picture.
    s.glow = None;
    let keep = if i.pinned { (g::UNPIN, tr("Unpin")) } else { (g::PIN, tr("Keep")) };
    for (glyph, label, act) in [
        (g::DELETE, tr("Delete"), Act::StashDelete(i.id)),
        (keep.0, keep.1, Act::StashPin(i.id)),
        (g::FOLDER, tr("Show in folder"), Act::Reveal(p.into())),
        (g::EDIT, tr("Draw on it"), Act::Edit(p.into())),
    ] {
        ui.icon_button(foot.cut_right(36.0).center(34.0, 34.0), glyph, label, act);
    }
    foot.cut_left(8.0);
    foot.cut_right(4.0);
    ui.text(tr("Drag it anywhere"), rect(foot.x, foot.y + 3.0, foot.w, 19.0), 13.0, 600, c.text);
    ui.text(&about(i), rect(foot.x, foot.y + 21.0, foot.w, 16.0), 11.5, 400, c.dim);
}
