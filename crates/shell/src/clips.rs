//! What was copied: keeping it, choosing from it, putting it where the user was writing, and offering
//! a screenshot beside the clock.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::cards::{self, Row, Swipe};
use crate::fold::Gone;
use crate::icons::{BIG, CARD_PICTURE, LARGE};
use crate::input::Grab;
use crate::jobs::{self, Copied};
use crate::overlay::Slot;
use crate::pictures;
use crate::state::*;
use crate::surface::{Cx, Place};
use crate::take::{self, Load};
use crate::ui::Ui;
use crate::views::{clips, topic};
use crate::win;
use smooth_compose::Bitmap;
use smooth_core::config::{Edge, Island};
use smooth_core::edit::TextBox;
use smooth_core::i18n::{plural, tr};
use smooth_core::rect;
use smooth_core::secret;
use smooth_core::stash::{is_far, is_shot, Picture, Sort, Source, StashKind};
use smooth_core::tips::Tip;
use smooth_platform::image::Pixels;
use smooth_platform::ocr::Failed;
use smooth_platform::{apps, clipboard, keys, util, wins};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// On its way to where the user was writing.
pub struct Pasting {
    what: Option<Burden>,
    /// Until it is in the clipboard.
    copying: Option<clipboard::Writing>,
    to: isize,
    since: Instant,
    /// Since when that window has the keyboard.
    there: Option<Instant>,
}
enum Burden {
    /// With `true` nobody else is to keep it.
    Clip(StashKind, bool),
    Emoji(String),
}
impl Pasting {
    fn new(what: Burden, to: isize) -> Pasting {
        Pasting { what: Some(what), copying: None, to, since: Instant::now(), there: None }
    }
    pub fn emoji(sign: String, to: isize) -> Pasting {
        Pasting::new(Burden::Emoji(sign), to)
    }
}
/// On the pointer, on its way into another program.
pub struct Taking {
    id: u64,
    /// What hangs on the pointer, and how large.
    look: Rc<Bitmap>,
    pub size: (f32, f32),
    /// The picture itself, if it is one.
    face: Option<Rc<Bitmap>>,
    pub at: (i32, i32),
    when: Instant,
    /// How fast it goes to the right, in pixels a second, and how far it leans for that.
    speed: f32,
    lean: f32,
}
impl Taking {
    pub fn new(id: u64, look: Rc<Bitmap>, size: (f32, f32), at: (i32, i32)) -> Taking {
        Taking { id, look, size, face: None, at, when: Instant::now(), speed: 0.0, lean: 0.0 }
    }
}
/// A picture that is about to fly into the bar, and from where.
pub struct Flight {
    pub picture: Rc<Bitmap>,
    pub at: (i32, i32),
    pub width: f32,
    /// It has not been seen yet.
    pub fresh: bool,
}
/// How long a screenshot stays after somebody looked at it, and after a drag that came to nothing.
pub const LINGER: Duration = Duration::from_millis(2500);
const AGAIN: Duration = Duration::from_secs(5);
/// The Snipping Tool tells about its screenshot too.
const SNIPPING: &str = "Microsoft.ScreenSketch_";
/// How long what was deleted can be brought back.
pub const UNDO: Duration = Duration::from_secs(6);
/// How many pictures stay in memory while the row is open, beside those of the cards that are near: as large as a card, and as
/// large as one is shown from close by.
const SPARE: (usize, usize) = (16, 3);
/// How far above or below the row a card has to be taken to come out of it.
const LIFTS: f32 = 26.0;

/// To which card a key goes from the one at `at`, of `n`, if it is one that does.
pub fn along(k: VIRTUAL_KEY, ctrl: bool, at: usize, n: usize, page: usize) -> Option<usize> {
    let last = n.saturating_sub(1);
    Some(match k {
        VK_LEFT if !ctrl => at.saturating_sub(1),
        VK_RIGHT if !ctrl => (at + 1).min(last),
        VK_PRIOR => at.saturating_sub(page),
        VK_NEXT => (at + page).min(last),
        VK_HOME => 0,
        VK_END => last,
        _ => return None,
    })
}

