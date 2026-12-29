// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! What an app has to offer in its menu: its tasks, and the files it was used with. They are looked for when the menu opens, and the menu
//! does not wait for them (`platform/jumps.rs`).
use crate::app::App;
use crate::jobs::Msg;
use crate::overlay::Slot;
use crate::state::{Menu, State, What, SETTINGS};
use crate::views::topic;
use smooth_compose::Bitmap;
use smooth_core::i18n::tr;
use smooth_platform::jumps::{self, Go, Head, Section};
use smooth_platform::util;
use std::rc::Rc;

pub struct Jump {
    pub title: String,
    pub icon: Option<Rc<Bitmap>>,
    pub go: Go,
}
impl PartialEq for Jump {
    fn eq(&self, o: &Jump) -> bool {
        (&self.title, &self.go) == (&o.title, &o.go)
    }
}
impl std::fmt::Debug for Jump {
    // The names of somebody's files are for nobody who reads this.
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Jump").finish_non_exhaustive()
    }
}
pub struct Jumps {
    pub app: String,
    /// Each with what is said over it.
    pub sections: Vec<(String, Vec<Rc<Jump>>)>,
}
impl Jumps {
    pub fn new(app: String, all: Vec<Section>) -> Jumps {
        let head = |h: Head| match h {
            Head::Pinned => tr("Pinned files").into(),
            Head::Recent => tr("Recently opened").into(),
            Head::Frequent => tr("Often used").into(),
            Head::Own(name) if name.is_empty() => tr("Recently opened").into(),
            Head::Own(name) => name,
            Head::Tasks => tr("Tasks").into(),
        };
        let jump = |e: jumps::Entry| Rc::new(Jump { title: e.title, icon: e.icon.map(|p| Bitmap::new(p.w, p.h, p.bgra)), go: e.go });
        Jumps { app, sections: all.into_iter().map(|s| (head(s.head), s.entries.into_iter().map(jump).collect())).collect() }
    }
}

/// By which names Windows may know the list of an app, and its program.
fn names(st: &State, id: &str) -> (Vec<String>, String) {
    let app = st.app(id);
    let program = app.map(|a| a.target.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| if id.contains(":\\") { id.into() } else { String::new() });
    let mut all = vec![id.to_string()];
    let windows = || st.wins.iter().filter(|w| st.owner.get(&w.hwnd).is_some_and(|o| o == id));
    all.extend(windows().filter(|w| !w.aumid.is_empty()).map(|w| w.aumid.clone()));
    // A program that starts several apps has one list for all of them, which says nothing about this one.
    if app.is_none_or(|a| !a.shared) {
        all.push(program.clone());
        all.extend(windows().filter(|w| w.aumid.is_empty()).map(|w| w.exe.clone()));
    }
    (all, program)
}

