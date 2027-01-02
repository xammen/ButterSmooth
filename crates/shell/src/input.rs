//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::cards::Swipe;
use crate::dial::{self, Form};
use crate::dictation::Speak;
use crate::guise::Guise;
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::shoot::Shooting;
use crate::state::*;
use crate::surface::{Cx, Place, Poke};
use crate::ui::{Role, Spot, Zone};
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_compose::pieces::Veil;
use smooth_core::arrange::{snap, HOLD};
use smooth_core::backdrop::{End, Part};
use smooth_core::centre::Thing;
use smooth_core::config::Width;
use smooth_core::config::{AltTab, Bar, Island};
use smooth_core::controls::Aim;
use smooth_core::edit::{Move, TextBox};
use smooth_core::guide::Step;
use smooth_core::i18n::tr;
use smooth_core::join;
use smooth_core::layout::{drop_index, move_item, Placed};
use smooth_core::tips::Tip;
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, taskbar, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and how a finger moves it.
    Slide(Slide, Rect, Way),
    Text(Field, Slot),
    /// Words of a conversation are being marked.
    Words(Slot),
    /// The gallery of the themes hangs on the pointer. With its place, for a click.
    Themes(crate::gallery::Swipe, Rect),
    /// The row of copied things hangs on the pointer, and what it was put on: out of the row that goes into another program.
    Row(Swipe, Slot, Option<u64>),
    /// An app being moved along the bar.
    App(String, isize),
    /// A widget that can be moved now, where the pointer was, and how far that is from its middle.
    Ready(Island, f32, f32),
    /// A widget on its way along the bar, and how far the pointer is from its middle.
    Island(Island, f32),
    /// Its right edge is pulled: where the pointer was, how wide it was, the widths there are, and whether it has moved.
    Edge(Island, f32, f32, Vec<(Width, f32)>, bool),
    /// An entry of the calendar on its way to another day or hour, and how many minutes into it the pointer is.
    Entry(Slot, i64),
    /// Something that is pinned in Start.
    Pin,
    /// A window hanging on the pointer by its picture.
    Window,
    /// A picture that floats over the screens. What the hand does with it is kept with that.
    Float,
    /// The picture that is being cut.
    Crop(crate::backs::Hold),
    /// An end of the part of a film, or all of it: where the pointer was, how it was, and how many seconds one unit is.
    Part(End, f32, Part, f32),
}

/// How the value of a slider follows the finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// It ends in half a circle, and there the value is 0 or 1.
    Thick,
    Line,
    /// Around a gauge. The value it has.
    Around(Option<f32>),
    /// Inside of a gauge there is nothing to point at: up or to the right is more, from where it was taken hold of.
    Pull(f32, f32, f32),
    /// Beside the line of a slider: along with the finger, from where it was taken hold of.
    Along(f32, f32),
}
/// So close to the end of its line the pointer still means the line.
const BESIDE: f32 = 12.0;
/// As far as this the finger goes from nothing to all.
const PULL: f32 = 170.0;

/// How long the pointer rests on the music before the buttons come, and how long it may be away before they go.
const CONTROLS: u64 = 160;
const CONTROLS_STAY: u64 = 260;
/// With the buttons out, somebody who goes on resting on the song wants to know what a click there does.
const LEADS_TO: u64 = 900;
/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A hand that wants to move a widget is not in a hurry, and a click on its buttons is one.
const EDGE_DRAG: f32 = 6.0;
/// While arranging, a widget is only there to be moved, so it follows from the start.
const READY_DRAG: f32 = 0.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls, unless Windows is told otherwise.
const NOTCH: f32 = 92.0;
/// And how much Windows says it is.
const STEP_OF_WHEEL: i32 = 120;

impl App {
    pub fn index(&self, win: isize) -> Option<usize> {
        self.screens.of_window(win)
    }