impl App {
    /// Something was copied somewhere.
    pub fn copied(&mut self, c: Copied) {
        // A code that was just offered is already there.
        if let (StashKind::Text(t), Some(code)) = (&c.kind, &self.st.code) {
            if *t == code.digits {
                return;
            }
        }
        if !self.st.cfg.feeds.clipboard {
            return;
        }
        let shot = c.picture.is_some_and(|p| p.shot);
        // Its editor copies after every stroke. Only the last version is worth keeping.
        let front = wins::foreground();
        let editing = shot && self.st.wins.iter().any(|w| w.hwnd == front && is_shot(&w.exe, None));
        if let Some(old) = self.sketch.take().filter(|_| editing) {
            if self.st.stash.items.first().is_some_and(|i| i.id == old && !i.pinned && i.kind != c.kind) {
                let gone = self.st.stash.remove(old);
                self.forget_pictures(gone);
            }
        }
        // Who has not gone anywhere yet stays with what is newest.
        let begins = self.panel() == Some(&What::Clips) && self.st.selected == 0 && !self.st.pointing && !self.st.closer && self.st.picked.is_empty();
        self.st.settled = true;
        self.keep_as(c.kind, c.picture, c.source);
        if begins {
            self.st.selected = 0;
        }
        for s in &self.screens {
            s.land(Island::Clips, self.motion);
        }
        let Some(id) = self.st.stash.items.first().map(|i| i.id) else { return };
        if editing {
            self.sketch = Some(id);
        } else if let Some(p) = c.small.filter(|_| shot) {
            self.offer(id, p);
        }
    }
    pub fn keep(&mut self, k: StashKind) {
        self.keep_as(k, None, None);
    }
    fn keep_as(&mut self, k: StashKind, p: Option<Picture>, from: Option<Source>) {
        let gone = self.st.stash.push_from(k, util::now(), p, from);
        self.forget_pictures(gone);
    }
    /// The list has changed, and these pictures are no longer in it.
    pub fn forget_pictures(&mut self, gone: Vec<String>) {
        let ours = pictures::ours();
        for p in gone {
            if ours.has(&p) {
                let mut icons = self.st.icons.borrow_mut();
                for k in ["preview:", BIG, CARD_PICTURE, LARGE] {
                    icons.remove(&format!("{k}{p}"));
                }
                ours.forget(std::path::Path::new(&p));
            }
        }
        if self.st.shot.is_some_and(|s| self.st.stash.get(s.id).is_none()) {
            self.drop_shot();
        }
        if self.panel() == Some(&What::Clips) {
            self.list_clips();
        }
        self.unsaved.stash = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
        self.plan_secrets();
    }

    // Passwords.

    /// Show what is behind the dots, until the list closes.
    pub fn see_clip(&mut self, id: u64) {
        if self.st.stash.lift(id) {
            self.st.settled = true;
            self.dirty |= topic::LISTS | topic::VIEW;
        }
    }
    pub fn say_secret(&mut self, id: u64, yes: bool) {
        self.st.stash.say(id, yes);
        self.st.settled = true;
        self.forget_pictures(vec![]);
    }
    /// How many seconds copied passwords stay, if they do not stay for good.
    fn secrets_stay(&self) -> Option<i64> {
        self.st.cfg.feeds.forget.after().filter(|_| self.st.cfg.feeds.mask)
    }
    /// Look again when the next one has been here for long enough. Without one there is nothing to wait for.
    fn plan_secrets(&mut self) {
        self.cancel(Tick::Secrets);
        if let Some((age, at)) = self.secrets_stay().zip(self.st.stash.oldest_secret()) {
            // A clock that was set back is no reason to wait for longer than that.
            let left = at.saturating_add(age).saturating_sub(util::now()).clamp(0, age);
            self.after(Tick::Secrets, left as u64 * 1000);
        }
    }
    pub fn forget_secrets(&mut self) {
        if self.secrets_stay().is_some_and(|age| self.st.stash.forget_secrets(age, util::now())) {
            self.st.settled = true;
            self.forget_pictures(vec![]);
        }
        self.plan_secrets();
    }
    /// Large pictures come in one by one while somebody goes through the row. Once it is shut none of them stays.
    pub fn thin_out(&mut self) {
        {
            let near = self.st.row.ids.borrow();
            let open = self.panel() == Some(&What::Clips);
            let faces: Vec<&str> = near.iter().filter_map(|id| self.st.stash.get(*id)?.face()).collect();
            let on = self.st.clips.get(self.st.selected).and_then(|id| self.st.stash.get(*id)?.face());
            let mut icons = self.st.icons.borrow_mut();
            let many = |icons: &std::collections::HashMap<String, Option<Rc<Bitmap>>>, k: &str| icons.keys().filter(|x| x.starts_with(k)).count();
            if !open || many(&icons, CARD_PICTURE) > SPARE.0 {
                icons.retain(|k, _| k.strip_prefix(CARD_PICTURE).is_none_or(|p| open && faces.contains(&p)));
            }
            if !open || many(&icons, LARGE) > SPARE.1 {
                icons.retain(|k, _| k.strip_prefix(LARGE).is_none_or(|p| open && on == Some(p)));
            }
        }
        let shot = self.st.shot.and_then(|s| Some(format!("{BIG}{}", self.st.stash.get(s.id)?.face()?)));
        let open = self.panel() == Some(&What::Shot);
        let mut icons = self.st.icons.borrow_mut();
        if !open && icons.keys().any(|k| k.starts_with(BIG)) {
            icons.retain(|k, _| !k.starts_with(BIG) || shot.as_ref() == Some(k));
        }
    }

    // The list.