impl App {
    /// A menu is about to open.
    pub fn look_for_jumps(&mut self, what: &What) {
        self.st.jumps = None;
        let What::Menu(Menu::App(id)) = what else { return };
        // Tests have a folder of their own, and never see what somebody has worked on.
        let place = match std::env::var_os("SMOOTH_JUMPS") {
            Some(p) => Some(p.into()),
            None if self.run.hands_off => None,
            None => jumps::place(),
        };
        let Some(place) = place.filter(|_| id != SETTINGS && !id.starts_with("steam:")) else { return };
        let (link, id, names, history) = (self.link.clone(), id.clone(), names(&self.st, id).0, self.st.cfg.search.recent);
        util::urgent_thread("jumps", move || {
            let all = jumps::read(&place, &names, history && jumps::allowed());
            if !all.is_empty() {
                link.send(Msg::Jumps(id, all));
            }
        });
    }
    pub fn jumps(&mut self, app: String, all: Vec<Section>) {
        if matches!(&self.shown.menu, Some(p) if p.what == What::Menu(Menu::App(app.clone()))) {
            self.st.jumps = Some(Jumps::new(app, all));
            self.dirty |= topic::VIEW;
        }
    }
    /// They are known as long as the menu is there.
    pub fn keep_jumps(&mut self) {
        if self.st.jumps.is_some() && !matches!(&self.shown.menu, Some(p) if matches!(p.what, What::Menu(Menu::App(_)))) {
            self.st.jumps = None;
        }
    }
    /// The keyboard stays on the line it is on when others come before it.
    pub fn keep_line(&mut self) {
        let Some((w, slot @ Slot::Menu, p)) = self.focus.filter(|_| self.st.jumps.is_some()) else { return };
        let Some(page) = self.index(w).and_then(|n| self.screens[n].surface(slot)).map(|s| &s.page) else { return };
        let named = |p| page.spot(p).is_some_and(|s| s.label == self.focus_name);
        if named(p) {
            return;
        }
        if let Some(there) = page.order().into_iter().find(|p| named(*p)) {
            self.show_focus(Some((w, slot, there)));
        }
    }
    pub fn jump(&mut self, app: &str, what: &Jump) {
        self.expect();
        self.close(false);
        self.starts(app);
        let (link, go, title, id, program) = (self.link.clone(), what.go.clone(), what.title.clone(), app.to_string(), names(&self.st, app).1);
        util::thread("jump", move || {
            if !jumps::start(&go, &id, &program) {
                link.send(Msg::NotOpened(title));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{file, Run};
    use smooth_core::config::{Config, Edge, Glass};
    use smooth_core::Rect;
    use std::time::Instant;

    /// The menu is there before anybody has looked for anything. What comes later moves no line of it, and the keyboard stays where it is.
    #[test]
    #[ignore = "needs a desktop"]
    fn entries_join_and_no_line_moves() {
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = crate::bench::stage();
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        for edge in [Edge::Bottom, Edge::Top] {
            a.set(move |c| c.bar.edge = edge);
            a.run_for(800);
            a.timers.clear();
            let made = crate::render::demo(true, None, None);
            (a.st.tasks, a.st.apps) = (made.tasks, made.apps);
            let (m, h) = (a.screens[0].m.id, a.screens[0].m.h as f32 / a.screens[0].scale);
            let what = What::Menu(Menu::App("Notes".into()));
            let lines = |a: &App| -> Vec<(String, Rect, crate::surface::Place)> {
                let s = a.screens[0].surface(Slot::Menu).unwrap();
                s.page.order().into_iter().map(|p| a.screens[0].spot(Slot::Menu, p).map(|(s, r)| (s.label.clone(), r, p)).unwrap()).collect()
            };
            let since = Instant::now();
            a.open_menu(what, m, 700.0, if edge == Edge::Top { 60.0 } else { h - 60.0 });
            println!("{edge:?}: opened in {:.2} ms", since.elapsed().as_secs_f64() * 1000.0);
            a.run_for(300);
            let before = lines(&a);
            assert!(before.len() >= 5, "{before:?}");
            let input = a.screens[0].input;
            a.show_focus(Some((input, Slot::Menu, before[1].2)));
            let name = a.focus_name.clone();
            a.st.jumps = Some(crate::render::made_jumps());
            a.dirty |= topic::VIEW;
            a.run_for(500);
            let after = lines(&a);
            assert_eq!(after.len(), before.len() + 6);
            for (label, r, _) in &before {
                let now = after.iter().find(|l| l.0 == *label).unwrap().1;
                assert!((now.y - r.y).abs() < 1.0, "{edge:?}: {label} went from {} to {}", r.y, now.y);
            }
            let on = a.focus.map(|f| a.screens[0].spot(f.1, f.2).unwrap().0.label.clone());
            assert_eq!(on, Some(name), "the keyboard is on another line");
            a.close(false);
            a.run_for(300);
            assert!(a.st.jumps.is_none(), "nobody needs them any more");
        }
    }
}