    pub fn input(&mut self, e: Ev) {
        if self.first_input(&e) || self.over_float(&e) || self.over_sheet(&e) {
            return;
        }
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Aside(h, d, x, y) => {
                self.aside_wheel(h, d, x, y);
            }
            Ev::Key(k) => self.key_down(k),
            Ev::Heard(k) => self.key_chosen(k),
            Ev::Hotkey(n) => self.tool_called(n),
            Ev::Char(c) => self.typed(c),
            Ev::Ime(ime) => self.ime(ime),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        // While the bar is away, a panel in the middle of the screen hears the pointer too.
        if !self.at_edge(&self.screens[n]) {
            return;
        }
        let x = self.screens[n].point(self.last.0 - self.screens[n].m.x, 0).0;
        self.screens[n].touched(&self.st, self.motion, x);
        self.after(Tick::Reveal, 30);
    }
    pub fn moved(&mut self, h: isize, sx: i32, sy: i32) {
        // Between two pictures it comes from here, and not with the other news.
        if self.over_float(&Ev::Move(h, sx, sy)) {
            return;
        }
        let Some(n) = self.index(h) else {
            self.over_sheet(&Ev::Move(h, sx, sy));
            return;
        };
        let pos = (sx, sy);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet | Slot::Centre, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    let (from, along) = (*px, (x - px).abs() > (y - py).abs());
                    // Along the row it is the row that is moved.
                    if along && self.row_gives(n, slot) {
                        self.feel(n, slot, place, None);
                        self.hide_tip();
                        return self.take_row(n, slot, from, Some(id), x);
                    }
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                let (slot, drag, px, py, place) = (*slot, drag.clone(), *px, *py, *place);
                if far > APP_DRAG {
                    self.cancel(Tick::Hold);
                }
                let arranging = self.st.arranges(self.screens[n].m.id);
                let entry = self.screens[n].spot(slot, place).map(|s| s.0.act.clone()).and_then(|a| self.pick_up(n, slot, &a, (px, py), far));
                if let Some((_, _, grip)) = entry {
                    self.feel(n, slot, place, None);
                    self.grab = Grab::Entry(slot, grip);
                    return self.carry_entry(n, slot, x, y, grip);
                }
                if far > APP_DRAG && self.lift_pin(n, slot, place, (px, py)) {
                    self.feel(n, slot, place, None);
                    self.grab = Grab::Pin;
                    // Nothing lies under the hand but what it carries.
                    self.point(n, None);
                    return self.carry_pin(n, x, y);
                }
                match (slot, drag) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Bar(i), None)
                        if far > ISLAND_DRAG
                            && (arranging || !matches!(i, Island::Music | Island::Status | Island::System))
                            && !matches!(i, Island::Tools | Island::Parcel)
                            && self.shown.panel.is_none() =>
                    {
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        let grip = self.screens[n].island(i).map_or(0.0, |r| px - r.cx());
                        self.grab = Grab::Island(i, grip);
                        self.drag_island(n, i, x - grip, y);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, way) => {
                let (s, r, way) = (s.clone(), *r, *way);
                self.slide(s, r, way, x, y);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, y, true);
            }
            Grab::Words(slot) => {
                let slot = *slot;
                if let Some((x, y)) = self.on_sheet(n, slot, x, y, true) {
                    self.mark_words(x, y, false);
                }
            }
            Grab::Themes(..) => {
                let Grab::Themes(swipe, _) = &mut self.grab else { return };
                if let Some(at) = swipe.to(x, Instant::now()) {
                    let _ = self.gallery(|g, cx, v| g.drag(cx, at, v));
                }
            }
            Grab::Row(..) => self.drag_row(n, x, y),
            Grab::Pin => self.carry_pin(n, x, y),
            Grab::App(..) => self.drag_app(n, x),
            Grab::Entry(slot, grip) => {
                let (slot, grip) = (*slot, *grip);
                self.carry_entry(n, slot, x, y, grip);
            }
            Grab::Ready(i, from, grip) => {
                let (i, from, grip) = (*i, *from, *grip);
                // Straight off the bar is a way too: out of what it is joined with.
                if (x - from).abs() > READY_DRAG || self.off_the_bar(n, i, y) > join::PULL {
                    self.grab = Grab::Island(i, grip);
                    self.drag_island(n, i, x - grip, y);
                }
            }
            Grab::Island(i, grip) => {
                let (i, grip) = (*i, *grip);
                let m = &self.screens[n].m;
                if !(m.x..m.x + m.w).contains(&sx) || !(m.y..m.y + m.h).contains(&sy) {
                    // On another screen it has no place: it stays where it was last.
                    win::capture(None);
                    return self.let_go();
                }
                self.drag_island(n, i, x - grip, y);
            }
            Grab::Edge(i, from, w, all, moved) => {
                if *moved || (x - from).abs() > EDGE_DRAG {
                    let (i, to) = (*i, snap(all, w + x - from));
                    if let Grab::Edge(.., moved) = &mut self.grab {
                        *moved = true;
                    }
                    self.pull_edge(n, i, to);
                }
            }
            Grab::Window | Grab::Float => {}
            Grab::Crop(_) => {
                // Not in the hand while it moves: what follows looks at the hand.
                let Grab::Crop(mut hold) = std::mem::replace(&mut self.grab, Grab::None) else { return };
                self.crop_moves(&mut hold, x, y);
                self.grab = Grab::Crop(hold);
            }
            Grab::Part(end, from, was, step) => {
                let (end, was, by) = (*end, *was, (x - from) * step);
                self.pull_part(end, was, if end == End::To { was.to } else { was.from } + by);
            }
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        self.tip_known(Tip::Across);
        self.move_window(win, &to);
    }
    /// Move a window there, and give it the keyboard.
    pub fn move_window(&mut self, win: isize, to: &wins::Landing) {
        wins::DRAGGED.store(0, Relaxed);
        if wins::move_to(win, to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window cannot be moved"), tr("It was opened as administrator, and Windows does not let other programs move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let arranging = self.st.arranges(self.screens[n].m.id);
        if arranging && at.is_some() {
            self.still_arranging();
        }
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).filter(|(s, _)| self.shown.menu.is_none() || *s == Slot::Menu).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        self.screens[n].looks(at);
        if self.panel() == Some(&What::Home) {
            let on = at.filter(|_| matches!(hit, Some((_, Slot::Pop, _))));
            let _ = self.screens[n].with(&self.st, self.motion, Slot::Pop, |cx, s| s.point_clock(cx, on));
        }
        let aside = matches!(hit, Some((_, slot, Some(p))) if self.screens[n].spot(slot, p).is_some_and(|(s, _)| matches!(s.zone, Zone::Offers | Zone::Other)));
        if aside {
            // The buttons belong to the other zone.
            self.end_controls();
        } else if let Some(c) = &self.st.controls {
            if matches!(hit, Some((_, Slot::Bar(Island::Music), _))) && self.screens[n].m.id == c.monitor {
                self.cancel(Tick::Controls);
            } else {
                self.after(Tick::Controls, CONTROLS_STAY);
            }
        }
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            if let (true, Some((x, _))) = (over_apps && !arranging, at) {
                self.screens[n].lens_to(x);
            }
            // Still on its way: only a pointer that lies still is asking for something.
            if let (Some((x, y)), (ms, was_x, was_y)) = (at, self.rest) {
                if self.waiting(Tick::Tip) && (x - was_x).hypot(y - was_y) > 2.0 {
                    self.rest = (ms, x, y);
                    self.later(Tick::Tip, ms);
                }
            }
            return;
        }
        if matches!(hit, Some((_, Slot::Bar(Island::Music), _))) && self.loud.over(crate::tune::MUSIC).is_none() {
            // What is there can be clicked, so it is there to be seen. Whoever turns the music is there already.
            self.loud_over();
        }
        if matches!(hit, Some((_, Slot::Pop, _))) {
            self.notes_held();
        }
        let (met, was) = (self.over_packet(), std::mem::replace(&mut self.hover, hit));
        if !met && self.over_packet() {
            self.packet_met();
        }
        self.look_at_chip();
        self.over_arrivals();
        self.look_over();
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, !arranging && was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !arranging && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(at.map(|a| a.0), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::cursor(match spot.as_ref().map(|s| (&s.act, s.role)) {
            Some((_, Role::Field)) => win::Cursor::Text,
            Some((Act::Back(crate::backs::Back::Read), _)) => win::Cursor::Move,
            Some((Act::Slide(Slide::Part(End::From | End::To)), _)) => win::Cursor::Side,
            _ => win::Cursor::Arrow,
        });
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switch), Some(Act::Window(w) | Act::CloseWindow(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.select(i);
                }
            }
        }
        if self.panel() == Some(&What::Switch) {
            self.show_cross();
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Some places show more of themselves while they are pointed at, or have the keyboard.
    /// The chip under the pointer stays where it is, whatever comes.
    fn look_at_chip(&mut self) {
        let on = self.hover.filter(|h| matches!(h.1, Slot::Bar(Island::Status | Island::Mail))).and_then(|(w, s, p)| self.screens.iter().find(|x| x.input == w)?.spot(s, p?)?.0.chip);
        if on != self.st.on_chip {
            let before = self.st.chips(self.st.monitor);
            self.st.on_chip = on;
            if self.st.chips(self.st.monitor) != before {
                self.dirty |= topic::PILL;
            }
        }
    }
    /// Under the pointer, or with the keyboard on it, the timer shows its buttons.
    fn look_at_timer(&mut self) {
        let on = |(w, slot, p): (isize, Slot, Place)| {
            let s = self.screens.iter().find(|s| s.input == w).filter(|_| slot == Slot::Bar(Island::Status))?;
            (s.spot(slot, p)?.0.chip == Some(Thing::Timer)).then_some(s.m.id)
        };
        let now = self.hover.and_then(|(w, s, p)| on((w, s, p?))).or_else(|| self.focus.and_then(on));
        if std::mem::replace(&mut self.st.on_timer, now) != now {
            self.dirty |= topic::PILL;
        }
    }
    fn look_over(&mut self) {
        self.look_at_timer();
        // The settings are a window of their own, which is not among the screens.
        let spot = |(w, slot, p): (isize, Slot, Place)| Some(self.screens[self.index(w)?].spot(slot, p)?.0);
        let kept = self.focus.and_then(spot).and_then(|s| s.over.clone());
        // The keyboard goes to another one while the pointer rests between them.
        let chosen = kept.clone().filter(|k| self.st.kept.as_ref() != Some(k));
        let aim = match self.hover.and_then(|(w, s, p)| spot((w, s, p?))) {
            Some(s) => aim(s, chosen),
            None => Aim::Away,
        };
        let aim = if aim == Aim::Away { kept.clone().map_or(aim, Aim::At) } else { aim };
        // A playlist in the panel shows its buttons at once, and a look of the clock itself.
        let (list, aim) = match aim {
            Aim::At(x @ (Over::List(_) | Over::Face(_) | Over::Peek)) => (Some(x), Aim::Away),
            aim => (None, aim),
        };
        self.offers.aim(aim, Instant::now());
        self.wait_for_offers();
        self.tell_of(list.or(self.offers.shown().cloned()), kept);
    }
    fn wait_for_offers(&mut self) {
        self.cancel(Tick::Offers);
        if let Some(t) = self.offers.due() {
            self.at(Tick::Offers, t);
        }
    }
    fn tell_of(&mut self, over: Option<Over>, kept: Option<Over>) {
        if (&self.st.over, &self.st.kept) != (&over, &kept) {
            if over == Some(Over::Peek) {
                self.guide_again();
            }
            (self.st.over, self.st.kept) = (over, kept);
            self.dirty |= topic::PILL | topic::SONGS;
        }
    }
    /// The pointer has stayed on another cover for long enough, or away from them.
    pub fn offers_due(&mut self) {
        self.offers.tick(Instant::now());
        self.wait_for_offers();
        let list = self.st.over.clone().filter(|o| matches!(o, Over::List(_) | Over::Face(_) | Over::Peek));
        self.tell_of(list.or(self.offers.shown().cloned()), self.st.kept.clone());
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        // Something else has come into the same widget, so the packet has another number there. It is still the one that is read.
        if self.reads_packet() && self.over_packet() {
            return;
        }
        // Whoever reads the names of the tools goes from one to the next.
        let reads = self.shown.tip.is_some();
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        let rest = if calling { 1000 } else { 500 };
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.soft {
            let over_it =
                matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.panel().and_then(|w| crate::overlay::panel_owner(&self.st, self.st.monitor, w)) == Some(i)));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.after(Tick::Unhover, 300);
                    self.rested(140);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.rested(rest);
            }
        } else if let Some((Act::Use(_) | Act::Shoot(_), Some(_))) = spot {
            self.rested(if reads { 60 } else { 320 });
        } else if windows.is_some() && self.shown.panel.is_none() {
            // Pictures of windows are what was asked for by pointing there; a name can wait.
            self.rested(if calling { rest } else { 320 });
        } else if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
            self.rested(rest);
        }
        // Whatever else is open: the buttons take no room and cover nothing.
        if self.st.controls.is_none() && matches!((&spot, hit), (Some((Act::Toggle(What::Player), None)), Some((_, Slot::Bar(_), _)))) {
            self.rested(if calling { rest } else { CONTROLS });
        } else if self.wide_song(hit) {
            self.rested(LEADS_TO);
        }
    }
    /// The part of the wide music that opens the panel.
    fn wide_song(&self, at: Option<(isize, Slot, Option<Place>)>) -> bool {
        let spot = at.and_then(|(w, slot, p)| self.screens.iter().find(|s| s.input == w)?.spot(slot, p?).filter(|_| matches!(slot, Slot::Bar(_))));
        spot.is_some_and(|(s, _)| s.zone == Zone::Playing && matches!(s.act, Act::Toggle(What::Player)))
    }
    /// Show what belongs to this place once the pointer has not moved for `ms`.
    pub fn rested(&mut self, ms: u64) {
        let (x, y) = self.pointer.map_or((0.0, 0.0), |p| (p.1, p.2));
        self.rest = (ms, x, y);
        self.later(Tick::Tip, ms);
    }
    pub fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        self.leave_icon();
        self.screens.iter_mut().for_each(|s| s.cross_says(None, self.motion));
        // How loud an app is stays for its time.
        if self.shown.tip.take_if(|t| t.what != What::Level).is_some() {
            self.dirty |= topic::PLACES;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        if slot == Slot::Bar(Island::Parcel) && self.st.tip == Some(Tip::Take) {
            // The line about it is where its name would be.
            return;
        }
        if slot == Slot::Centre {
            // The live pictures would hide a bubble, so these words lie among them.
            if let (Some(t), true) = (&s.tip, matches!(s.act, Act::CloseWindow(h) if self.screens[n].crossed(h))) {
                self.screens[n].cross_says(Some(t), self.motion);
            }
            return;
        }
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.loud_over();
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Toggle(What::Player)) && s.tip.is_none() && matches!(slot, Slot::Bar(_)) {
            if self.st.controls.is_none() {
                return self.show_controls(n, slot);
            }
            if self.wide_song(self.hover) && self.shown.panel.is_none() {
                self.shown.tip = Some(Panel { what: What::Tip(tr("Open the player").into()), monitor: mon, from: s.from(r) });
                self.dirty |= topic::PLACES;
            }
            return;
        }
        if let Act::Tray(i) = s.act {
            if self.meet_icon(i, mon, r) {
                return;
            }
        }
        let tip = if matches!(s.act, Act::Packet) { self.st.update.sign().map(|_| What::Packet) } else { s.tip.filter(|t| !t.is_empty()).map(What::Tip) };
        if let Some(what) = tip {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what, monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    /// The music in the bar turns into its buttons, where it is.
    fn show_controls(&mut self, n: usize, slot: Slot) {
        if !self.is_island(n, slot) || self.st.controls.is_some() || self.st.guest_on(self.screens[n].m.id).is_some() {
            return;
        }
        let Some(w) = self.screens[n].surface(slot).map(|s| s.rect.w) else { return };
        self.st.controls = Some(Controls { monitor: self.screens[n].m.id, w, at: 1.0 });
        self.dirty |= topic::PILL;
    }

    fn press(&mut self, h: isize, button: Button, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        let own = self.screens.is_own(h);
        if self.shown.menu.is_none() {
            // The mouse takes over.
            self.leave_bar(true);
        }
        if own {
            // Windows has given it the keyboard already.
            self.enter_window();
        }
        self.point(n, Some((x, y)));
        if button == Button::Left && self.shown.menu.is_none() && self.bubble_clicked(n, x, y) {
            return;
        }
        self.loud_over();
        // What the bar says of the packet stays while it is clicked, and goes on with what comes of it.
        if button != Button::Left || !self.reads_packet() || !self.over_packet() {
            self.hide_tip();
        }
        self.show_focus(None);
        if button == Button::Left && self.shown.menu.is_none() && self.second_click((sx, sy)) {
            return;
        }
        let hit = self.screens[n].hit(&self.st, x, y);
        if hit.is_none_or(|h| h.1.is_none()) && self.too_soon(Slot::Centre, &Act::None, button) {
            return;
        }
        if button == Button::Left && self.screens[n].on_actor(x, y) {
            return self.tour_returns();
        }
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            // From one list of outputs it is one click to the next.
            let next = hit.and_then(|(s, p)| self.screens[n].spot(s, p?)).is_some_and(|(s, _)| self.another_list(&s.act));
            if button != Button::Left || !next {
                self.leave_menu();
                // The menu was in the way of whatever is under it: this click only closed it.
                return;
            }
        }
        let monitor = self.screens[n].m.id;
        let arranging = self.st.arranges(monitor);
        if self.st.arranging.is_some() && (!arranging || !matches!(hit, Some((Slot::Bar(_) | Slot::Menu, _)))) {
            // A click anywhere else only says that this is over.
            return self.end_arrange(true);
        }
        if self.chat_shown() && button == Button::Left && !own {
            self.unmark();
            if let Some(slot) = hit.filter(|h| h.1.and_then(|p| self.screens[n].spot(h.0, p)).is_none_or(|s| matches!(s.0.act, Act::None))).map(|h| h.0) {
                if let Some((sx, sy)) = self.on_sheet(n, slot, x, y, false) {
                    self.set_field(self.home_field());
                    win::capture(Some(h));
                    self.grab = Grab::Words(slot);
                    if self.st.chat.twice(x, y) {
                        return self.mark_word(sx, sy);
                    }
                    return self.mark_words(sx, sy, true);
                }
            }
        }
        if matches!(hit, Some((Slot::Table, _))) && !self.on_tour() {
            // What was opened from the bar lies on the welcome, and closes as over any other window.
            return self.close(true);
        }
        if self.st.toolbox.open.is_some_and(|m| m != monitor || !matches!(hit, Some((Slot::Bar(Island::Toolbox) | Slot::Menu, _)))) {
            // A click anywhere else puts the tools away, and does what it would have done.
            self.fold_tools(false);
        }
        let Some((slot, place)) = hit else {
            // Between the islands of a solid bar: the right button means the bar, any other nothing in particular.
            if !self.st.cfg.bar.dock() || self.screens[n].side != Side::Here {
                return;
            }
            if button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar(None)), monitor, x, y);
            } else {
                self.close(true);
            }
            return;
        };
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar(self.widget(n, slot))), monitor, x, y);
            } else {
                self.set_field(self.home_field());
                if button == Button::Left && self.on_row(n, slot, x, y) {
                    win::capture(Some(h));
                    self.take_row(n, slot, x, None, x);
                }
            }
            return;
        };
        let place = place.unwrap();
        if self.too_soon(slot, &spot.act, button) {
            return;
        }
        // A row on its way stops under the finger, and that is all this click does.
        if button == Button::Left && self.on_row(n, slot, x, y) && self.stop_row(n, slot) {
            win::capture(Some(h));
            return self.take_row(n, slot, x, spot.take, x);
        }
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && !own && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        // Back from another window to one of ours that stayed open.
        if (slot == Slot::Sheet && matches!(self.panel(), Some(What::Settings(_))) || matches!(slot, Slot::Pop | Slot::Table) && self.on_tour()) && wins::foreground() != h {
            self.keep_open(h);
        }
        win::capture(Some(h));
        let held = self.widget(n, slot).filter(|i| button == Button::Left && *i != Island::Parcel);
        if let Some(i) = held.filter(|_| !arranging && !matches!(spot.act, Act::Slide(_) | Act::Media(_)) && (self.shown.panel.is_none() || self.soft)) {
            // Held for longer it is no click any more.
            self.pressing = Some((h, i, x));
            self.later(Tick::Hold, HOLD as u64);
        }
        self.grab = match (&spot.act, button) {
            (Act::None, Button::Left) if arranging && held.is_some_and(|i| i != Island::Tools) => {
                let i = held.unwrap();
                self.untouched = Some(self.st.cfg.bar.clone());
                Grab::Ready(i, x, self.screens[n].island(i).map_or(0.0, |r| x - r.cx()))
            }
            (Act::Resize(i), Button::Left) => {
                self.untouched = Some(self.st.cfg.bar.clone());
                self.feel(n, slot, place, Some((x, y)));
                self.feel(n, slot, place, None);
                Grab::Edge(*i, x, self.screens[n].island(*i).map_or(0.0, |r| r.w), self.screens[n].widths(&self.st, *i), false)
            }
            (Act::Slide(Slide::Theme), Button::Left) => {
                let at = self.gallery(|g, cx, _| g.catch(cx)).unwrap_or_default();
                Grab::Themes(crate::gallery::Swipe::new(x, at), r)
            }
            (Act::Back(crate::backs::Back::Read), Button::Left) => self.crop_held(x, y, r),
            (Act::Slide(Slide::Part(end)), Button::Left) => match self.st.backs.crop.as_ref().map(|c| (c.own.part, c.secs())) {
                Some((part, secs)) => Grab::Part(*end, x, part, crate::views::crop::step(secs, *end)),
                None => Grab::None,
            },
            (Act::Slide(s), Button::Left) if self.twice(s, x) => return self.slide_to(&s.clone(), 1.0),
            (Act::Slide(s), Button::Left) if spot.run.is_some_and(|l| (x - l.x - r.x + spot.r.x + l.w * -0.5).abs() > l.w / 2.0 + BESIDE) => {
                let line = spot.run.unwrap().offset(r.x - spot.r.x, r.y - spot.r.y);
                self.st.sliding = Some(Instant::now());
                Grab::Slide(s.clone(), line, Way::Along(x, spot.value))
            }
            (Act::Slide(s), Button::Left) => {
                let r = spot.run.map_or(r, |l| l.offset(r.x - spot.r.x, r.y - spot.r.y));
                let form = self.screens[n].surface(slot).and_then(|f| f.page.out.dials.iter().find(|d| d.slide == *s)).map(|d| d.form);
                let way = match form {
                    Some(Form::Gauge) if (x - r.cx()).hypot(y - r.cy()) < r.w / 2.0 * dial::RING => Way::Pull(x, y, spot.value),
                    Some(Form::Gauge) => Way::Around(None),
                    Some(Form::Pill) => Way::Thick,
                    None if spot.run.is_none() && spot.r.h > 26.0 => Way::Thick,
                    _ => Way::Line,
                };
                self.st.sliding = Some(Instant::now());
                self.slide(s.clone(), r, way, x, y);
                return;
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, y, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                // A button in it gives way by itself.
                if button == Button::Left && !arranging && matches!(slot, Slot::Bar(_)) && spot.zone == Zone::Whole && !matches!(spot.act, Act::Media(_) | Act::None) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.clone()) {
                Some(key) => s.page.poke(cx, &key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The widget of the bar a place belongs to.
    fn widget(&self, n: usize, slot: Slot) -> Option<Island> {
        match slot {
            Slot::Bar(i) if self.is_island(n, slot) => Some(i),
            _ => None,
        }
    }
    /// A widget has been held long enough: now they can all be arranged, and this one can be moved right away.
    pub fn held(&mut self) {
        let Some((win, i, x)) = self.pressing.take() else { return };
        let Some(n) = self.index(win) else { return };
        let Grab::Press { slot, place, .. } = self.grab else { return };
        if slot != Slot::Bar(i) || self.shown.panel.is_some() && !self.soft || self.shown.menu.is_some() {
            return;
        }
        self.feel(n, slot, place, None);
        self.screens[n].taken(i, self.motion);
        let grip = self.screens[n].island(i).map_or(0.0, |r| x - r.cx());
        // It lets go of nothing: releasing the button now is not a click.
        self.untouched = Some(self.st.cfg.bar.clone());
        self.grab = Grab::Ready(i, x, grip);
        self.arrange(self.screens[n].m.id);
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, sx, sy);
        }
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        self.cancel(Tick::Hold);
        self.pressing = None;
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), s.from(r))) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left if matches!(slot, Slot::Bar(_)) => {
                        let act = crate::frames::with_keys(&self.st, spot.act, monitor, win::held(VK_CONTROL), win::held(VK_SHIFT));
                        self.act(act, at)
                    }
                    Button::Left => {
                        let act = self.as_seen(slot, spot.act);
                        self.act(act, at)
                    }
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            (self.st.selected, self.st.settled) = (i, true);
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar(self.widget(n, slot)))),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => {
                                let Some(icon) = self.st.tray.get(*i) else { return };
                                let pid = smooth_platform::tray::owner_pid(icon);
                                let end = (pid != 0 && !wins::is_shell(pid)).then_some(pid);
                                Act::Open(What::Menu(Menu::Tray(end, icon.pin_key.clone())))
                            }
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.middle_click_closes => self.act(Act::CloseApp(id), at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) | Act::CloseWindow(w) if self.panel() == Some(&What::Switch) => self.close_in_switch(w, crate::parting::How::Wheel),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        // The widget is about nothing but the sound.
                        Act::Toggle(w) if w == crate::trumpet::PANEL => self.act(Act::Mute, at),
                        Act::Slide(s @ Slide::App(_)) if spot.run.is_some() => self.slide_to(&s, 1.0),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Themes(swipe, r) => {
                let now = crate::gallery::now(&self.st.cfg.look);
                match swipe.moved {
                    true => {
                        let (to, speed) = swipe.end(Instant::now());
                        self.wear(to, Some(speed));
                    }
                    false => self.wear(crate::gallery::pick(x - r.cx(), now, y > r.y + crate::gallery::PASS).unwrap_or(now), None),
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Row(swipe, slot, _) => self.throw_row(n, slot, swipe.speed()),
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Entry(..) => self.put_entry(),
            Grab::Pin => self.put_pin(),
            Grab::Edge(i, .., false) => self.act(Act::Resize(i), At { monitor, slot: Slot::Bar(i), from: Rect::default(), x, y }),
            Grab::Island(..) => {
                // What was shown is what happens.
                if let Some((who, to, right)) = self.st.joining {
                    self.arrange_row(monitor, |r| r.join(who, to, right));
                }
                self.put_down();
            }
            Grab::Edge(..) => self.empty_hand(),
            Grab::Window => self.drop_window(),
            Grab::Crop(_) => self.crop_rests(),
            Grab::Part(..) => self.round(),
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.of_monitor(monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        self.cancel(Tick::Hold);
        self.pressing = None;
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None | Grab::Ready(..) => {}
            Grab::Edge(..) => self.empty_hand(),
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Themes(..) => self.wear(crate::gallery::now(&self.st.cfg.look), None),
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Row(_, slot, _) => {
                if let Some((n, _)) = self.front() {
                    self.throw_row(n, slot, 0.0);
                }
            }
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) => {
                self.put_down();
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Float => self.float_let_go(false),
            Grab::Text(..) | Grab::Words(_) => {}
            Grab::Crop(_) => self.crop_rests(),
            Grab::Part(..) => self.round(),
            Grab::Entry(..) => self.drop_entry(),
            Grab::Pin => self.drop_pin(),
        }
    }

    /// The second click on the volume of one app: it is as loud as all of it again.
    fn twice(&mut self, s: &Slide, x: f32) -> bool {
        let (now, time) = (Instant::now(), Duration::from_millis(unsafe { GetDoubleClickTime() } as u64));
        let first = self.tapped.take().is_some_and(|(a, at, was)| a == *s && now - at < time && (x - was).abs() < 4.0);
        if !first && matches!(s, Slide::App(_)) {
            self.tapped = Some((s.clone(), now, x));
        }
        first
    }
    fn slide(&mut self, s: Slide, r: Rect, way: Way, x: f32, y: f32) {
        let v = match way {
            Way::Thick => (x - r.x - r.h / 2.0) / (r.w - r.h),
            Way::Line => (x - r.x) / r.w,
            Way::Around(was) => dial::turned(x - r.cx(), y - r.cy(), was),
            Way::Pull(from, up, was) => was + (x - from + up - y) / PULL,
            Way::Along(from, was) => was + (x - from) / r.w,
        };
        let v = v.clamp(0.0, 1.0);
        self.slide_to(&s, v);
        self.grab = Grab::Slide(s, r, if matches!(way, Way::Around(_)) { Way::Around(Some(v)) } else { way });
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        self.tip_slid(s);
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                let was = self.st.sound.clone();
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.sounds(was);
            }
            Slide::App(exe) => {
                let mut silent = false;
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    silent |= x.muted;
                    (x.volume, x.muted) = (v, x.muted && v == 0.0);
                }
                // Whoever turns it up wants to hear it, as with the volume of all.
                if silent && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::SessionMute(exe.clone(), false));
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.again |= topic::SOUND;
            }
            Slide::Music => self.set_music(smooth_core::mixer::Loud { volume: v, muted: v <= 0.0 }),
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.again |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Theme => self.wear((v * (smooth_core::theme::ALL.len() - 1) as f32).round() as usize, None),
            Slide::Tour(n) => {
                if let Some(l) = self.st.tour.as_mut().and_then(|t| t.levels.get_mut(*n)) {
                    *l = v;
                }
                self.again |= topic::VIEW;
            }
            Slide::Zoom => self.zoom((v * smooth_core::backdrop::CLOSEST.ln()).exp(), (0.5, 0.5)),
            Slide::Part(end) => {
                let Some((part, secs)) = self.st.backs.crop.as_ref().map(|c| (c.own.part, c.secs())) else { return };
                self.pull_part(*end, part, v * secs);
            }
            Slide::Tint => self.set(|c| c.look.clear(v)),
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        self.st.sliding = None;
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(to)) = (s, self.st.track.as_ref().map(|t| t.position)) {
            self.press_player(smooth_platform::media::Cmd::Seek(to));
        }
    }

    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    /// A widget of screen `n` hangs on the pointer, with its middle at `x`.
    fn take_up(&mut self, n: usize, i: Island, x: f32) {
        let first = self.shown.held.replace((i, x)).is_none_or(|h| h.0 != i);
        if first {
            self.shown.hand = Some(self.screens[n].m.id);
            self.st.held = self.st.arranging.is_some().then_some(i);
            self.near |= topic::PLACES;
        } else if self.screens[n].carry_on(&self.st, (i, x)).is_err() {
            // Whatever is wrong with the graphics device is found out while painting.
            self.dirty |= topic::PLACES;
        }
    }
    /// There is nothing in the hand any more.
    pub fn put_down(&mut self) {
        if self.shown.held.take().is_some() {
            self.dirty |= topic::PLACES;
        }
        self.think_of_joining(None);
        self.st.held = None;
        self.empty_hand();
    }
    /// How far a point is above or below the middle of a widget.
    fn off_the_bar(&self, n: usize, i: Island, y: f32) -> f32 {
        self.screens[n].island(i).map_or(0.0, |r| (y - r.cy()).abs())
    }
    /// Its middle is at `x` now, and the pointer as high as `y`. All it is joined with comes along.
    fn drag_island(&mut self, n: usize, i: Island, x: f32, y: f32) {
        self.take_up(n, i, x);
        self.still_arranging();
        let monitor = self.screens[n].m.id;
        let (arranging, off) = (self.st.arranges(monitor), self.off_the_bar(n, i, y));
        if arranging && off > join::PULL && self.st.row_on(monitor).is_joined(i) {
            self.arrange_row(monitor, |r| r.separate(i));
            if i == Island::Start {
                // Back among the apps there is nothing left to carry.
                self.put_down();
                self.grab = Grab::None;
                win::capture(None);
                return;
            }
        }
        let s = &self.screens[n];
        let moving = self.st.row_on(monitor).mates(i);
        let mut row: Vec<_> = s.bar.iter().filter(|b| !matches!(b.0, Island::Tools | Island::Parcel)).map(|b| Placed { kind: b.0, x: b.1.rect.x, w: b.1.rect.w }).collect();
        if !moving.contains(&Island::Apps) && !self.st.start_apart(monitor) {
            row.extend(self.origin(&What::Start, s.m.id).map(|r| Placed { kind: Island::Start, x: r.x, w: r.w }));
        }
        // The middle of all that is in the hand; where the pointer is in it does not matter.
        let edges = row.iter().filter(|p| moving.contains(&p.kind)).fold((f32::MAX, f32::MIN), |e, p| (e.0.min(p.x), e.1.max(p.x + p.w)));
        let was = s.island(i).map_or(x, |r| r.cx());
        let middle = if edges.0 < edges.1 { (edges.0 + edges.1) / 2.0 + x - was } else { x };
        if self.st.joining.is_some() && off <= join::NEAR && s.offered().is_some_and(|r| r.inset(-12.0, -60.0).contains(middle, y)) {
            return;
        }
        let over = join::over(&row, &moving, middle).filter(|_| arranging && off <= join::NEAR);
        self.think_of_joining(over.map(|to| (i, to)));
        if over.is_some() {
            // Whoever rests here does not want to pass.
            return;
        }
        let was = self.st.row_on(monitor).clone();
        // The groups are where they are when nothing is in the hand.
        let s = &self.screens[n];
        let rest: Vec<_> = s.resting().iter().map(|b| Placed { kind: b.0, x: b.1.x, w: b.1.w }).collect();
        let zone = was.zone_at(&rest, i, middle, (edges.1 - edges.0).max(0.0), s.ctx.w);
        let order = was.dropped(&row, i, middle, zone);
        if order != was.order || zone != was.zone(i) {
            let after = order.iter().rposition(|o| moving.contains(o)).map_or(vec![], |at| order[at + 1..].to_vec());
            self.arrange_row(monitor, |r| {
                if *r == was {
                    r.order.clone_from(&order);
                    r.stand(i, zone);
                } else {
                    // Another screen has other widgets: there it goes in front of the same one, in the same group.
                    r.stand(i, zone);
                    r.put_before(i, after.iter().copied().find(|o| r.has(*o) && r.zone(*o) == zone));
                }
            });
        }
    }
    /// One is over the other, or over none: it takes a moment before anything comes of it.
    fn think_of_joining(&mut self, pair: Option<(Island, Island)>) {
        if self.st.joining.take().is_some() {
            self.shown.tip = None;
            self.near |= topic::PLACES | topic::APPS;
        }
        if self.pair != pair {
            self.pair = pair;
            self.cancel(Tick::Join);
            if pair.is_some() {
                self.later(Tick::Join, join::DWELL);
            }
        }
    }
    /// It has rested there: show what letting go would make of the two.
    pub fn offer_to_join(&mut self) {
        let Some((who, to)) = self.pair.filter(|_| matches!(self.grab, Grab::Island(..))) else { return };
        let Some(n) = self.screens.iter().position(|s| self.st.arranges(s.m.id)) else { return };
        let row = self.st.row_on(self.screens[n].m.id);
        let at = |i: Island| row.order.iter().position(|o| *o == i);
        self.st.joining = Some((who, to, to == Island::Start || at(who) > at(to)));
        let (monitor, from) = (self.screens[n].m.id, self.screens[n].island(if to == Island::Start { Island::Apps } else { to }));
        let says = tr("Join with {}").replace("{}", crate::views::settings::island_name(to));
        self.shown.tip = Some(Panel { what: What::Tip(says), monitor, from: from.unwrap_or_default() });
        self.near |= topic::PLACES | topic::APPS;
    }

    /// The right edge of a widget is pulled, and this size is next to where it is.
    fn pull_edge(&mut self, n: usize, i: Island, to: Option<Width>) {
        self.still_arranging();
        let monitor = self.screens[n].m.id;
        self.shown.hand = Some(monitor);
        if let Some(to) = to.filter(|w| self.st.width_on(monitor, i) != *w) {
            self.arrange_row(monitor, |r| r.size(i, to));
        }
    }

    /// Do something with the gallery of the themes, wherever it is open.
    fn gallery<R>(&mut self, f: impl FnOnce(&mut crate::gallery::Gallery, &Cx, Option<&Veil>) -> R) -> Option<R> {
        let mut f = Some(f);
        self.screens.all_mut().find_map(|s| s.with(&self.st, self.motion, Slot::Sheet, |cx, s| s.page.gallery(|g, v| f.take().map(|f| f(g, cx, v))))??)
    }
    /// Another theme. The gallery sets out at once, with the `speed` of the hand if there was one, and everything else
    /// changes its colours as soon as it can.
    pub fn wear(&mut self, i: usize, speed: Option<f32>) {
        let Some(t) = smooth_core::theme::ALL.get(i) else { return };
        let _ = self.gallery(|g, cx, v| g.go(cx, i, speed, v));
        self.set(|c| c.look.wear(t.id));
        if self.st.tour.is_some_and(|t| t.at == smooth_core::tour::Moment::Style) && !self.pours_over() {
            self.later(Tick::Shows, crate::tour::PREPARES);
        }
    }
    /// The wheel to the side, or with Shift, over the gallery: one theme for every notch, and one for every swipe on a
    /// touchpad, which goes on sending for a while after the fingers have left it.
    fn aside_wheel(&mut self, h: isize, delta: i32, sx: i32, sy: i32) -> bool {
        let Some(n) = self.index(h) else { return false };
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        if let Some((slot, place)) = self.screens[n].hit(&self.st, x, y).filter(|h| self.has_row(n, h.0)) {
            return self.wheel_row(n, slot, place, delta as f32 / STEP_OF_WHEEL as f32, (x, y));
        }
        let on = |s: &crate::ui::Spot| matches!(s.act, Act::Slide(Slide::Theme) | Act::Wear(_));
        let Some((slot, Some(place))) = self.screens[n].hit(&self.st, x, y) else { return false };
        if !self.screens[n].spot(slot, place).is_some_and(|(s, _)| on(s)) {
            return false;
        }
        let (now, notch) = (Instant::now(), delta.abs() >= STEP_OF_WHEEL);
        let (mut sum, since, mut done) = self.pushed;
        if notch || now.saturating_duration_since(since) > Duration::from_millis(140) || sum.signum() * delta.signum() < 0 {
            (sum, done) = (0, false);
        }
        sum += delta;
        if !done && sum.abs() >= if notch { STEP_OF_WHEEL } else { STEP_OF_WHEEL / 2 } {
            done = true;
            let to = crate::gallery::now(&self.st.cfg.look) as i32 + sum.signum();
            if (0..smooth_core::theme::ALL.len() as i32).contains(&to) {
                self.wear(to as usize, None);
            }
        }
        self.pushed = (sum, now, done);
        true
    }

    fn list_open(&self) -> bool {
        matches!(self.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::Places(_))))
    }
    fn another_list(&self, a: &Act) -> bool {
        self.list_open() && matches!(a, Act::Open(w @ What::Menu(Menu::Places(_))) if self.shown.menu.as_ref().is_some_and(|m| m.what != *w))
    }
    fn wheel(&mut self, h: isize, delta: i32, sx: i32, sy: i32) {
        let Some(n) = self.index(h) else { return };
        if win::held(VK_SHIFT) && self.aside_wheel(h, -delta, sx, sy) {
            return;
        }
        if self.st.arranges(self.screens[n].m.id) {
            return;
        }
        if self.panel() == Some(&What::Switch) {
            // Towards oneself is on, as in any list. One notch is one window; a touchpad sends them in small parts.
            self.notches += delta;
            let steps = self.notches / STEP_OF_WHEEL;
            self.notches -= steps * STEP_OF_WHEEL;
            if steps != 0 {
                self.choose(-steps as isize);
            }
            return;
        }
        let (x, y) = self.screens[n].desktop_point(sx, sy);
        if self.screens.is_own(h) && self.settings_page() == Some(Page::Crop) {
            return self.crop_wheel(delta, x, y);
        }
        let Some((slot, place)) = self.screens[n].hit(&self.st, x, y) else { return };
        // The lines behind the list stay as they are.
        if self.list_open() && slot != Slot::Menu {
            return;
        }
        if self.turn_app(n, slot, place, delta) {
            return;
        }
        if self.turn_arrivals(n, slot, delta as f32 / STEP_OF_WHEEL as f32) {
            return;
        }
        if self.has_row(n, slot) {
            self.wheel_row(n, slot, place, -delta as f32 / STEP_OF_WHEEL as f32, (x, y));
            return;
        }
        if self.turn_music(n, slot, delta) {
            return;
        }
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Status | Island::System | Island::Trumpet)));
        if bar {
            let steps = self.turning.by(delta, Instant::now());
            if steps != 0 {
                self.volume(steps);
                self.tip_known(Tip::Volume);
            }
            return;
        }
        if self.wheel_talks(n, slot, x, delta) {
            return;
        }
        if self.calendar_wheel(n, slot, delta, x, y) {
            return;
        }
        // In a list the wheel is there to go on, and changes nothing by chance. Where all of the mixer can be seen there is nothing
        // to go on to, and in a longer one it is the line itself that is turned.
        let level = place.and_then(|p| match (&self.screens[n].spot(slot, p)?, p) {
            ((s, _), Place::Chrome(_)) if matches!(s.act, Act::MuteMusic) => Some((Act::Slide(Slide::Music), 0.0)),
            ((s, _), Place::Chrome(_)) if matches!(s.act, Act::Slide(Slide::Volume | Slide::Brightness(_) | Slide::Music)) => Some((s.act.clone(), s.value)),
            ((s, r), Place::Body(_)) if matches!(s.act, Act::Slide(Slide::App(_))) => {
                let line = s.run?.offset(r.x - s.r.x, 0.0);
                let all = self.screens[n].surface(slot)?.page.fits();
                (all || (x - line.cx()).abs() < line.w / 2.0 + BESIDE).then(|| (s.act.clone(), s.value))
            }
            _ => None,
        });
        if let Some((Act::Slide(s), v)) = level {
            // One that is muted shows nothing, and goes on from where it was.
            let v = if s == Slide::Volume { self.st.sound.volume } else { v };
            let steps = self.turning.by(delta, Instant::now());
            if s == Slide::Music {
                // Muted it stays so if it is turned down.
                if let Some(t) = self.st.tuned().filter(|_| steps != 0 && matches!(self.grab, Grab::None)) {
                    self.set_music(t.loud.turned(steps));
                }
                return;
            }
            if steps != 0 && matches!(self.grab, Grab::None) {
                self.slide_to(&s, (((v * 100.0).round() + steps as f32) / 100.0).clamp(0.0, 1.0));
            }
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            let by = win::travel(delta, win::wheel_lines(), NOTCH, s.page.view());
            s.page.scroll(cx, &what, by)
        });
        self.words_by_hand();
        self.fetch_emojis();
        // Covers came into view, or the end of what was fetched did.
        if slot != Slot::Menu && self.panel() == Some(&What::Player) && (self.st.more.get() || !self.st.wanted.borrow().is_empty()) {
            self.dirty |= topic::SONGS;
        }
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        let was = self.st.sound.clone();
        self.st.sound.volume = (was.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        self.st.sound.muted &= steps <= 0;
        self.sounds(was);
        self.volume_shown();
    }
    /// How loud it is stands on the bar for a moment.
    pub fn volume_shown(&mut self) {
        let there = self.st.volume_shown();
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        // Held down, a key does that thirty times a second. The bar makes room for it once.
        if there {
            self.again |= topic::SOUND;
        } else {
            self.dirty |= topic::SOUND | topic::PILL;
        }
    }

    // Text.

    /// The field that has the caret when nothing else does.
    pub fn home_field(&self) -> Option<Field> {
        if self.writes() {
            return Some(Field::Caption);
        }
        if self.in_window() {
            return None;
        }
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            What::Player if self.st.web_guide.is_none() => self.song_field(),
            What::Chat => Some(Field::Chat),
            What::Mail => match self.st.guide.as_ref()?.step {
                Step::Address => Some(Field::MailUser),
                Step::AppPassword => Some(Field::MailPassword),
                _ => None,
            },
            What::Widget(Island::Spaces) if self.st.naming.is_some() => Some(Field::Space),
            What::Home if (self.st.cal.big || self.st.cal.chosen) && self.st.cal.open.is_none() => Some(Field::Add),
            What::Widget(Island::Trumpet) if self.st.trumpet.naming => Some(Field::Preset),
            _ => None,
        }
    }
    fn composing(&self) -> bool {
        self.st.field.and_then(|f| self.st.drafts.get(&f)).is_some_and(TextBox::composing)
    }
    fn cancel_ime(&mut self) {
        if let Some(f) = self.st.field {
            if let Some(t) = self.st.drafts.get_mut(&f) {
                if t.preedit.take().is_some() {
                    self.dirty |= topic::EDIT;
                }
            }
        }
        if let Some((n, _)) = self.front() {
            win::cancel_ime(self.screens[n].input);
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.cancel_ime();
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_insert_with(|| f.blank());
        }
        self.dirty |= topic::EDIT;
    }
    /// A point of the screen on the page of a conversation, if there is one in that slot.
    fn on_sheet(&self, n: usize, slot: Slot, x: f32, y: f32, anywhere: bool) -> Option<(f32, f32)> {
        let s = self.screens[n].surface(slot).filter(|s| s.what == What::Chat)?;
        s.page.in_speech(x - s.rect.x, y - s.rect.y, anywhere)
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, y: f32, select: bool) {
        if self.composing() {
            self.cancel_ime();
        }
        let Some((left, top, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, r.y + s.rect.y, q))) else { return };
        if f == Field::Chat {
            return self.chat_caret(x - left, y - top, select);
        }
        if f.tall() {
            return self.tall_caret(n, slot, f, (x - left, y - top), select);
        }
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f.secret() { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    pub fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        if ctrl && k == VK_V {
            // It says so itself when something has come.
            self.paste_in(f);
            return false;
        }
        let t = self.st.drafts.entry(f).or_default();
        let before = (!f.secret()).then(|| t.text.clone());
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl && !f.secret() => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() {
                    clipboard::write(host, clipboard::Clip::Text(s)).soon();
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        before.is_none_or(|value| self.st.drafts[&f].text != value)
    }
    pub fn ime(&mut self, ime: win::Ime) {
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        match ime {
            win::Ime::Preedit(s, cursor) => {
                self.st.drafts.entry(f).or_default().set_preedit(&s, cursor);
                self.dirty |= topic::EDIT;
            }
            win::Ime::Commit(s) => {
                let changed = !s.is_empty();
                self.st.drafts.entry(f).or_default().commit_preedit(&s);
                self.dirty |= topic::EDIT;
                if changed {
                    self.edited(f);
                }
            }
            win::Ime::End => {
                if let Some(t) = self.st.drafts.get_mut(&f) {
                    if t.preedit.take().is_some() {
                        self.dirty |= topic::EDIT;
                    }
                }
            }
        }
    }
    pub fn typed(&mut self, c: char) {
        if self.key_used || c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return self.menu_letter(c);
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return self.letter(c) };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// Where nothing can be written a letter presses the place it stands at.
    fn letter(&mut self, c: char) {
        let Some((n, slot)) = self.front() else { return };
        let is = |k: char| k.to_lowercase().eq(c.to_lowercase());
        let Some(p) = self.screens[n].surface(slot).and_then(|s| s.page.out.keys.iter().find(|k| is(k.0))).map(|k| Place::Chrome(k.1)) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        self.act(s.act.clone(), At { monitor: self.screens[n].m.id, slot, from: s.from(r), x: r.x, y: r.bottom() });
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::MailUser | Field::MailServer | Field::MailPort | Field::MailPassword => self.mail_typed(f),
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.st.settled = false;
                let first = self.st.tall == 0.0;
                self.st.tall = if self.st.results.is_empty() { 0.0 } else { self.st.tall.max(crate::views::start::tall(&self.st)) };
                if first && self.st.tall > 0.0 && self.st.cfg.search.files {
                    crate::jobs::near(&self.link, self.st.cfg.search.recent);
                }
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Song => self.song_typed(),
            Field::Lists => self.lists_typed(),
            Field::ChatFind => self.talks_typed(),
            Field::Chat => self.st.chat.typed = Some(Instant::now()),
            Field::ClaudeKey | Field::ChatGptKey | Field::GeminiKey => {
                if self.st.chat.bad.take().is_some() {
                    self.dirty |= topic::VIEW;
                }
            }
            Field::SpotifyId => {
                if self.st.music.guide.as_mut().and_then(|g| g.trouble.take()).is_some() {
                    self.dirty |= topic::VIEW;
                }
            }
            Field::DiscordId => {
                if self.st.company.guide.as_mut().and_then(|g| g.trouble.take()).is_some() {
                    self.dirty |= topic::VIEW;
                }
            }
            Field::Clips => {
                (self.st.settled, self.st.steering) = (false, false);
                self.first_clip();
            }
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        self.key_used = false;
        if self.composing() {
            return;
        }
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if k == VK_ESCAPE && self.st.arranging.is_some() && self.shown.menu.is_none() {
            if matches!(self.grab, Grab::Island(..) | Grab::Edge(..)) {
                // First only what is in the hand: it goes back to where it was taken from.
                win::capture(None);
                self.let_go();
                if let Some(was) = self.untouched.take() {
                    self.set(|c| c.bar = was);
                }
                return;
            }
            return self.end_arrange(true);
        }
        if k == VK_ESCAPE && self.st.toolbox.open.is_some() && self.shown.menu.is_none() {
            return self.fold_tools(true);
        }
        if self.st.guise.is_some() && self.shown.menu.is_none() {
            // Letters are letters while somebody writes on a picture.
            self.key_used = !self.writes();
            if self.writes() {
                return self.caption_key(k, ctrl, shift);
            }
            self.guise_key(k, ctrl, shift);
            return;
        }
        let own = self.in_window();
        if self.walking && self.shown.panel.is_none() && self.shown.menu.is_none() {
            return self.bar_key(k, shift);
        }
        if !own && self.shown.panel.is_none() && self.shown.menu.is_none() {
            return;
        }
        if self.staying && self.shown.menu.is_none() {
            return self.stay_key(k, shift);
        }
        let menu = self.shown.menu.is_some();
        let searching = !own && self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => {
                if self.led.is_none() {
                    return self.leave_menu();
                }
                self.close_menu();
                return self.lead_back();
            }
            _ if own && !menu && self.crop_key(k, ctrl, shift) => return,
            // It leaves what one is in, and never closes the window.
            VK_ESCAPE if own => {
                match self.st.field {
                    Some(_) => self.set_field(None),
                    None => self.show_focus(None),
                }
                return;
            }
            _ if !own && !menu && self.notes_key(k) => return,
            _ if !own && !menu && !ctrl && (self.asking_key(k, self.focus.is_some()) || self.tour_key(k, self.focus.is_some())) => return,
            _ if !own && self.calendar_key(k, ctrl) => return,
            _ if !own && !menu && self.list_key(k, ctrl) => return,
            _ if !own && self.pins_key(k, ctrl, shift, win::held(VK_MENU)) => {
                self.key_used = true;
                return;
            }
            _ if !menu && (k == VK_F5 || ctrl && k == VK_R) && self.shows_inbox() => return self.post(crate::post::Post::Refresh),
            _ if !own && self.words_key(k) => return,
            _ if !own && self.songs_key(k, ctrl, shift) => return,
            _ if !own && self.chat_key(k, ctrl, shift) => return,
            // What is selected is given up first.
            VK_ESCAPE if !own && self.panel() == Some(&What::Clips) && !self.st.picked.is_empty() => return self.unpick(),
            VK_ESCAPE if !own && self.guide_open() => return self.tubing(Tubing::Leave),
            VK_ESCAPE if !own && self.look_away() => return,
            VK_ESCAPE if !own && self.fold_devices() => return,
            VK_ESCAPE if !own && self.fold_mixer() => return,
            VK_ESCAPE if !own && self.st.naming.is_some() => return self.space(crate::spaces::Spacing::Cancel),
            VK_ESCAPE => {
                match self.st.field {
                    // Out of a mail, back to the list.
                    None if self.panel() == Some(&What::Mail) && self.st.post.open.is_some() => self.post(crate::post::Post::Back),
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Clips | Field::Song | Field::Lists) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => {
                // What a key was used for is not written as well.
                self.key_used = true;
                return;
            }
            VK_TAB | VK_F6 => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.st.settled = true;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN | VK_UP | VK_DOWN | VK_HOME | VK_END if self.tall_key(k, ctrl, shift) => return,
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        self.chose(&h);
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_) | Act::Tool(_, true))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => {
                self.key_used = true;
                return self.press_focus(false);
            }
            VK_DELETE if self.on_cross() => return self.press_focus(false),
            // It asks, as the right button does.
            VK_DELETE if self.on_preset() => return self.press_focus(true),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// While the bar is something else all keys are for that.
    fn guise_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        let Some((monitor, g)) = self.st.guise else { return };
        match k {
            VK_ESCAPE if g == Guise::Edit && self.step_out() => {}
            VK_ESCAPE if matches!(g, Guise::Dictate(_)) => self.speak(Speak::Cancel, monitor),
            VK_ESCAPE => self.shoot(Shooting::Cancel, monitor),
            VK_TAB | VK_F6 => self.step(if shift { -1 } else { 1 }),
            VK_LEFT => self.step(-1),
            VK_RIGHT => self.step(1),
            // What is chosen already is taken by choosing it once more.
            VK_RETURN if g == Guise::Pick && self.on_aim() => self.shoot_by_keys(),
            VK_RETURN | VK_SPACE if self.focus.is_some() => self.press_focus(false),
            VK_RETURN if g == Guise::Edit => self.shoot(Shooting::Keep, monitor),
            VK_Z if ctrl && !shift && g == Guise::Edit => self.shoot(Shooting::Undo, monitor),
            VK_Y | VK_Z if ctrl && g == Guise::Edit => self.shoot(Shooting::Redo, monitor),
            VK_DELETE | VK_BACK if g == Guise::Edit => self.shoot(Shooting::Delete, monitor),
            _ => {}
        }
    }
    /// The keys are nowhere yet, or on what is to be taken anyway.
    fn on_aim(&self) -> bool {
        let Some((win, slot, place)) = self.focus else { return true };
        let spot = self.index(win).and_then(|n| self.screens[n].spot(slot, place));
        spot.is_some_and(|(s, _)| matches!(s.act, Act::Shoot(Shooting::Aim(a)) if a == self.st.shoot.aim))
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        if let Some(s) = self.screens.own.as_ref().filter(|_| self.in_window()) {
            return At { monitor: s.m.id, slot: Slot::Sheet, from: Rect::default(), x: 0.0, y: 0.0 };
        }
        let monitor = self.st.guise.map(|g| g.0).or(self.shown.panel.as_ref().map(|p| p.monitor)).unwrap_or(self.st.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Status)).unwrap_or_default();
        let slot = if matches!(self.panel(), Some(What::Welcome(_))) { Slot::Table } else { Slot::Pop };
        At { monitor, slot, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        // The switcher is used with the keys, but does not have the keyboard.
        if self.in_window() && self.shown.menu.is_none() && !matches!(self.panel(), Some(What::Switch)) {
            return Some((self.screens.len(), Slot::Sheet));
        }
        if let Some((m, _)) = self.st.guise.filter(|_| self.shown.menu.is_none()) {
            return self.screens.iter().position(|s| s.m.id == m).map(|n| (n, Slot::Guise));
        }
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop, Slot::Table].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, p.monitor, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<Place> = s.page.order().into_iter().filter(|p| s.page.spot(*p).is_none_or(|s| s.role != Role::Text)).collect();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter(|p| s.page.spot(*p).is_none_or(|s| s.role != Role::Text)).filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    pub fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        let moved = std::mem::replace(&mut self.focus, f) != f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                if matches!(p, Place::Body(_)) {
                    self.words_by_hand();
                }
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
                // Without a pointer the buttons come as well, or nothing could reach them.
                if moved && self.wide_song(f.map(|(w, s, p)| (w, s, Some(p)))) {
                    self.show_controls(n, slot);
                }
            }
        }
        self.look_over();
        crate::uia::focused(self);
    }
    fn on_preset(&self) -> bool {
        let spot = self.focus.and_then(|(w, slot, p)| self.screens[self.index(w)?].spot(slot, p));
        spot.is_some_and(|(s, _)| matches!(s.alt, Act::Open(What::Menu(Menu::Preset(_)))))
    }
    /// Out of a menu of the mixer, back to what led to it.
    pub fn lead_back(&mut self) {
        let Some(((w, slot, was), what)) = self.led.take().filter(|_| self.shown.menu.is_none()) else { return };
        let Some(n) = self.index(w) else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let leads = |a: &Act| matches!(a, Act::Open(w) if *w == what);
        // More than one may lead to the same menu: the very one first.
        let to = std::iter::once(was).chain(s.page.order()).find(|p| s.page.spot(*p).is_some_and(|s| s.role != Role::Text && (leads(&s.act) || leads(&s.alt))));
        if let Some(p) = to {
            self.focus_on(n, slot, p);
        }
    }
    pub fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let from = s.from(r);
        let act = match s.alt {
            Act::None if menu && self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar(self.widget(n, slot)))),
            alt if menu => alt,
            _ => s.act,
        };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from, x, y });
        if slot == Slot::Menu {
            if self.walking {
                // What was chosen has the say now, and not the bar the menu was opened from.
                self.led = None;
            }
            self.lead_back();
        }
    }
    /// Arrow keys on a slider change it.
    pub fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        // The themes are steps, and the page may still be on the last one.
        let v = if let Slide::Part(_) = s {
            // A quarter of a second, however long the film is.
            v + by.signum() * 0.25 / self.st.backs.crop.as_ref().map_or(1.0, |c| c.secs()).max(0.25)
        } else if s == Slide::Theme {
            let last = (smooth_core::theme::ALL.len() - 1) as f32;
            (crate::gallery::now(&self.st.cfg.look) as f32 + by.signum()) / last
        } else {
            v + by
        };
        self.slide_to(&s, v.clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        self.keep_focus();
        self.keep_line();
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.all_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if self.focus_pin() {
        } else if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some(list) = std::mem::take(&mut self.focus_list) {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| s.page.order().into_iter().find(|p| s.page.spot(*p).is_some_and(|s| matches!(s.act, Act::Unfold(x) if x == list))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if std::mem::take(&mut self.focus_mail) && (self.in_window() && matches!(self.settings_page(), Some(Page::Music | Page::Bar)) || self.panel() == Some(&What::Mail)) {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| {
                    s.page
                        .order()
                        .into_iter()
                        .find(|p| s.page.spot(*p).is_some_and(|s| crate::views::mail::leads_on(&s.act) || crate::views::connect::leads_on(&s.act) || crate::views::company::leads_on(&s.act)))
                });
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        self.set_words();
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32 - s.input_bounds.0, r.y as i32 - s.input_bounds.1, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What, any: bool| {
            let here = a.here();
            let open = a.shown.panel.as_ref().filter(|_| !a.soft).map(|p| (&p.what, p.monitor));
            match answer(open, &w, here, any) {
                Answer::Close => a.close(true),
                Answer::Open => a.open(w, Some(here), None),
                Answer::Move => {
                    // The keyboard goes back to the same window as before.
                    let before = a.before;
                    a.close(false);
                    a.before = before;
                    a.open(w, Some(here), None)
                }
            }
        };
        match k {
            Key::Win => toggle(self, What::Start, true),
            Key::Search => toggle(self, What::Start, false),
            Key::Clips => toggle(self, What::Clips, false),
            Key::Chat => toggle(self, What::Chat, false),
            Key::Sound => toggle(self, What::Quick(Quick::Sound), false),
            Key::Quick => toggle(self, What::Quick(Quick::Main), false),
            Key::Notifications => {
                toggle(self, What::Notes, false);
            }
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::Tools => self.tools_key(),
            Key::Snip => self.snip_by_key(),
            Key::Space(n) => self.space_key(n),
            Key::App(n, with) => self.numbered(n, with),
            Key::Bar(back) => self.onto_bar(back),
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.dirty |= topic::SOUND;
                self.volume_shown();
            }
            Key::Alt => self.get_ready(),
            Key::Stay(back) => self.windows_stay(back),
            // Alt was pressed again while they stayed: from now on it decides.
            Key::Switch { back, .. } if self.staying => {
                self.staying = false;
                self.choose(if back { -1 } else { 1 });
            }
            Key::Switch { back, new } if new || self.st.switch_at.is_none() => self.start_switch(back),
            Key::Switch { back, .. } => {
                self.choose(if back { -1 } else { 1 });
                // Whoever presses it twice is looking for something, and does not wait for it.
                if self.waiting(Tick::Switcher) {
                    self.cancel(Tick::Switcher);
                    self.open_switcher();
                }
            }
            Key::Language => self.look_at_keyboard(),
            Key::Native(k, shift) => self.native(VIRTUAL_KEY(k), shift),
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchCancel => self.end_switch(true),
            Key::Leave => self.speak(Speak::Cancel, self.st.monitor),
            Key::SwitchDone => {
                let to = self.window_chosen();
                self.end_switch(to.is_none());
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    /// What Windows does with Win and a letter. Only asked for when Windows did not get to see the keys.
    pub fn native(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let program = match k {
            VK_L => return util::session::lock(),
            VK_UP | VK_DOWN => return wins::resize(wins::foreground(), k == VK_UP),
            VK_S if shift => "ms-screenclip:",
            VK_G => "ms-gamebar:",
            VK_I => "ms-settings:",
            VK_P => "DisplaySwitch.exe",
            VK_E => "explorer.exe",
            VK_R => {
                self.close(false);
                return util::thread("run", || {
                    taskbar::run_dialog();
                });
            }
            VK_D | VK_M => return self.show_desktop(),
            _ => return,
        };
        self.close(false);
        util::thread("open", move || {
            util::run(program, "", false);
        });
    }
    pub fn choose(&mut self, by: isize) {
        self.select(smooth_core::switch::step(self.st.switch.len(), self.st.selected, by));
    }
    /// To the picture above or below.
    fn next_row(&mut self, down: bool) {
        let screen = self.shown.panel.as_ref().filter(|p| p.what == What::Switch).and_then(|p| self.screen(p.monitor));
        match screen.map(|s| crate::views::overview::plan(&self.st, s.ctx).beside(self.st.selected, down)) {
            Some(at) => self.select(at),
            None => self.choose(if down { 1 } else { -1 }),
        }
    }
    fn select(&mut self, at: usize) {
        self.st.selected = at;
        self.choices = self.choices.wrapping_add(1);
        // Before anything shows there is nothing to paint, and the release of Alt would have to wait for it.
        self.switching |= self.panel() == Some(&What::Switch);
    }
    /// The windows of Alt+Tab, the last used one first and the one in use at the end, and which of them is chosen first.
    fn gather(&mut self, back: bool) -> (Vec<isize>, usize) {
        let all: Vec<&wins::Win> = self.st.wins.iter().chain(self.st.far.iter().map(|f| &f.0)).collect();
        let open: Vec<isize> = all.iter().map(|w| w.hwnd).collect();
        let front = in_front().into_iter().find(|h| open.contains(h));
        let on = self.st.switch_at.filter(|_| self.st.switch_here());
        let here = |h: isize| on.is_none_or(|m| all.iter().any(|w| w.hwnd == h && w.monitor == m));
        let found = smooth_core::switch::begin(self.recent.order(&open, front), front, back, here);
        self.st.shapes = all.iter().map(|w| (w.hwnd, w.size)).collect();
        found
    }
    fn list_windows(&mut self) {
        self.st.far = self.lister.far();
        self.windows();
    }
    /// The screen one is on: that of the window in front, or that of the pointer if there is none. It may be one without a bar.
    fn switch_home(&self) -> isize {
        let of = |h: isize| self.st.wins.iter().find(|w| w.hwnd == h && !w.minimized).map(|w| w.monitor);
        in_front().into_iter().find_map(of).unwrap_or_else(|| {
            let (x, y) = util::cursor();
            let m = util::monitor_at(x, y);
            if self.st.plugs.iter().any(|p| p.monitor == m) {
                m
            } else {
                self.here()
            }
        })
    }
    /// Where the windows are shown: there, unless nothing of ours is on that screen.
    fn switch_place(&self) -> isize {
        self.st.switch_at.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| self.here())
    }
    /// Alt is down. If Tab follows, all of it is painted already.
    fn get_ready(&mut self) {
        self.st.closing.calm = false;
        if self.shown.panel.is_some() || self.st.cfg.general.alt_tab != AltTab::Bar || self.game || !self.visible {
            return;
        }
        self.list_windows();
        let chosen = self.st.selected;
        self.st.switch_at = Some(self.switch_home());
        (self.st.switch, self.st.selected) = self.gather(false);
        let home = self.switch_place();
        let tip = self.tip_ahead();
        if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == home) {
            // Without it the row comes a little later, and says then what is wrong.
            let _ = s.ready(&self.st, self.motion);
        }
        self.st.tip = tip;
        self.fetch_icons();
        self.st.switch.clear();
        self.st.switch_at = None;
        self.st.selected = chosen;
        self.readied = Some(Instant::now());
        self.after(Tick::Trim, 60_000);
    }
    pub fn start_switch(&mut self, back: bool) {
        self.st.closing.calm = false;
        // A moment ago they were the same.
        if self.readied.take().is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.list_windows();
        }
        let at;
        self.st.switch_at = Some(self.switch_home());
        (self.st.switch, at) = self.gather(back);
        self.notches = 0;
        self.select(at);
        if self.panel() != Some(&What::Switch) {
            self.later(Tick::Switcher, smooth_core::switch::HOLD);
        }
    }
    pub fn open_switcher(&mut self) {
        if !keys::SWITCHING.load(Relaxed) && !self.staying {
            return;
        }
        let alone = self.alone();
        let dirty = self.dirty;
        self.open(What::Switch, Some(self.switch_place()), None);
        self.only_that(alone, dirty);
    }
    /// Nothing else is open that would have to go, or be painted, for the windows of Alt+Tab.
    pub fn alone(&self) -> bool {
        let s = &self.shown;
        s.menu.is_none() && s.tip.is_none() && s.panel.as_ref().is_none_or(|p| p.what == What::Switch) && self.st.arranging.is_none()
    }
    /// They came or went. If they are `alone` in that, the rest of the bar has nothing new to say: `dirty` is what it had before.
    pub fn only_that(&mut self, alone: bool, dirty: u32) {
        self.switching = true;
        if alone {
            self.dirty = dirty;
            self.aside();
        }
    }
    pub fn end_switch(&mut self, back: bool) {
        if self.panel() == Some(&What::Switch) {
            self.close(back);
        } else {
            self.clear_switch();
        }
    }
    pub fn clear_switch(&mut self) {
        self.cancel(Tick::Switcher);
        self.end_partings();
        self.staying = false;
        self.st.switch.clear();
        self.st.switch_at = None;
        self.st.shapes.clear();
        self.st.far.clear();
        self.readied = None;
    }
    pub fn switch_key(&mut self, k: VIRTUAL_KEY) {
        match k {
            VK_LEFT => self.choose(-1),
            VK_RIGHT => self.choose(1),
            VK_UP | VK_DOWN => self.next_row(k == VK_DOWN),
            VK_HOME => self.select(0),
            VK_END => self.select(self.st.switch.len().saturating_sub(1)),
            // W is where the left hand is while it holds Alt, and closes what one sees in most programs.
            VK_DELETE | VK_W => {
                if let Some(h) = self.window_chosen().filter(|_| self.panel() == Some(&What::Switch)) {
                    self.close_in_switch(h, crate::parting::How::Key);
                }
            }
            _ => {}
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.leave_window();
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            let front = wins::foreground();
            if !self.screens.iter().any(|s| s.input == front) {
                self.before = front;
            }
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        if self.screens.is_own(h) {
            let over = at.is_some() && self.takes_backs(h);
            if std::mem::replace(&mut self.st.backs.over, over) != over {
                self.dirty |= topic::VIEW;
            }
            return;
        }
        match at {
            Some((sx, sy)) => {
                self.last = (sx, sy);
                self.at_the_edge(n);
                let (x, y) = self.screens[n].desktop_point(sx, sy);
                // The stash takes it, and opens from the clock to say so.
                let on_clock = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Status), _)));
                if on_clock && self.shown.panel.is_none() {
                    let m = self.screens[n].m.id;
                    if let Some(r) = self.origin(&What::Clips, m) {
                        self.open_soft(What::Clips, m, r);
                        self.list_clips();
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
        if self.screens.is_own(h) {
            self.st.backs.over = false;
            self.dirty |= topic::VIEW;
            if self.takes_backs(h) {
                self.bring_backs(files);
            }
            return;
        }
        if self.chat_shown() && self.chat_dropped(&files, text.as_deref()) {
            return;
        }
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => {
                if self.screens.is_own(h) {
                    self.show_window();
                }
                self.focus_on(n, slot, place)
            }
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                if self.screens.is_own(h) {
                    self.window_field(*f);
                } else {
                    self.set_field(Some(*f));
                }
                let mut to = f.blank();
                to.insert(&t);
                self.st.drafts.insert(*f, to);
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act.clone(), At { monitor: self.screens[n].m.id, slot, from: s.from(r), x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

/// What a pointer on this place wants to know about. `chosen`: what the keyboard has just gone to.
pub fn aim(s: &Spot, chosen: Option<Over>) -> Aim<Over> {
    match (&s.over, s.zone) {
        (Some(o), _) => Aim::At(o.clone()),
        (None, Zone::Offers) => chosen.map_or(Aim::Between, Aim::At),
        _ => Aim::Away,
    }
}
/// The window in front, and the one it belongs to.
fn in_front() -> [isize; 2] {
    #[cfg(test)]
    if let Some(h) = crate::bench::FRONT.get() {
        return [h, 0];
    }
    let h = wins::foreground();
    [h, wins::root_owner(h)]
}
fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

/// What a key for a panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Open,
    Close,
    /// What is open is on another screen than the pointer.
    Move,
}
/// `open`: the panel that is open and its screen. `any`: the key closes every panel, not only its own.
fn answer(open: Option<(&What, isize)>, key: &What, here: isize, any: bool) -> Answer {
    match open {
        Some((w, _)) if !any && w != key => Answer::Open,
        Some((_, screen)) if screen == here => Answer::Close,
        Some(_) => Answer::Move,
        None => Answer::Open,
    }
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn a_key_opens_its_panel_where_the_pointer_is() {
        let (start, home, clips) = (What::Start, What::Home, What::Clips);
        assert_eq!(answer(None, &start, 1, true), Answer::Open);
        assert_eq!(answer(Some((&start, 1)), &start, 1, true), Answer::Close);
        assert_eq!(answer(Some((&start, 1)), &start, 2, true), Answer::Move);
        // The Windows key closes whatever is open, but only on its own screen.
        assert_eq!(answer(Some((&home, 1)), &start, 1, true), Answer::Close);
        assert_eq!(answer(Some((&home, 1)), &start, 2, true), Answer::Move);
        assert_eq!(answer(Some((&start, 1)), &clips, 1, false), Answer::Open);
        assert_eq!(answer(Some((&clips, 1)), &clips, 2, false), Answer::Move);
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
