// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What the bar and its menus do for those who leave the mouse alone.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::Slot;
use crate::state::*;
use crate::surface::Place;
use crate::ui::Role;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::Rect;
use smooth_platform::keys::With;
use smooth_platform::wins;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// A place on the bar: in which widget, which one there, and where on the screen.
type Stop = (Island, Place, Rect);

impl App {
    /// Close what is open for something else that a key asks for. The keyboard goes back to the same window, only later.
    fn make_room(&mut self) {
        let before = self.before;
        self.end_arrange(false);
        self.close(false);
        self.close_menu();
        self.before = before;
    }
    /// Win+X: the same as the right button on Start, and once more to be rid of it.
    pub fn tools_key(&mut self) {
        let (here, tools) = (self.here(), What::Menu(Menu::Tools));
        if self.shown.menu.as_ref().is_some_and(|m| m.what == tools && m.monitor == here) {
            return self.leave_menu();
        }
        self.make_room();
        let r = self.origin(&What::Start, here).unwrap_or_default();
        self.open_menu(tools, here, r.cx(), r.cy());
    }
    /// Win and a number. Counted along the bar of the main screen, whatever the others show.
    pub fn numbered(&mut self, n: usize, with: With) {
        let at = At { monitor: self.st.main, ..self.keyboard() };
        let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) else { return };
        let act = match with {
            With::None => Act::App(id),
            With::Shift => Act::NewWindow(id),
            With::Admin => Act::Admin(id),
            With::Ctrl => crate::frames::last_window(&self.st, id, at.monitor),
            With::Alt => {
                let r = self.stops(at.monitor).into_iter().find(|s| self.act_of(at.monitor, s).is_some_and(|a| matches!(a, Act::App(x) if *x == id))).map(|s| s.2);
                let r = r.or_else(|| self.screen(at.monitor)?.island(Island::Apps)).unwrap_or(at.from);
                self.make_room();
                return self.open_menu(What::Menu(Menu::App(id)), at.monitor, r.x, r.bottom());
            }
        };
        self.act(act, at);
    }

    // Along the bar.

    /// Everything on the bar of that screen that can be pressed, from left to right.
    fn stops(&self, monitor: isize) -> Vec<Stop> {
        let Some(s) = self.screen(monitor) else { return vec![] };
        let mut out: Vec<Stop> = vec![];
        for (i, _) in s.resting().iter().filter(|r| s.shows(r.0)) {
            let Some(f) = s.surface(Slot::Bar(*i)) else { continue };
            let can = |p: &Place| f.page.spot(*p).is_some_and(|s| s.role != Role::Text && !s.off && !matches!(s.act, Act::None));
            out.extend(f.page.order().into_iter().filter(can).filter_map(|p| Some((*i, p, s.spot(Slot::Bar(*i), p)?.1))));
        }
        out.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
        out
    }
    fn act_of(&self, monitor: isize, s: &Stop) -> Option<&Act> {
        Some(&self.screen(monitor)?.spot(Slot::Bar(s.0), s.1)?.0.act)
    }
    /// Which of them has the keyboard.
    fn stop(&self, all: &[Stop]) -> Option<usize> {
        let (_, Slot::Bar(i), p) = self.focus? else { return None };
        all.iter().position(|s| (s.0, s.1) == (i, p))
    }
    /// Win+T: to the first app on the bar, and pressed again to the next one.
    pub fn onto_bar(&mut self, back: bool) {
        let on = self.walking && self.shown.panel.is_none() && self.shown.menu.is_none();
        if !on {
            self.drawing_waits();
            self.make_room();
            // Not from a window of ours that is open beside the bar either.
            self.leave_window();
            self.end_controls();
            self.st.monitor = self.here();
            self.walking = true;
            self.take_keyboard(self.st.monitor);
            self.aside();
        }
        let all = self.stops(self.st.monitor);
        let apps: Vec<usize> = (0..all.len()).filter(|n| matches!(self.act_of(self.st.monitor, &all[*n]), Some(Act::App(_)))).collect();
        let now = self.stop(&all).filter(|_| on).and_then(|n| apps.iter().position(|a| *a == n));
        let next = match (now, back) {
            (Some(n), false) => (n + 1) % apps.len(),
            (Some(n), true) => (n + apps.len() - 1) % apps.len(),
            (None, false) => 0,
            (None, true) => apps.len().saturating_sub(1),
        };
        // With no app on it there is something else, at least the clock.
        if let Some(s) = apps.get(next).map(|n| all[*n]).or(all.first().copied()) {
            self.stand_on(s);
        }
    }
    fn stand_on(&mut self, s: Stop) {
        let Some(n) = self.screens.of_monitor(self.st.monitor) else { return };
        self.hide_tip();
        self.focus_on(n, Slot::Bar(s.0), s.1);
        // What the pointer would be told, those who see the frame want to know as well.
        let tip = self.screens[n].spot(Slot::Bar(s.0), s.1).and_then(|(s, _)| s.tip.clone()).filter(|t| !t.is_empty());
        if let Some(t) = tip {
            self.shown.tip = Some(crate::overlay::Panel { what: What::Tip(t), monitor: self.st.monitor, from: s.2 });
        }
        self.dirty |= topic::PLACES;
    }
    /// The keyboard leaves the bar. `back`: to the window that had it before.
    pub fn leave_bar(&mut self, back: bool) {
        if !std::mem::take(&mut self.walking) {
            return;
        }
        self.show_focus(None);
        self.hide_tip();
        self.led = None;
        if back {
            self.return_keyboard();
            self.before = 0;
        }
        self.dirty |= topic::PLACES;
    }
    /// A key while the keyboard is on the bar.
    pub fn bar_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let all = self.stops(self.st.monitor);
        let now = self.stop(&all);
        let n = all.len();
        let to = |i: usize| all.get(i).copied();
        let next = match k {
            VK_ESCAPE => return self.leave_bar(true),
            _ if n == 0 => return,
            VK_RIGHT => to(now.map_or(0, |i| (i + 1) % n)),
            VK_LEFT => to(now.map_or(n - 1, |i| (i + n - 1) % n)),
            VK_HOME => to(0),
            VK_END => to(n - 1),
            // From widget to widget.
            VK_TAB | VK_F6 => {
                let mut each: Vec<usize> = (0..n).collect();
                each.dedup_by_key(|i| all[*i].0);
                let at = now.and_then(|i| each.iter().rposition(|e| *e <= i));
                let m = each.len();
                to(each[match (at, shift) {
                    (None, _) => 0,
                    (Some(a), false) => (a + 1) % m,
                    (Some(a), true) => (a + m - 1) % m,
                }])
            }
            VK_UP | VK_DOWN => {
                let Some(s) = now.map(|i| all[i]) else { return };
                if self.nudge(if k == VK_UP { 0.05 } else { -0.05 }) {
                    return;
                }
                // The windows of an app are what the pointer finds there.
                if let Some(Act::App(id)) = self.act_of(self.st.monitor, &s).cloned() {
                    if !self.st.windows_on(&id, self.st.monitor).is_empty() {
                        self.hide_tip();
                        self.open(What::Windows(id), Some(self.st.monitor), Some(s.2));
                    }
                }
                return;
            }
            VK_RETURN | VK_SPACE => {
                self.key_used = true;
                self.hide_tip();
                let Some(s) = now.map(|i| all[i]) else { return };
                if let Some(Act::App(id)) = self.act_of(self.st.monitor, &s) {
                    // Its only window was in front a moment ago, and nobody walks there to put it away.
                    if let [w] = self.st.windows_on(id, self.st.monitor)[..] {
                        let (h, at) = (w.hwnd, At { monitor: self.st.monitor, slot: Slot::Bar(s.0), from: s.2, x: s.2.cx(), y: s.2.cy() });
                        return self.act(Act::Window(h), at);
                    }
                }
                return self.press_focus(false);
            }
            VK_APPS | VK_F10 if k == VK_APPS || shift => {
                self.hide_tip();
                return self.press_focus(true);
            }
            _ => return,
        };
        if let Some(s) = next {
            self.stand_on(s);
        }
    }

    // The windows of Alt+Tab, without holding Alt.

    /// Ctrl+Alt+Tab: they stay, until one is chosen or Escape is pressed.
    pub fn windows_stay(&mut self, back: bool) {
        if self.panel() == Some(&What::Switch) && self.staying {
            return self.choose(if back { -1 } else { 1 });
        }
        if self.panel() != Some(&What::Switch) {
            self.start_switch(back);
            self.cancel(Tick::Switcher);
            self.staying = true;
            self.open_switcher();
        }
        self.staying = true;
        if let Some(m) = self.shown.panel.as_ref().map(|p| p.monitor) {
            self.take_keyboard(m);
        }
    }
    pub fn stay_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        match k {
            VK_ESCAPE => self.end_switch(true),
            VK_TAB => self.choose(if shift { -1 } else { 1 }),
            VK_RETURN | VK_SPACE => {
                self.key_used = true;
                let to = self.window_chosen();
                self.end_switch(to.is_none());
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
            // Nobody holds Alt here, so a letter may have been meant for somebody else.
            VK_W => {}
            _ => self.switch_key(k),
        }
    }

    /// A letter leads to the next entry of the menu that begins with it.
    pub fn menu_letter(&mut self, c: char) {
        let Some((n, slot @ Slot::Menu)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let is = |label: &str| label.chars().next().is_some_and(|k| k.to_lowercase().eq(c.to_lowercase()));
        let all: Vec<Place> = s.page.order().into_iter().filter(|p| s.page.spot(*p).is_some_and(|s| s.role != Role::Text && is(&s.label))).collect();
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        if let Some(p) = all.get(now.map_or(0, |i| (i + 1) % all.len())) {
            self.focus_on(n, slot, *p);
        }
    }
}
