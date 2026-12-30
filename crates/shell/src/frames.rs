// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The windows of others by their menu: on their pictures, and on the app they belong to.
use crate::app::{App, Tick};
use crate::state::*;
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_core::tips::Tip;
use smooth_core::{rect, Rect};
use smooth_platform::frames::{self, Frame};
use smooth_platform::util::Monitor;
use smooth_platform::wins;

#[derive(Clone, Debug, PartialEq)]
pub enum Framing {
    Restore(Vec<isize>),
    Minimize(Vec<isize>),
    Maximize(isize),
    /// To the next screen, from left to right and around.
    Across(isize),
}
pub type Entry = (char, &'static str, Act);

/// What the menu on the picture of a window has: only what the window can do right now.
pub fn of_window(st: &State, h: isize) -> [Vec<Entry>; 2] {
    let f = st.frames.iter().find(|f| f.0 == h).map(|f| f.1).unwrap_or_default();
    let mut v = vec![];
    if f.minimized || f.maximized {
        v.push((g::RESTORE, tr("Restore"), Act::Frame(Framing::Restore(vec![h]))));
    }
    if f.can_minimize && !f.minimized {
        v.push((g::MINIMIZE, tr("Minimize"), Act::Frame(Framing::Minimize(vec![h]))));
    }
    if f.can_maximize && (!f.maximized || f.minimized) {
        v.push((g::MAXIMIZE, tr("Maximize"), Act::Frame(Framing::Maximize(h))));
    }
    if st.displays.len() > 1 {
        let name = if st.displays.len() == 2 { tr("Move to the other screen") } else { tr("Move to the next screen") };
        v.push((g::SCREEN, name, Act::Frame(Framing::Across(h))));
    }
    [v, if f.can_close { vec![(g::CLOSE, tr("Close"), Act::CloseWindow(h))] } else { vec![] }]
}
/// The line in the menu of an app: put away what is there, or bring back what was put away.
pub fn of_app(st: &State, id: &str, monitor: isize) -> Option<Entry> {
    let all: Vec<(isize, Frame)> = st.windows_on(id, monitor).iter().filter_map(|w| st.frames.iter().find(|f| f.0 == w.hwnd)).copied().collect();
    let pick = |is: fn(&Frame) -> bool| all.iter().filter(|w| is(&w.1)).map(|w| w.0).collect::<Vec<_>>();
    let (there, away) = (pick(|f| f.can_minimize && !f.minimized), pick(|f| f.minimized));
    let several = all.len() > 1;
    if !there.is_empty() {
        Some((g::MINIMIZE, if several { tr("Minimize all windows") } else { tr("Minimize") }, Act::Frame(Framing::Minimize(there))))
    } else if !away.is_empty() {
        Some((g::RESTORE, if several { tr("Restore all windows") } else { tr("Restore") }, Act::Frame(Framing::Restore(away))))
    } else {
        None
    }
}
/// The app a click with these keys is about, and what it does then.
pub fn with_keys(st: &State, act: Act, monitor: isize, ctrl: bool, shift: bool) -> Act {
    match act {
        Act::App(id) if ctrl && shift => Act::Admin(id),
        Act::App(id) if ctrl => last_window(st, id, monitor),
        act => act,
    }
}
/// To the window of the app that was used last. From that one to the one before, so that it goes back and forth.
pub fn last_window(st: &State, id: String, monitor: isize) -> Act {
    let all = st.windows_on(&id, monitor);
    match all.iter().find(|w| w.hwnd != st.active).or(all.first()) {
        Some(w) => Act::Window(w.hwnd),
        None => Act::Launch(id),
    }
}
/// The screen after this one, from left to right.
fn next(all: &[Monitor], from: isize) -> Option<(&Monitor, &Monitor)> {
    let mut row: Vec<&Monitor> = all.iter().collect();
    row.sort_by_key(|m| (m.x, m.y));
    let at = row.iter().position(|m| m.id == from)?;
    Some((row[at], row[(at + 1) % row.len()])).filter(|(a, b)| a.id != b.id)
}

impl App {
    /// The menu on the picture of a window is open.
    pub fn window_menu(&self) -> bool {
        matches!(&self.shown.menu, Some(p) if matches!(p.what, What::Menu(Menu::Window(_))))
    }
    /// How the windows are that a menu is about, looked at once as it opens.
    pub fn look_at_frames(&mut self, m: &Menu, monitor: isize) {
        self.st.frames = match m {
            Menu::Window(h) => vec![*h],
            Menu::App(id) => self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect(),
            _ => return,
        }
        .into_iter()
        .map(|h| (h, frames::look(h)))
        .collect();
    }
    pub fn frame(&mut self, f: Framing) {
        match f {
            Framing::Minimize(all) => {
                // The keyboard is not for a window that has just been put away.
                if all.contains(&self.before) {
                    self.before = 0;
                }
                self.close(false);
                all.into_iter().for_each(wins::minimize);
            }
            Framing::Restore(all) => {
                self.close(false);
                for h in all.iter().rev() {
                    frames::restore(*h);
                }
                // The one used last lies on top again.
                self.to_front(all.first());
            }
            Framing::Maximize(h) => {
                self.close(false);
                frames::maximize(h);
                self.to_front(Some(&h));
            }
            Framing::Across(h) => {
                self.tip_known(Tip::Across);
                let at = wins::place(h).map_or(0, |p| p.1);
                let whole = |m: &Monitor| -> Rect { rect(m.x as f32, m.y as f32, m.w as f32, m.h as f32) };
                let Some(to) = next(&self.st.displays, at).and_then(|(a, b)| frames::on_screen(h, whole(a), whole(b))) else { return };
                self.close(false);
                self.move_window(h, &to);
            }
        }
        self.after(Tick::Windows, 200);
    }
    fn to_front(&self, h: Option<&isize>) {
        if let Some(h) = h.filter(|_| !self.run.hands_off) {
            wins::front(*h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Frame = Frame { minimized: false, maximized: false, can_minimize: true, can_maximize: true, can_close: true };
    fn labels(st: &State, h: isize) -> Vec<&'static str> {
        of_window(st, h).into_iter().flatten().map(|e| e.1).collect()
    }
    fn demo() -> (State, String, Vec<isize>) {
        let st = crate::render::demo(true, None, None);
        let id = st.tasks.iter().find(|t| st.windows_on(&t.id, 1).len() > 1).unwrap().id.clone();
        let all = st.windows_on(&id, 1).iter().map(|w| w.hwnd).collect();
        (st, id, all)
    }
    #[test]
    fn a_window_only_offers_what_it_can_do() {
        let (mut st, _, all) = demo();
        let h = all[0];
        st.displays.truncate(1);
        let mut with = |f: Frame, screens: usize| {
            st.frames = vec![(h, f)];
            st.displays = (0..screens as i32).map(|n| Monitor { id: n as isize + 1, name: String::new(), x: n * 1000, y: 0, w: 1000, h: 800, scale: 1.0, primary: n == 0 }).collect();
            labels(&st, h)
        };
        assert_eq!(with(ALL, 1), ["Minimize", "Maximize", "Close"]);
        assert_eq!(with(ALL, 2), ["Minimize", "Maximize", "Move to the other screen", "Close"]);
        assert_eq!(with(Frame { maximized: true, ..ALL }, 3), ["Restore", "Minimize", "Move to the next screen", "Close"]);
        assert_eq!(with(Frame { minimized: true, ..ALL }, 1), ["Restore", "Maximize", "Close"]);
        assert_eq!(with(Frame { can_minimize: false, can_maximize: false, ..ALL }, 1), ["Close"]);
        assert_eq!(with(Frame::default(), 1), [""; 0]);
    }
    #[test]
    fn an_app_puts_its_windows_away_and_brings_them_back() {
        let (mut st, id, all) = demo();
        assert!(of_app(&st, &id, 1).is_none(), "nobody has looked yet");
        st.frames = all.iter().map(|h| (*h, ALL)).collect();
        st.frames[0].1.minimized = true;
        // As long as one is there, it is about those that are.
        assert!(matches!(of_app(&st, &id, 1).unwrap(), (_, "Minimize all windows", Act::Frame(Framing::Minimize(v))) if v == all[1..]));
        st.frames.iter_mut().for_each(|f| f.1.minimized = true);
        assert!(matches!(of_app(&st, &id, 1).unwrap(), (_, "Restore all windows", Act::Frame(Framing::Restore(v))) if v == all));
    }
    #[test]
    fn clicks_with_ctrl() {
        let (mut st, id, all) = demo();
        let click = |st: &State, ctrl, shift| with_keys(st, Act::App(id.clone()), 1, ctrl, shift);
        assert!(matches!(click(&st, false, false), Act::App(_)) && matches!(click(&st, false, true), Act::App(_)));
        assert!(matches!(click(&st, true, true), Act::Admin(a) if a == id));
        st.active = 0;
        assert!(matches!(click(&st, true, false), Act::Window(h) if h == all[0]));
        // It is in front already, so back to the one before.
        st.active = all[0];
        assert!(matches!(click(&st, true, false), Act::Window(h) if h == all[1]));
        // Nothing of it is open, and what is no app is left alone.
        assert!(matches!(with_keys(&st, Act::App("nobody".into()), 1, true, false), Act::Launch(_)));
        assert!(matches!(with_keys(&st, Act::Mute, 1, true, true), Act::Mute));
    }
    #[test]
    fn screens_from_left_to_right() {
        let one = |id: isize, x: i32| Monitor { id, name: String::new(), x, y: 0, w: 1000, h: 800, scale: 1.0, primary: false };
        let all = [one(1, 0), one(2, -1000), one(3, 1000)];
        let to = |from| next(&all, from).map(|n| n.1.id);
        assert_eq!([to(2), to(1), to(3), to(9)], [Some(1), Some(3), Some(2), None]);
        assert!(next(&all[..1], 1).is_none());
    }
}