    /// Look up what the list shows, and stay with what was selected.
    pub fn list_clips(&mut self) {
        self.st.relist();
        self.dirty |= topic::LISTS;
    }
    pub fn open_clips(&mut self) {
        self.st.drafts.insert(Field::Clips, TextBox::default());
        // What could not be read last time is worth another try.
        self.st.reading = self.st.reading.take().filter(|r| r.why.is_none());
        self.st.now = util::local_now();
        (self.st.picked, self.st.anchor, self.st.pointing, self.st.settled) = (vec![], None, false, false);
        self.st.steering = false;
        self.st.stash.cover();
        self.sort_clips(Sort::All);
        self.set_field(Some(Field::Clips));
    }
    pub fn sort_clips(&mut self, s: Sort) {
        self.st.sort = s;
        self.st.settled = false;
        self.first_clip();
    }
    /// Another list: begin at its top.
    pub fn first_clip(&mut self) {
        if self.st.emoji.on {
            return self.first_emoji();
        }
        self.st.clips.clear();
        self.list_clips();
        (self.st.selected, self.st.closer, self.st.pointing) = (0, false, false);
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    /// The pointer has moved: what it is on is selected.
    pub fn point_clip(&mut self) {
        // What is shown closer stays, or it would be gone on the way to its buttons.
        if self.panel() != Some(&What::Clips) || self.shown.menu.is_some() || clips::closer(&self.st).is_some() {
            return;
        }
        let Some((h, slot, Some(place @ Place::Body(_)))) = self.hover else { return };
        let Some(act) = self.screens.iter().find(|s| s.input == h).and_then(|s| s.spot(slot, place)).map(|(s, _)| s.act.clone()) else { return };
        if self.st.emoji.on {
            return self.point_emoji(&act);
        }
        let (Act::StashRow(id) | Act::StashCheck(id)) = act else { return };
        if let Some(i) = self.st.clips.iter().position(|c| *c == id).filter(|i| *i != self.st.selected || !self.st.pointing) {
            (self.st.selected, self.st.pointing) = (i, true);
            self.dirty |= topic::VIEW;
        }
    }
    /// The keyboard in the row; `false` when the key means nothing there.
    pub fn clips_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> bool {
        if self.panel() != Some(&What::Clips) || self.focus.is_some() || self.shown.menu.is_some() {
            return false;
        }
        if self.st.emoji.on {
            return self.emoji_key(k, ctrl);
        }
        if k == VK_TAB && ctrl {
            self.emoji_place(true);
            return true;
        }
        let (n, at) = (self.st.clips.len(), self.st.selected);
        let on = self.st.clips.get(at).copied();
        let shift = win::held(VK_SHIFT);
        let selecting = !self.st.picked.is_empty();
        if k == VK_E && ctrl {
            on.into_iter().for_each(|id| self.see_clip(id));
            return true;
        }
        // The search keeps the keys that do something to its text.
        let text = self.st.drafts.get(&Field::Clips);
        let marked = text.is_some_and(|t| !t.selected().is_empty());
        let empty = text.is_none_or(|t| t.text.is_empty());
        let at_end = text.is_none_or(|t| t.caret == t.len());
        // The side of the row on which one is shown closer.
        let (open, shut) = if self.st.cfg.bar.edge == Edge::Bottom { (VK_UP, VK_DOWN) } else { (VK_DOWN, VK_UP) };
        let closer = self.st.closer;
        let to = match along(k, ctrl, at, n, self.page_of_cards()) {
            Some(to) => to,
            None => {
                match (k, on) {
                    (VK_TAB, _) => self.next_sort(!shift),
                    (VK_A, _) if ctrl && empty => self.pick_all(),
                    (VK_Z, _) if ctrl && !self.st.deleted.is_empty() => self.undo_delete(),
                    (VK_SPACE, Some(id)) if ctrl => self.pick_clip(id),
                    (VK_SPACE, Some(id)) if empty || self.st.steering => self.look_closer(id),
                    (VK_UP | VK_DOWN, None) => {}
                    (k, Some(id)) if k == open && !closer || k == shut && closer => self.look_closer(id),
                    (VK_UP | VK_DOWN, _) => {}
                    (VK_RETURN, _) if selecting && ctrl => self.copy_picked(),
                    (VK_RETURN, _) if selecting => self.paste_picked(),
                    (VK_C, _) if ctrl && selecting && !marked => self.copy_picked(),
                    (VK_P, _) if ctrl && selecting => self.pin_picked(),
                    (VK_DELETE, _) if selecting && !marked => {
                        let ids = self.st.picked.clone();
                        self.delete(&ids);
                    }
                    (_, Some(id)) => {
                        let act = match k {
                            VK_RETURN if ctrl => Act::StashCopy(id),
                            VK_RETURN => Act::Paste(id),
                            VK_P if ctrl => Act::StashPin(id),
                            VK_C if ctrl && !marked => Act::StashCopy(id),
                            // It belongs to the text of the search as long as it can do something there.
                            VK_DELETE if !marked && at_end => Act::StashDelete(id),
                            VK_APPS | VK_F10 if k == VK_APPS || shift => Act::Open(What::Menu(Menu::Stash(id))),
                            _ => return false,
                        };
                        let here = self.at_card().unwrap_or_else(|| self.keyboard());
                        self.act(act, here);
                    }
                    _ => return false,
                }
                return true;
            }
        };
        if shift && !self.st.clips.is_empty() {
            self.st.anchor = self.st.anchor.filter(|_| selecting).or(on);
            if let Some(&id) = self.st.clips.get(to) {
                self.pick_range(id);
            }
        }
        (self.st.selected, self.st.pointing, self.st.steering) = (to, false, true);
        self.reveal = true;
        self.dirty |= topic::VIEW;
        true
    }
    /// How many cards can be seen at once.
    fn page_of_cards(&self) -> usize {
        let wide = self.front().and_then(|(n, slot)| Some(self.screens[n].surface(slot)?.page.cards()?.area().w));
        wide.map_or(1, |w| (w / clips::PITCH) as usize).max(1)
    }
    /// The chosen card, as the place from which something opens.
    fn at_card(&self) -> Option<At> {
        let (n, slot) = self.front()?;
        let (_, r) = self.screens[n].spot(slot, Place::Body(self.st.selected))?;
        Some(At { monitor: self.screens[n].m.id, slot, from: r, x: r.cx(), y: r.cy() })
    }
    /// The filter beside the one that is on.
    fn next_sort(&mut self, on: bool) {
        let all: Vec<Sort> = clips::sorts(&self.st).collect();
        let i = all.iter().position(|s| *s == self.st.sort).unwrap_or(0);
        self.sort_clips(all[(i + if on { 1 } else { all.len() - 1 }) % all.len()]);
    }
    /// See one from close by, or no longer.
    pub fn look_closer(&mut self, id: u64) {
        let same = self.st.clips.get(self.st.selected) == Some(&id);
        if let Some(i) = self.st.clips.iter().position(|c| *c == id) {
            self.st.selected = i;
        }
        self.st.closer = !(self.st.closer && same);
        if self.st.closer {
            self.st.picked.clear();
        }
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    /// `false`: there was nothing to look away from.
    pub fn look_away(&mut self) -> bool {
        let was = self.panel() == Some(&What::Clips) && self.shown.menu.is_none() && clips::closer(&self.st).is_some();
        if was {
            self.st.closer = false;
            self.dirty |= topic::VIEW;
        }
        was
    }

    // The row under a hand.

    fn row<R>(&mut self, n: usize, slot: Slot, f: impl FnOnce(&Cx, &mut Row, &mut Gone) -> R) -> Option<R> {
        self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.row(|r, gone| f(cx, r, gone)))?
    }
    pub fn has_row(&self, n: usize, slot: Slot) -> bool {
        self.screens[n].surface(slot).is_some_and(|s| s.page.cards().is_some())
    }
    pub fn on_row(&self, n: usize, slot: Slot, x: f32, y: f32) -> bool {
        self.screens[n].surface(slot).is_some_and(|s| s.page.cards().is_some_and(|r| r.area().contains(x - s.rect.x, y - s.rect.y)))
    }
    /// `true`: it was on its way.
    pub fn stop_row(&mut self, n: usize, slot: Slot) -> bool {
        self.row(n, slot, |cx, r, _| r.moves() && r.hold(cx).is_ok()).unwrap_or(false)
    }
    /// Whether a hand can move it, or all of it is in sight.
    pub fn row_gives(&mut self, n: usize, slot: Slot) -> bool {
        self.row(n, slot, |_, r, _| r.limit() > 0.0).unwrap_or(false)
    }
    /// It hangs on the pointer from now on, which was put on it at `from`.
    pub fn take_row(&mut self, n: usize, slot: Slot, from: f32, id: Option<u64>, x: f32) {
        let Some(Ok(at)) = self.row(n, slot, |cx, r, _| r.hold(cx)) else { return };
        self.grab = Grab::Row(Swipe::new(from, at), slot, id);
        self.pull_row(n, x);
    }
    fn pull_row(&mut self, n: usize, x: f32) {
        let Grab::Row(swipe, slot, _) = &mut self.grab else { return };
        let (to, slot) = (swipe.to(x), *slot);
        self.row(n, slot, |cx, r, gone| r.pull(cx, to, gone));
        self.row_moved();
    }
    pub fn drag_row(&mut self, n: usize, x: f32, y: f32) {
        let Grab::Row(_, slot, id) = &self.grab else { return };
        let (slot, id, scale) = (*slot, *id, self.screens[n].scale);
        // Far enough from the row it is about the card, and that goes along with the pointer.
        let away = self.screens[n].surface(slot).and_then(|s| Some(s.page.cards()?.area().offset(s.rect.x, s.rect.y))).is_some_and(|a| y < a.y - LIFTS || y > a.bottom() + LIFTS);
        if let Some(id) = id.filter(|_| away) {
            self.grab = Grab::None;
            self.throw_row(n, slot, 0.0);
            self.point(n, None);
            return self.take_out(id, scale);
        }
        self.pull_row(n, x);
    }
    pub fn throw_row(&mut self, n: usize, slot: Slot, speed: f32) {
        self.row(n, slot, |cx, r, gone| r.throw(cx, speed, gone));
        self.row_moved();
    }
    /// `by`: how many steps of the wheel to the right.
    pub fn wheel_row(&mut self, n: usize, slot: Slot, place: Option<Place>, by: f32, at: (f32, f32)) -> bool {
        // Above what is shown closer it goes from one to the next.
        if clips::closer(&self.st).is_some() && !matches!(place, Some(Place::Body(_))) {
            let to = self.st.selected as f32 + if by.abs() >= 1.0 { by.signum() } else { 0.0 };
            self.st.selected = to.clamp(0.0, self.st.clips.len().saturating_sub(1) as f32) as usize;
            self.reveal = true;
            self.dirty |= topic::VIEW;
            return true;
        }
        self.row(n, slot, |cx, r, gone| r.wheel(cx, by * clips::PITCH, gone));
        self.row_moved();
        self.hover = None;
        self.point(n, Some(at));
        self.point_clip();
        true
    }
    /// Pictures may be wanted by the cards that came into sight, and some cards may have to wait.
    pub fn row_moved(&mut self) {
        if self.panel() != Some(&What::Clips) {
            return;
        }
        if !self.st.wanted.borrow().is_empty() {
            self.dirty |= topic::ICONS;
        }
        if cards::behind(&self.st) {
            self.after(Tick::Cards, 4);
        }
    }
    /// The next few of them.
    pub fn catch_up(&mut self) {
        if self.panel() != Some(&What::Clips) {
            return;
        }
        if let Some((n, slot)) = self.shown.panel.as_ref().and_then(|p| self.screens.iter().position(|s| s.m.id == p.monitor)).map(|n| (n, Slot::Pop)) {
            self.row(n, slot, |cx, r, gone| r.catch_up(cx, gone));
            self.row_moved();
        }
    }

    // Selecting several, and deleting.

    pub fn click_clip(&mut self, id: u64) {
        if win::held(VK_CONTROL) {
            self.pick_clip(id);
        } else if win::held(VK_SHIFT) {
            self.pick_range(id);
        } else if !self.st.picked.is_empty() {
            self.pick_clip(id);
        } else if self.st.closer && self.st.clips.get(self.st.selected) != Some(&id) {
            self.look_closer(id);
            self.st.closer = true;
        } else {
            self.paste(id);
        }
    }
    pub fn pick_clip(&mut self, id: u64) {
        self.st.toggle_pick(id);
        self.picked_changed();
    }
    fn pick_range(&mut self, id: u64) {
        self.st.pick_to(id);
        self.picked_changed();
    }
    pub fn pick_all(&mut self) {
        self.st.picked = self.st.clips.clone();
        self.st.anchor = self.st.picked.first().copied();
        self.picked_changed();
    }
    pub fn unpick(&mut self) {
        self.st.picked.clear();
        self.st.anchor = None;
        self.picked_changed();
    }
    fn picked_changed(&mut self) {
        self.st.settled = true;
        self.st.closer &= self.st.picked.is_empty();
        self.dirty |= topic::LISTS | topic::VIEW;
        let n = self.st.picked.len() as u64;
        if n > 1 {
            self.tip_known(Tip::Several);
        }
        if n > 0 {
            crate::uia::announce(self, &plural(n, "selected item", "selected items"));
        }
    }
    /// The selected ones, in the order in which they are shown.
    fn picked_in_order(&self) -> Vec<u64> {
        self.st.clips.iter().copied().filter(|c| self.st.picked.contains(c)).collect()
    }
    pub fn paste_picked(&mut self) {
        let ids = self.picked_in_order();
        if let Some(t) = self.st.stash.joined(&ids) {
            self.paste_kind(StashKind::Text(t), self.st.stash.private(&ids));
        }
    }
    pub fn copy_picked(&mut self) {
        let ids = self.picked_in_order();
        if let Some(t) = self.st.stash.joined(&ids) {
            self.copy_kind(StashKind::Text(t), self.st.stash.private(&ids));
        }
    }
    /// Keep them all, or none of them if all are kept already.
    pub fn pin_picked(&mut self) {
        let picked = self.st.picked.clone();
        let all = picked.iter().all(|id| self.st.stash.get(*id).is_some_and(|i| i.pinned));
        self.st.stash.items.iter_mut().filter(|i| picked.contains(&i.id)).for_each(|i| i.pinned = !all);
        self.st.settled = true;
        self.forget_pictures(vec![]);
    }
    /// Gone from the list at once, and for good after a moment.
    pub fn delete(&mut self, ids: &[u64]) {
        if !self.st.take_clips(ids) {
            return;
        }
        self.later(Tick::Forget, UNDO.as_millis() as u64);
        // Lists it anew, takes a screenshot on offer away, and writes the list down without them.
        self.forget_pictures(vec![]);
        let n = self.st.deleted.iter().map(|d| d.len() as u64).sum();
        crate::uia::announce(self, &plural(n, "item deleted", "items deleted"));
    }
    /// All but what is kept.
    pub fn clear_clips(&mut self) {
        let ids: Vec<u64> = self.st.stash.items.iter().filter(|i| !i.pinned).map(|i| i.id).collect();
        self.delete(&ids);
    }
    pub fn undo_delete(&mut self) {
        if self.st.deleted.is_empty() {
            return;
        }
        self.cancel(Tick::Forget);
        self.st.bring_back();
        self.forget_pictures(vec![]);
    }
    /// The moment to bring it back has passed.
    pub fn forget_deleted(&mut self) {
        self.cancel(Tick::Forget);
        let gone = self.st.stash.empty_trash();
        if std::mem::take(&mut self.st.deleted).is_empty() && gone.is_empty() {
            return;
        }
        self.st.settled = true;
        self.forget_pictures(gone);
    }

    // Using it.

    /// Put it on the clipboard, if it is still there.
    fn put(&mut self, k: &StashKind, private: bool) -> Option<clipboard::Writing> {
        let clip = match k {
            StashKind::Code { code, .. } => return Some(clipboard::write_secret(self.link_host(), code)),
            StashKind::Text(t) if private => return Some(clipboard::write_secret(self.link_host(), t)),
            StashKind::Text(t) => Some(clipboard::Clip::Text(t.clone())),
            StashKind::Files(f) => Some(f.iter().filter(|f| is_far(f) || std::path::Path::new(f).exists()).cloned().collect::<Vec<_>>()).filter(|f| !f.is_empty()).map(clipboard::Clip::Files),
            StashKind::Image(p) => pictures::ours().read(p).ok().map(clipboard::Clip::Png),
        };
        match clip {
            Some(c) => Some(clipboard::write(self.link_host(), c)),
            None => {
                self.say(tr("It is no longer there"), tr("The file was moved or deleted"));
                None
            }
        }
    }
    pub fn copy_item(&mut self, id: u64) {
        let Some((k, private)) = self.st.stash.get(id).map(|i| (i.kind.clone(), i.private())) else { return };
        self.copy_kind(k, private);
    }
    /// It is the newest now. Several in one are no less private than each of them was.
    fn keep_used(&mut self, k: StashKind, private: bool) {
        self.keep(k);
        if let Some(id) = self.st.stash.items.first().filter(|i| private && !i.private()).map(|i| i.id) {
            self.say_secret(id, true);
        }
    }
    pub fn copy_kind(&mut self, k: StashKind, private: bool) {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off || self.put(&k, private).is_some_and(|w| w.soon()) {
            self.keep_used(k, private);
            self.close(true);
            self.say(tr("Copied"), "");
        }
    }
    /// Read the words in a picture, because somebody asked for them.
    pub fn read_item(&mut self, id: u64) {
        let Some(StashKind::Image(p)) = self.st.stash.get(id).map(|i| &i.kind) else { return };
        if self.st.reading.as_ref().is_some_and(|r| r.id == id && r.why.is_none()) {
            return;
        }
        jobs::read_picture(&self.link, id, p.clone());
        self.st.reading = Some(Reading { id, why: None });
        self.dirty |= topic::VIEW;
    }
    pub fn picture_read(&mut self, id: u64, found: Result<String, Failed>) {
        if self.st.reading.as_ref().is_some_and(|r| r.id == id) {
            self.st.reading = None;
            self.dirty |= topic::VIEW;
        }
        let why = match found {
            Ok(t) if !t.trim().is_empty() => {
                let private = secret::find(&t).is_some();
                if !if private { self.copy_code(&t) } else { self.copy(&t) } {
                    return;
                }
                self.keep(StashKind::Text(t));
                // The beginning of it, to see that it is the right one.
                let seen = self.st.stash.items.first().and_then(|i| i.text()).unwrap_or_default();
                let start: String = seen.lines().collect::<Vec<_>>().join(" · ").chars().take(160).collect();
                if matches!(self.panel(), Some(What::Clips | What::Shot)) {
                    self.close(true);
                }
                return self.say(tr("Text copied"), &start);
            }
            Ok(_) => NoWords::None,
            Err(Failed::NoLanguage) => NoWords::NoLanguage,
            Err(Failed::Unreadable(e)) => NoWords::Unreadable(e),
        };
        let (title, more) = why.says();
        // Where it was asked for, if that is still in front of the user.
        let there = self.panel() == Some(&What::Clips) && clips::closer(&self.st).is_some_and(|i| i.id == id);
        if there {
            crate::uia::announce(self, &format!("{title} {more}"));
            self.st.reading = Some(Reading { id, why: Some(why) });
            self.dirty |= topic::VIEW;
        } else {
            self.say(title, &more);
        }
    }

    /// Copy it, go back to the window the user was in, and press Ctrl+V there.
    pub fn paste(&mut self, id: u64) {
        let Some((k, private)) = self.st.stash.get(id).map(|i| (i.kind.clone(), i.private())) else { return };
        if matches!(k, StashKind::Text(_)) {
            self.tip_counts(Tip::Several, "");
        }
        self.paste_kind(k, private);
    }
    fn paste_kind(&mut self, k: StashKind, private: bool) {
        let Some(to) = self.takes_keys() else { return self.copy_kind(k, private) };
        // Moving up is for when nobody is looking any more.
        self.close(false);
        self.keep_used(k.clone(), private);
        self.paste_into(Pasting::new(Burden::Clip(k, private), to));
    }
    /// The window the user came from, if something can be pasted there.
    pub fn takes_keys(&self) -> Option<isize> {
        let to = self.before();
        // Windows does not pass keys on to a program that may do more than we may.
        let blocked = to == 0 || !wins::exists(to) || wins::is_shell(wins::pid(util::hwnd(to))) || wins::elevated(wins::pid(util::hwnd(to))) && !wins::elevated(std::process::id());
        (!blocked && !self.run.hands_off).then_some(to)
    }
    pub fn paste_into(&mut self, p: Pasting) {
        self.pasting = Some(p);
        self.later(Tick::Paste, 0);
    }
    /// The next step on the way. It waits for the keys that chose it to be released: an Enter that is
    /// still down would repeat in the other window, and in a chat that sends the message.
    pub fn go_on_pasting(&mut self) {
        let Some(mut p) = self.pasting.take() else { return };
        if let Some(what) = p.what.take() {
            p.copying = match &what {
                Burden::Clip(k, private) => self.put(k, *private),
                Burden::Emoji(s) => Some(clipboard::write_secret(self.link_host(), s)),
            };
            if p.copying.is_none() {
                return;
            }
            wins::activate(p.to);
        }
        match p.copying.as_ref().map(|c| c.done()) {
            // Another program does not let go of the clipboard.
            Some(Some(false)) => return,
            Some(Some(true)) => p.copying = None,
            _ => {}
        }
        if p.since.elapsed() > Duration::from_secs(3) || !wins::exists(p.to) {
            return self.say(tr("Copied"), tr("Press Ctrl+V to paste it"));
        }
        if wins::foreground() != p.to {
            p.there = None;
        } else if p.copying.is_some() {
            // Not there yet.
        } else if keys::pasting_by_hand() {
            // The user was quicker. It is on the clipboard already, so pressing it again would paste it twice.
            return;
        } else if !keys::busy() {
            // The window needs a moment to give the keyboard to the field that had it.
            if p.there.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(30) {
                return keys::paste();
            }
        }
        self.pasting = Some(p);
        self.after(Tick::Paste, 12);
    }

    // A screenshot on offer.

    fn offer(&mut self, id: u64, p: Pixels) {
        if !self.st.cfg.alerts.shots || self.game {
            return;
        }
        let Some(path) = self.st.stash.get(id).and_then(|i| i.face()).map(str::to_string) else { return };
        let now = Instant::now();
        if !self.shots.accept(id, now) {
            return;
        }
        self.stop_flight();
        let b = Bitmap::new(p.w, p.h, p.bgra);
        self.st.icons.borrow_mut().insert(format!("{BIG}{path}"), Some(b.clone()));
        if self.st.toast.as_ref().is_some_and(|t| t.note.aumid.starts_with(SNIPPING)) {
            self.st.toast = None;
        }
        // The old one makes room.
        if self.panel() == Some(&What::Shot) {
            self.close(false);
        }
        let away = !self.motion.flight().is_zero();
        let until = now + Duration::from_secs(self.st.cfg.alerts.seconds as u64) + self.motion.flight();
        self.st.shot = Some(Shot { id, until, away });
        self.flight = away.then(|| Flight { picture: b, at: self.pointer(), width: 230.0, fresh: true });
        self.dirty |= topic::PILL | topic::NOTES;
    }
    /// The bar knows where the picture goes, so off it flies.
    pub fn take_off(&mut self) {
        let Some(f) = self.flight.take() else { return };
        let m = util::monitor_at(f.at.0, f.at.1);
        let (st, motion) = (&self.st, self.motion);
        let time = self.screens.iter_mut().find(|s| s.m.id == m).and_then(|s| s.fly(st, motion, &f));
        // Switch from the moving picture to the thumbnail in the same compositor update.
        self.at(Tick::Land, Instant::now() + time.unwrap_or_default());
    }
    pub fn land(&mut self) {
        let Some(s) = self.st.shot.as_mut().filter(|s| s.away) else { return };
        s.away = false;
        self.dirty |= topic::PILL;
        for screen in &mut self.screens {
            if screen.end_flight() {
                screen.land(Island::Status, self.motion);
            }
        }
    }

    fn stop_flight(&mut self) {
        self.cancel(Tick::Land);
        self.flight = None;
        for screen in &mut self.screens {
            screen.end_flight();
        }
    }

    /// Its time is up, unless somebody is busy with it.
    pub fn shot_expires(&mut self) {
        let now = Instant::now();
        let Some(s) = self.st.shot.filter(|s| s.until <= now) else { return };
        let looking = self.panel() == Some(&What::Shot) || self.taking.is_some() || self.st.on_chip == Some(smooth_core::centre::Thing::Shot);
        if looking {
            self.st.shot = Some(Shot { until: now + LINGER, ..s });
        } else {
            self.drop_shot();
        }
    }
    pub fn drop_shot(&mut self) {
        if self.st.shot.take().is_some() {
            self.stop_flight();
            if self.panel() == Some(&What::Shot) {
                self.close(false);
            }
            self.dirty |= topic::PILL | topic::NOTES;
            self.thin_out();
        }
    }
    /// Is this the Snipping Tool telling what is shown already?
    pub fn told_by_shot(&self, aumid: &str) -> bool {
        aumid.starts_with(SNIPPING) && self.shots.recent(Instant::now())
    }
    pub fn draw_on(&mut self, path: String) {
        self.expect();
        self.close(false);
        self.drop_shot();
        util::thread("edit", move || {
            // A program can do nothing with a locked one.
            pictures::ours().lend(&path).map(|p| apps::draw_on(&p));
        });
    }

    // Dragging it into another program.

    pub fn take_out(&mut self, id: u64, scale: f32) {
        if id == crate::adding::BLOCK {
            return self.take_block(scale);
        }
        if self.take_arrival(id, scale) {
            return;
        }
        let Some(item) = self.st.stash.get(id).cloned() else { return };
        let load = match &item.kind {
            StashKind::Text(t) | StashKind::Code { code: t, .. } => Load::Text(t.clone()),
            StashKind::Files(f) => Load::Files(f.clone()),
            StashKind::Image(p) => match pictures::ours().lend(p) {
                Some(p) => Load::Files(vec![p]),
                None => return self.say(tr("It is no longer there"), tr("The file was moved or deleted")),
            },
        };
        // Whoever stands around sees it too.
        let item = item.covered();
        // What hangs on the pointer: the picture, or a scrap with the text or the name on it.
        let face = item.face().and_then(|p| [BIG, CARD_PICTURE, "preview:"].iter().find_map(|k| self.st.icons.borrow().get(&format!("{k}{p}")).cloned().flatten()));
        let (w, h) = match &face {
            Some(b) => {
                let k = (200.0 / b.w as f32).min(150.0 / b.h as f32).min(1.0);
                ((b.w as f32 * k).max(24.0), (b.h as f32 * k).max(24.0))
            }
            None => ((self.gfx.shared.measure(&clips::title(&item), 13.0, 400, None).0 + 62.0).clamp(90.0, 280.0), 44.0),
        };
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let (st, monitor) = (&self.st, self.st.monitor);
        let drawn = self.gfx.offscreen(pw, ph, scale, |p| {
            let a = p.area();
            match &face {
                Some(b) => {
                    p.image(b, a, 12.0, 1.0);
                    p.stroke(a, 12.0, 1.0, st.pal.line);
                }
                None => {
                    let mut ui = Ui::new(p, st, crate::ui::Ctx { docked: false, apps: 0, monitor, w, h, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true });
                    let c = ui.c;
                    ui.p.fill(a, 13.0, smooth_core::theme::over(c.card, c.solid));
                    let mut r = a.inset(7.0, 7.0);
                    clips::tile(&ui, &item, r.cut_left(30.0), 9.0);
                    r.cut_left(9.0);
                    ui.text(&clips::title(&item), rect(r.x, r.y, r.w, r.h), 13.0, 400, c.text);
                    ui.out = Default::default();
                }
            }
        });
        let Ok(bgra) = drawn else { return };
        win::capture(None);
        // Back to the program the user came from, which is often where it goes.
        self.close(true);
        // It is on the pointer now, and no longer in the bar.
        if let Some(s) = self.st.shot.as_mut().filter(|s| s.id == id) {
            s.away = true;
            self.stop_flight();
            self.dirty |= topic::PILL;
        }
        self.taking = Some(Taking { face, ..Taking::new(id, Bitmap::new(pw, ph, bgra), (w, h), self.pointer()) });
        self.aside();
        self.hang();
        if self.run.hands_off || !take::start(&self.link, load) {
            self.taken(false);
        }
    }
    /// The pointer goes somewhere with it.
    pub fn drag_on(&mut self) {
        let (at, calm) = (self.pointer(), self.motion.flight().is_zero());
        let Some(t) = self.taking.as_mut().filter(|t| t.at != at) else { return };
        let secs = t.when.elapsed().as_secs_f32().max(0.001);
        // Smoothed over some 50 ms, because single steps of a mouse say little.
        t.speed += ((at.0 - t.at.0) as f32 / secs - t.speed) * (secs / 0.05).min(1.0);
        let lean = if calm { 0.0 } else { (t.speed * -0.006).clamp(-10.0, 10.0) };
        // Small differences are not worth a new start of the spring.
        if (lean - t.lean).abs() > 1.0 {
            t.lean = lean;
        }
        let other = util::monitor_at(at.0, at.1) != util::monitor_at(t.at.0, t.at.1);
        (t.at, t.when) = (at, Instant::now());
        self.later(Tick::Level, 70);
        if other {
            self.aside();
        }
        self.hang();
    }
    /// The pointer has stopped.
    pub fn level(&mut self) {
        if let Some(t) = &mut self.taking {
            (t.speed, t.lean) = (0.0, 0.0);
            self.hang();
        }
    }
    pub fn hang(&mut self) {
        let Some(t) = &self.taking else { return };
        for s in &mut self.screens {
            let _ = s.hold(self.motion, &t.look, t.size, t.at, t.lean);
        }
    }
    /// It was let go of, over a program that took it or not.
    pub fn taken(&mut self, yes: bool) {
        let Some(t) = self.taking.take() else { return };
        self.cancel(Tick::Level);
        let shot = self.st.shot.filter(|s| s.id == t.id);
        // A screenshot nobody wanted returns to the bar.
        let back = t.face.filter(|_| shot.is_some() && !yes && !self.motion.flight().is_zero());
        // A download nobody took goes back as the card it is, and that is there with the next picture.
        let card = self.arrival_taken(t.id, yes) && !yes;
        for s in &mut self.screens {
            s.let_go(self.motion, back.is_none() && !card);
        }
        if let Some(s) = shot {
            if yes {
                self.drop_shot();
            } else {
                self.st.shot = Some(Shot { until: Instant::now() + AGAIN, away: back.is_some(), ..s });
                self.flight = back.map(|picture| Flight { picture, at: self.pointer(), width: t.size.0, fresh: false });
                self.dirty |= topic::PILL | topic::NOTES;
            }
        }
        self.aside();
        if t.id == crate::adding::BLOCK {
            self.block_dropped(yes);
        }
    }
}
