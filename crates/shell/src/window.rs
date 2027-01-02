// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The settings have a window of their own, so that they stay while somebody looks something up in the browser.
//!
//! It holds the same overlay as a screen does, with one page that fills it. So everything about a page works there as it
//! does in the bar: painting, pointer, keyboard and screen readers. What is different is here: when it opens and closes,
//! where it is, and who has the keyboard, it or the bar.
use crate::app::{file, App, Tick};
use crate::overlay::{Overlay, Slot};
use crate::state::*;
use crate::surface::{px, Place};
use crate::views::{settings, topic};
use crate::win;
use smooth_core::edit::TextBox;
use smooth_core::window::{inside, place, rescue, Desk, Kept};
use smooth_core::writer::DISK;
use smooth_core::{rect, store, Rect};
use smooth_platform::util::{self, Monitor};
use smooth_platform::wins;
use std::ops::{Deref, DerefMut, Index, IndexMut};
use std::time::Duration;

/// The screens with a bar. After the last of them, for those who ask by number or by window, comes the window of the settings.
#[derive(Default)]
pub struct Screens {
    bars: Vec<Overlay>,
    pub own: Option<Overlay>,
}
impl Screens {
    pub fn all(&self) -> impl Iterator<Item = &Overlay> {
        self.bars.iter().chain(&self.own)
    }
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Overlay> {
        self.bars.iter_mut().chain(&mut self.own)
    }
    /// The number of the one with this input window.
    pub fn of_window(&self, win: isize) -> Option<usize> {
        self.all().position(|s| s.input == win)
    }
    /// The number of the screen, or the window, that goes by this.
    pub fn of_monitor(&self, id: isize) -> Option<usize> {
        self.all().position(|s| s.m.id == id)
    }
    /// Is this the window of the settings? It goes by its handle, as a screen does.
    pub fn is_own(&self, win: isize) -> bool {
        self.own.as_ref().is_some_and(|s| s.input == win)
    }
}
impl Deref for Screens {
    type Target = Vec<Overlay>;
    fn deref(&self) -> &Vec<Overlay> {
        &self.bars
    }
}
impl DerefMut for Screens {
    fn deref_mut(&mut self) -> &mut Vec<Overlay> {
        &mut self.bars
    }
}
impl Index<usize> for Screens {
    type Output = Overlay;
    fn index(&self, n: usize) -> &Overlay {
        self.bars.get(n).or(self.own.as_ref()).expect("no such screen")
    }
}
impl IndexMut<usize> for Screens {
    fn index_mut(&mut self, n: usize) -> &mut Overlay {
        self.bars.get_mut(n).or(self.own.as_mut()).expect("no such screen")
    }
}
impl<'a> IntoIterator for &'a Screens {
    type Item = &'a Overlay;
    type IntoIter = std::slice::Iter<'a, Overlay>;
    fn into_iter(self) -> Self::IntoIter {
        self.bars.iter()
    }
}
impl<'a> IntoIterator for &'a mut Screens {
    type Item = &'a mut Overlay;
    type IntoIter = std::slice::IterMut<'a, Overlay>;
    fn into_iter(self) -> Self::IntoIter {
        self.bars.iter_mut()
    }
}

/// What is known about the window besides what is in it.
pub struct Own {
    page: Page,
    /// The keyboard is in it, so `App::field` and `App::focus` are its own.
    here: bool,
    /// What had the keyboard when it went elsewhere, and gets it back.
    field: Option<Field>,
    focus: Option<(Place, String)>,
    minimized: bool,
    /// Something changed while nobody could see it.
    stale: bool,
    /// The screen it is on.
    monitor: isize,
    screen: Rect,
}

impl Own {
    pub fn on(&self, p: Page) -> bool {
        self.page == p
    }
}

fn kept_file() -> std::path::PathBuf {
    file("window.json")
}

impl App {
    /// The page the settings are open on, if they are.
    pub fn settings_page(&self) -> Option<Page> {
        self.own.as_ref().map(|o| o.page)
    }
    /// Does the window of the settings have the keyboard?
    pub fn in_window(&self) -> bool {
        self.own.as_ref().is_some_and(|o| o.here)
    }

    /// Show this page, in front of everything else. There is only ever one window. `monitor`: the screen it was asked for on.
    pub fn open_settings(&mut self, page: Page, monitor: Option<isize>) {
        self.voice_files();
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).or(self.shown.panel.as_ref().map(|p| p.monitor)).unwrap_or_else(|| self.here());
        self.close(false);
        self.tour_aside();
        self.pass_on();
        if self.settings_page() != Some(page) {
            // Whatever is being typed belongs to the page before.
            if self.in_window() {
                self.set_field(None);
            }
            self.leave_page();
            match &mut self.own {
                Some(o) => (o.page, o.field, o.focus) = (page, None, None),
                None => {
                    if self.make_window(page, monitor).is_err() && !(self.gfx.recover() && self.make_window(page, monitor).is_ok()) {
                        return;
                    }
                }
            }
            self.fill_fields();
        }
        self.dirty |= topic::VIEW;
        self.show_window();
    }
    /// Have ready what the settings are going to show.
    fn fill_fields(&mut self) {
        self.tool_folder();
        let c = &self.st.cfg;
        for (f, t) in [(Field::Name, &c.general.name), (Field::Font, &c.look.font), (Field::Github, &c.feeds.github)] {
            self.st.drafts.insert(f, TextBox::new(t));
        }
        if self.st.packaged {
            self.look_at_starts();
            self.st.neighbour = crate::install::neighbour();
        } else {
            self.st.autostart = crate::install::autostart();
        }
        self.st.claude_ready = crate::install::claude_ready();
        (self.st.loose, self.st.adrift) = (crate::install::offered(), crate::install::adrift());
    }
    /// Another page is shown, or none any more.
    fn leave_page(&mut self) {
        self.st.mail_error = None;
        self.st.unfolded.clear();
        self.st.backs.said = None;
        if self.settings_page() == Some(Page::Crop) {
            self.leave_crop(false);
        }
        if self.settings_page() == Some(Page::About) {
            self.leave_report();
        }
    }

    fn make_window(&mut self, page: Page, monitor: isize) -> windows::core::Result<()> {
        let Some(m) = self.screen(monitor).map(|s| s.m.clone()) else { return Err(windows::core::Error::empty()) };
        let desk = Desk { work: work(&m), scale: m.scale * self.st.size() };
        let kept: Kept = store::load(&kept_file());
        self.limit_window();
        let r = place(Some(kept), (settings::W, settings::H), settings::LEAST, &desk);
        let h = win::own(&self.st.app_name(SETTINGS), r)?;
        let own = Overlay::window(&self.gfx, &self.st, &inside_of(h)).inspect_err(|_| win::destroy(h))?;
        self.screens.own = Some(own);
        self.own = Some(Own { page, here: false, field: None, focus: None, minimized: false, stale: false, monitor: m.id, screen: all_of(&m) });
        self.dress_window(Duration::ZERO);
        // Painted before it is seen for the first time.
        if let Err(e) = self.paint_window(topic::ALL) {
            (self.screens.own, self.own) = (None, None);
            return Err(e);
        }
        win::appear(h, kept.maximized, self.run.hands_off);
        crate::drop::accept(h);
        self.after(Tick::Windows, 40);
        Ok(())
    }
    /// In front of the others, with the keyboard.
    pub fn show_window(&mut self) {
        let Some(h) = self.screens.own.as_ref().map(|s| s.input) else { return };
        if win::minimized(h) {
            win::appear(h, false, self.run.hands_off);
        }
        if !self.run.hands_off && wins::foreground() != h {
            win::focus(h);
        }
        self.enter_window();
    }

    /// The keyboard has come to the window: whatever had it there goes on.
    pub fn enter_window(&mut self) {
        let Some(o) = self.own.as_mut().filter(|o| !o.here) else { return };
        o.here = true;
        let (field, focus) = (o.field.take(), o.focus.take());
        self.close_menu();
        self.show_focus(None);
        self.set_field(field);
        let Some(s) = &self.screens.own else { return };
        // The page may have changed in the meantime.
        if let Some((p, _)) = focus.filter(|(p, name)| s.spot(Slot::Sheet, *p).is_some_and(|(s, _)| s.label == *name)) {
            self.show_focus(Some((s.input, Slot::Sheet, p)));
        }
        self.dirty |= topic::EDIT;
    }
    /// The keyboard goes to the bar or to another program. The window stays as it is.
    pub fn leave_window(&mut self) {
        if !self.in_window() {
            return;
        }
        let field = self.st.field;
        let focus = self.focus.filter(|f| self.screens.is_own(f.0)).map(|f| (f.2, self.focus_name.clone()));
        self.show_focus(None);
        self.set_field(None);
        if let Some(o) = &mut self.own {
            (o.here, o.field, o.focus) = (false, field, focus);
        }
    }
    /// Go on in this field of the settings, now or when the keyboard is back there.
    pub fn window_field(&mut self, f: Field) {
        match self.own.as_mut().filter(|o| !o.here) {
            Some(o) => {
                (o.field, o.focus) = (Some(f), None);
                self.st.drafts.entry(f).or_insert_with(|| f.blank());
            }
            None => self.set_field(Some(f)),
        }
    }

    /// It was closed: by its button, by Alt+F4, from the bar or by Windows.
    pub fn close_window(&mut self) {
        self.choose_key(None);
        let Some(h) = self.screens.own.as_ref().map(|s| s.input) else { return };
        self.enter_window();
        self.set_field(None);
        self.show_focus(None);
        self.leave_page();
        self.keep_place();
        self.hover = self.hover.filter(|o| o.0 != h);
        self.pointer = self.pointer.filter(|p| p.0 != h);
        win::cursor(win::Cursor::Arrow);
        crate::drop::refuse(h);
        // First of all it is no longer ours, so what Windows says about its end concerns nobody.
        self.own = None;
        self.screens.own = None;
        self.dirty |= topic::VIEW;
        self.tour_returns();
        self.after(Tick::Windows, 40);
        self.later(Tick::Trim, 5000);
    }
    /// Remember where it is, for the next time.
    pub fn keep_place(&self) {
        let Some(s) = &self.screens.own else { return };
        let Some((r, maximized)) = win::resting(s.input) else { return };
        let k = Kept { x: r.x as i32, y: r.y as i32, w: (r.w / s.scale).round(), h: (r.h / s.scale).round(), maximized };
        DISK.keep(kept_file(), k);
    }

    /// It has moved, or changed its size, or was put away or brought back.
    pub fn placed(&mut self) {
        // Windows tells us about the windows of others only.
        self.after(Tick::Windows, 40);
        let (Some(s), Some(o)) = (&mut self.screens.own, &mut self.own) else { return };
        o.minimized = win::minimized(s.input);
        if o.minimized {
            return;
        }
        if o.stale {
            self.dirty |= topic::VIEW;
        }
        let m = inside_of(s.input);
        let was = s.m.clone();
        let scale = m.scale * self.st.size();
        let other_scale = scale != s.scale;
        if other_scale {
            s.scale = scale;
        }
        if other_scale || m != was {
            s.fit(m.clone());
        }
        if other_scale || (m.w, m.h) != (was.w, was.h) {
            self.dirty |= topic::VIEW;
        }
        let id = util::monitor_at(m.x + m.w / 2, m.y + m.h / 2);
        let moved = o.monitor != id;
        if moved {
            if let Some(screen) = self.displays().iter().find(|m| m.id == id).map(all_of) {
                if let Some(o) = &mut self.own {
                    (o.monitor, o.screen) = (id, screen);
                }
            }
            // A picture of the wallpaper there may have to be made first.
            self.wallpaper();
        }
        if moved || other_scale {
            self.dress_window(Duration::ZERO);
            self.dirty |= topic::VIEW;
        } else if let (Some(s), Some(o)) = (&self.screens.own, &self.own) {
            s.scene(o.screen);
        }
    }
    /// The screen it is on, for a picture of its wallpaper.
    pub fn window_screen(&self) -> Option<(isize, Rect)> {
        self.own.as_ref().map(|o| (o.monitor, o.screen))
    }
    /// The screens are not the same any more.
    pub fn rescue_window(&mut self) {
        let Some(h) = self.screens.own.as_ref().map(|s| s.input) else { return };
        let desks: Vec<Desk> = self.displays().iter().map(|m| Desk { work: work(m), scale: m.scale }).collect();
        // Windows brings it back from the taskbar to where it can be seen.
        if let Some(r) = win::resting(h).filter(|r| !r.1 && !win::minimized(h)).and_then(|r| rescue(r.0, &desks)) {
            win::put(h, r);
        }
        self.placed();
    }
    fn limit_window(&self) {
        let k = self.st.size();
        win::least((settings::LEAST.0 * k, settings::LEAST.1 * k));
    }
    /// The size of the interface is another one: the window grows and shrinks with what is in it.
    pub fn resize_window(&mut self, by: f32) {
        let Some(h) = self.screens.own.as_ref().map(|s| s.input) else { return };
        self.limit_window();
        if let Some((r, false)) = win::resting(h).filter(|_| !win::minimized(h)) {
            let to = rect(r.x, r.y, (r.w * by).round(), (r.h * by).round());
            let id = self.own.as_ref().map_or(0, |o| o.monitor);
            let room = self.displays().iter().find(|m| m.id == id).map(work);
            win::put(h, room.map_or(to, |w| inside(to, w)));
        }
        self.placed();
    }

    /// Colours, glass and language.
    pub fn dress_window(&mut self, time: Duration) {
        let title = self.st.app_name(SETTINGS);
        let (solid, picture) = (self.solid(), self.wallpaper_glass());
        let (Some(s), Some(o)) = (&mut self.screens.own, &self.own) else { return };
        let wall = self.walls.get(&o.monitor).filter(|_| picture);
        let _ = s.restyle(&self.st, self.motion, solid || picture && wall.is_none(), wall, time);
        s.scene(o.screen);
        win::dark(s.input, self.st.pal.dark);
        if wins::title(s.input) != title {
            win::name(s.input, &title);
        }
    }
    /// Bring it in line with the state.
    /// All of it is to be painted again now, seen or not: until then it keeps what it was painted with.
    pub fn window_renewed(&mut self) {
        let Some(away) = self.own.as_mut().map(|o| std::mem::take(&mut o.minimized)) else { return };
        let _ = self.paint_window(topic::ALL);
        if let Some(o) = &mut self.own {
            o.minimized = away;
        }
    }
    pub fn paint_window(&mut self, dirty: u32) -> windows::core::Result<()> {
        let (Some(s), Some(o)) = (&mut self.screens.own, &mut self.own) else { return Ok(()) };
        if o.minimized {
            o.stale = true;
            return Ok(());
        }
        let dirty = if std::mem::take(&mut o.stale) { topic::ALL } else { dirty };
        s.fill(&self.st, self.motion, &What::Settings(o.page), dirty)?;
        s.scene(o.screen);
        let k = s.scale;
        let buttons = s.surface(Slot::Sheet).map_or(vec![], |f| f.page.out.spots.iter().map(|b| px(b.r, k)).collect());
        win::hold_by((settings::TITLE * k) as i32, buttons);
        Ok(())
    }
}

fn all_of(m: &Monitor) -> Rect {
    rect(m.x as f32, m.y as f32, m.w as f32, m.h as f32)
}
fn work(m: &Monitor) -> Rect {
    win::work(m.id).unwrap_or_else(|| all_of(m))
}
/// The inside of the window, as if it were a screen.
fn inside_of(h: isize) -> Monitor {
    let r = win::client(h);
    Monitor { id: h, name: String::new(), x: r.x as i32, y: r.y as i32, w: (r.w as i32).max(1), h: (r.h as i32).max(1), scale: win::scale(h), primary: false }
}

/// The whole program, on a pretended screen far off the desktop. It takes neither focus nor pointer nor clipboard. Not
/// part of the checks, as it opens windows:
/// `SMOOTH_HOME=<new folder> SMOOTH_SHOTS=<folder> cargo test -p smooth-shell in_its_own_window -- --ignored`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Run;
    use crate::film::shot;
    use crate::win::Ev;
    use smooth_core::config::{Config, Glass, Size, Theme};
    use smooth_platform::image::{save_png, Pixels};
    use smooth_platform::util::hwnd;
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::WinRT::*;
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    struct Check {
        a: App,
        shots: std::path::PathBuf,
    }
    impl Check {
        fn own(&self) -> &Overlay {
            self.a.screens.own.as_ref().expect("the settings are gone")
        }
        fn send(&mut self, m: u32, w: usize, l: isize) -> isize {
            unsafe { SendMessageW(hwnd(self.own().input), m, Some(WPARAM(w)), Some(LPARAM(l))).0 }
        }
        fn at(x: f32, y: f32) -> isize {
            (y as isize) << 16 | (x as isize & 0xffff)
        }
        /// The middle of what is called this, in pixels of the window.
        fn find(&self, label: &str) -> (f32, f32) {
            let (s, f) = (self.own(), self.own().surface(Slot::Sheet).unwrap());
            let p = f.page.order().into_iter().find(|p| f.page.spot(*p).unwrap().label == label).unwrap_or_else(|| panic!("no {label}"));
            let r = f.page.place(p).unwrap();
            (r.cx() * s.scale, r.cy() * s.scale)
        }
        fn click(&mut self, label: &str) {
            let (x, y) = self.find(label);
            self.send(WM_MOUSEMOVE, 0, Self::at(x, y));
            self.send(WM_LBUTTONDOWN, 1, Self::at(x, y));
            self.a.run_for(30);
            if self.a.screens.own.is_some() {
                self.send(WM_LBUTTONUP, 0, Self::at(x, y));
            }
            self.a.run_for(120);
        }
        fn key(&mut self, k: VIRTUAL_KEY) {
            self.send(WM_KEYDOWN, k.0 as usize, 0);
            self.a.run_for(40);
        }
        /// As Windows does when somebody clicks into it, or elsewhere.
        fn active(&mut self, on: bool) {
            win::push(Ev::Active(self.own().input, on));
            self.a.run_for(60);
        }
        fn shoot(&mut self, name: &str) {
            self.a.run_for(700);
            let r = win::client(self.own().input);
            let bgra = shot(self.own().input, r.w as i32, r.h as i32);
            save_png(&self.shots.join(format!("{name}.png")), &Pixels { w: r.w as u32, h: r.h as u32, bgra }).unwrap();
        }
    }

    /// The pointer and a screen reader on the wide music, in the whole program. No command gets to a real player.
    /// `SMOOTH_HOME=<new folder> cargo test -p smooth-shell the_wide_music_answers -- --ignored`.
    #[test]
    #[ignore]
    fn the_wide_music_answers() {
        use crate::surface::Place;
        use crate::ui::Zone;
        use smooth_core::config::{Island, Width};
        use smooth_platform::media::Cmd;
        let Some(_) = std::env::var_os("SMOOTH_HOME") else { return };
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates, cfg.feeds.clipboard) = ("en".into(), true, false, false);
        cfg.look.glass = Glass::Solid;
        cfg.bar.order = vec![Island::Music, Island::Status];
        cfg.bar.sizes.insert(Island::Music, Width::Wide);
        cfg.save(&file("config.toml")).unwrap();
        let mut a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        a.to.media = tx;
        a.run_for(300);
        let slot = Slot::Bar(Island::Music);
        let song = |a: &mut App| {
            a.st.track = crate::render::demo(true, None, None).track;
            a.dirty |= topic::MEDIA;
            a.run_for(60);
        };
        song(&mut a);
        assert!(crate::views::bar::is_wide(&a.st, a.screens[0].ctx), "there is room for it");
        let r = a.screens[0].island(Island::Music).unwrap();
        let p = crate::views::bar::wide_now(&a.st, r.h);
        let on = |r: smooth_core::Rect, of: smooth_core::Rect| Some((r.x + of.cx(), r.y + of.cy()));
        let act = |a: &App| a.hover.and_then(|(_, s, p)| Some(a.screens[0].spot(s, p?)?.0.act.clone()));

        // The pointer rests on the title: first the buttons come, then a bubble says what a click does.
        a.point(0, on(r, p.words));
        assert!(a.st.controls.is_none() && matches!(act(&a), Some(Act::Toggle(What::Player))));
        a.run_for(320);
        assert!(a.st.controls.is_some() && a.shown.tip.is_none());
        assert_eq!(a.screens[0].island(Island::Music), Some(r), "it is as large, and where it was");
        assert!(matches!(act(&a), Some(Act::Toggle(What::Player))), "the title still leads to the panel");
        a.run_for(1000);
        assert!(matches!(a.shown.tip.as_ref().map(|t| &t.what), Some(What::Tip(t)) if t == "Open the player"));
        // On to a button. It has no bubble and no ground, and does what it says.
        a.point(0, on(r, p.keys.iter().find(|k| k.1 == smooth_core::controls::Role::Play).unwrap().0));
        a.run_for(1200);
        assert!(a.shown.tip.is_none() && a.st.controls.is_some() && matches!(act(&a), Some(Act::Media(Cmd::Toggle))));
        // Just missing one is still meant for it, and does not open the panel. A widget that has moved would put the pointer elsewhere.
        assert_eq!(a.screens[0].island(Island::Music), Some(r));
        a.point(0, Some((r.x + p.guard[0].x + 1.0, r.y + 6.0)));
        assert!(matches!(act(&a), Some(Act::Media(Cmd::Prev))));
        let last = p.keys.last().unwrap().0;
        a.point(0, Some((r.x + last.right() + 1.0, r.y + 6.0)));
        assert!(matches!(act(&a), Some(Act::Media(Cmd::Next))));
        // A pointer against the edge of the screen is above them, not on them.
        a.point(0, Some((r.x + last.cx(), r.y + 0.5)));
        assert!(matches!(act(&a), Some(Act::Media(Cmd::Next))));
        // Further away it is for nothing: no song is skipped, and no panel comes.
        a.point(0, Some((r.x + last.right() + 6.0, r.y + 6.0)));
        assert!(matches!(act(&a), Some(Act::None)));
        a.point(0, None);
        a.run_for(400);
        assert!(a.st.controls.is_none() && a.shown.panel.is_none());

        // A screen reader goes to the song, and finds the buttons after it.
        song(&mut a);
        let find = |a: &App, is: &dyn Fn(&crate::ui::Spot) -> bool| {
            let page = &a.screens[0].surface(slot).unwrap().page;
            page.order().into_iter().find(|p| page.spot(*p).is_some_and(is))
        };
        assert!(find(&a, &|s| matches!(s.act, Act::Media(_)) && s.zone == Zone::Playing).is_none());
        let input = a.screens[0].input;
        a.show_focus(Some((input, slot, Place::Chrome(0))));
        a.run_for(100);
        let play = find(&a, &|s| matches!(s.act, Act::Media(Cmd::Toggle))).expect("no buttons for the keyboard");
        assert_eq!(a.focus, Some((input, slot, Place::Chrome(0))), "the focus stays on the song");
        a.show_focus(Some((input, slot, play)));
        a.run_for(700);
        assert_eq!((a.focus, a.st.controls.is_some()), (Some((input, slot, play)), true));
        while rx.try_recv().is_ok() {}
        a.asked(input, crate::uia::encode(slot, play), crate::uia::Ask::Press);
        assert!(matches!(rx.try_recv(), Ok(Cmd::Toggle)));
    }

    #[test]
    #[ignore]
    fn in_its_own_window() {
        let (Some(_), Some(shots)) = (std::env::var_os("SMOOTH_HOME"), std::env::var_os("SMOOTH_SHOTS")) else { return };
        let _queue = unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let _ = std::fs::remove_file(kept_file());
        let mut cfg = Config::default();
        (cfg.general.language, cfg.general.welcomed, cfg.general.updates) = ("en".into(), true, false);
        (cfg.look.glass, cfg.look.theme, cfg.feeds.clipboard) = (Glass::Solid, Theme::Dark, false);
        cfg.save(&file("config.toml")).unwrap();
        let a = App::new(Run { trial: true, hands_off: true, screens: 0, ..Default::default() }).unwrap();
        let mut c = Check { a, shots: shots.into() };
        c.a.run_for(300);

        // One window, listed like that of any other program, but as itself.
        c.a.open(What::Settings(Page::General), None, None);
        c.a.run_for(400);
        let h = c.own().input;
        let w = c.a.st.wins.iter().find(|w| w.hwnd == h).expect("not in the list of windows").clone();
        assert_eq!((w.title.as_str(), c.a.st.owner[&h].as_str()), ("Settings", SETTINGS));
        assert!(c.a.st.tasks.iter().any(|t| t.id == SETTINGS && !t.pinned && t.windows == [h]));
        assert!(c.a.screens.iter().all(|s| c.a.st.wins.iter().all(|w| w.hwnd != s.input)), "the bar is in the list");
        assert!(wins::fullscreen(h).is_none());
        let topmost = unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0;
        assert_eq!(topmost, 0);
        c.shoot("general");

        // It stays whatever else happens.
        for (what, on) in [(What::Home, true), (What::Player, true), (What::Quick(Quick::Main), true), (What::Start, false), (What::Switch, false)] {
            c.active(false);
            c.a.open(what.clone(), None, None);
            c.a.run_for(80);
            assert!(!c.a.in_window() && c.a.panel() == Some(&what));
            if on {
                c.a.close(false);
            } else {
                // Click back into it: that closes the panel.
                let bar = c.a.screens[0].input;
                win::push(Ev::Active(bar, true));
                win::push(Ev::Active(bar, false));
                c.a.run_for(20);
                c.a.close(false);
            }
            c.active(true);
            assert!(c.a.in_window() && c.a.panel().is_none() && c.own().input == h);
        }
        c.a.open_menu(What::Menu(Menu::Bar(None)), 1, 200.0, 900.0);
        c.a.run_for(60);
        assert!(!c.a.in_window());
        c.a.close_menu();
        c.active(true);

        // The pages, by clicks, and only ever this window.
        for (label, page) in [("Appearance", Page::Look), ("Bar", Page::Bar), ("Music and sound", Page::Music), ("General", Page::General)] {
            c.click(label);
            assert_eq!(c.a.settings_page(), Some(page));
        }
        c.a.open(What::Settings(Page::Music), Some(1), None);
        c.a.open(What::Settings(Page::General), Some(1), None);
        c.a.run_for(60);
        assert_eq!(c.own().input, h);

        // A field keeps its text and its place while somebody is in the browser. Esc leaves it, not the window.
        let field =
            c.own().surface(Slot::Sheet).map(|f| f.page.order().into_iter().find(|p| matches!(f.page.spot(*p).unwrap().act, Act::Field(Field::Name))).and_then(|p| f.page.place(p)).unwrap()).unwrap();
        let (x, y) = (field.cx() * c.own().scale, field.cy() * c.own().scale);
        c.send(WM_LBUTTONDOWN, 1, Check::at(x, y));
        c.send(WM_LBUTTONUP, 0, Check::at(x, y));
        c.a.run_for(50);
        assert_eq!(c.a.st.field, Some(Field::Name));
        let was = c.a.st.draft(Field::Name).to_string();
        for x in "Zoé".encode_utf16() {
            c.send(WM_CHAR, x as usize, 0);
        }
        c.a.run_for(40);
        assert_eq!(c.a.st.draft(Field::Name).len(), was.len() + "Zoé".len());
        c.active(false);
        assert_eq!(c.a.st.field, None);
        c.active(true);
        assert_eq!(c.a.st.field, Some(Field::Name));
        c.key(VK_ESCAPE);
        assert_eq!(c.a.st.field, None);
        c.key(VK_ESCAPE);
        c.key(VK_TAB);
        let on = c.a.focus.expect("Tab goes nowhere").2;
        c.active(false);
        assert!(c.a.focus.is_none());
        c.active(true);
        assert_eq!(c.a.focus.map(|f| f.2), Some(on));

        // A mailbox is connected in the panel, wherever that began. A password lasts as long as its page.
        c.a.open(What::Settings(Page::Mail), None, None);
        c.a.act(Act::Post(crate::post::Post::Begin), c.a.keyboard());
        assert!(c.a.panel() == Some(&What::Mail) && c.a.st.guide.is_some());
        c.a.st.drafts.insert(Field::MailPassword, TextBox::new("secret"));
        c.a.close(false);
        assert_eq!(c.a.st.draft(Field::MailPassword), "");
        assert!(c.a.st.guide.is_none());
        c.active(true);
        c.a.open(What::Settings(Page::Look), None, None);

        // What it can be held by.
        let r = win::client(h);
        let part = |c: &mut Check, x: f32, y: f32| c.send(WM_NCHITTEST, 0, Check::at(r.x + x, r.y + y)) as u32;
        let (x, y) = c.find("Close");
        assert_eq!(part(&mut c, x, y), HTCLIENT);
        assert_eq!(part(&mut c, r.w / 2.0, 30.0), HTCAPTION);
        assert_eq!(part(&mut c, r.w / 2.0, r.h - 1.0), HTBOTTOM);
        assert_eq!(part(&mut c, r.w / 2.0, 200.0), HTCLIENT);

        // While Windows has the thread, the program goes on.
        let mut turns = 0;
        c.send(WM_ENTERSIZEMOVE, 0, 0);
        win::dispatch(&MSG { hwnd: hwnd(h), message: WM_TIMER, wParam: WPARAM(7), ..Default::default() }, &mut || turns += 1);
        c.send(WM_EXITSIZEMOVE, 0, 0);
        assert_eq!(turns, 1);

        // Another size, put away, and back.
        let (rest, _) = win::resting(h).unwrap();
        win::put(h, rect(rest.x + 40.0, rest.y - 60.0, rest.w + 200.0, rest.h + 150.0));
        c.a.run_for(100);
        assert_eq!((c.own().m.w, c.own().m.h), ((rest.w + 200.0) as i32, (rest.h + 150.0) as i32));
        c.shoot("look-larger");
        win::put(h, rect(rest.x, rest.y, 100.0, 100.0));
        c.a.run_for(100);
        assert!(c.own().ctx.w >= settings::LEAST.0 - 1.0 && c.own().ctx.h >= settings::LEAST.1 - 1.0, "{:?}", c.own().ctx.h);
        c.shoot("look-least");
        win::put(h, rest);
        c.a.act(Act::Minimize, c.a.keyboard());
        c.a.run_for(150);
        assert!(win::minimized(h) && c.a.st.wins.iter().any(|w| w.hwnd == h && w.minimized));
        c.a.set(|c| c.look.theme = Theme::Light);
        c.a.run_for(100);
        assert!(c.a.own.as_ref().unwrap().stale, "painted although nobody can see it");
        win::appear(h, false, true);
        c.a.run_for(150);
        assert!(!win::minimized(h) && !c.a.own.as_ref().unwrap().stale);

        // Changes that begin all over again for the bar.
        c.a.set(|c| c.general.language = "fr".into());
        c.a.run_for(120);
        assert_eq!(wins::title(h), "Réglages");
        c.shoot("look-light-fr");
        c.a.set(|c| c.general.size = Size::Large);
        c.a.run_for(200);
        assert_eq!((c.own().input, (c.own().m.w as f32 / rest.w * 100.0).round()), (h, 114.0));
        c.shoot("look-large");
        c.a.set(|c| c.general.size = Size::Normal);
        c.a.start_over();
        c.a.run_for(200);
        assert_eq!((c.own().input, c.own().m.w), (h, rest.w as i32));
        c.a.set(|c| (c.general.language, c.look.theme, c.look.glass) = ("en".into(), Theme::Dark, Glass::Live));
        c.a.run_for(120);
        c.shoot("look-glass");

        // The guide keeps its step.
        c.a.connecting(Connecting::Start);
        for _ in 0..2 {
            c.a.connecting(Connecting::Next);
        }
        c.shoot("guide");
        c.active(false);
        c.a.open(What::Home, None, None);
        c.a.close(false);
        c.active(true);
        assert_eq!(c.a.st.music.guide.as_ref().map(|g| g.step), Some(smooth_core::music::Step::Create));

        // For screen readers it is a window with a name and with buttons in it.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let e = u.ElementFromHandle(hwnd(h)).unwrap();
            let all = e.FindAll(TreeScope_Descendants, &u.CreatePropertyCondition(UIA_NamePropertyId, &BSTR::from("Appearance").into()).unwrap()).unwrap();
            let r = all.GetElement(0).unwrap().CurrentBoundingRectangle().unwrap();
            let press: IUIAutomationSelectionItemPattern = all.GetElement(0).unwrap().GetCurrentPattern(UIA_SelectionItemPatternId).unwrap().cast().unwrap();
            press.Select().unwrap();
            tx.send((e.CurrentName().unwrap().to_string(), e.CurrentControlType().unwrap(), r.top - win::client(h).y as i32)).unwrap();
        });
        let said = (0..100).find_map(|_| {
            c.a.run_for(50);
            rx.try_recv().ok()
        });
        let (name, kind, top) = said.expect("no answer for screen readers");
        assert_eq!((name.as_str(), kind), ("Settings", UIA_WindowControlTypeId));
        assert!((20..200).contains(&top), "{top}");
        c.a.run_for(100);
        assert_eq!(c.a.settings_page(), Some(Page::Look));

        // Quiet when nothing happens.
        c.a.run_for(1500);
        assert_eq!(c.a.dirty, 0);

        // Closed the way the bar and Windows do it, and back where it was.
        win::put(h, rest.offset(-90.0, 30.0));
        wins::close(h);
        c.a.run_for(200);
        assert!(c.a.own.is_none() && c.a.screens.own.is_none() && !wins::exists(h));
        assert!(c.a.st.wins.iter().all(|w| w.hwnd != h) && c.a.st.tasks.iter().all(|t| t.id != SETTINGS));
        c.a.open(What::Settings(Page::Look), None, None);
        assert_eq!(win::resting(c.own().input).unwrap().0, rest.offset(-90.0, 30.0));
        c.a.run_for(100);
        c.click("Close");
        assert!(c.a.own.is_none());
        assert_ne!(wins::pid(hwnd(wins::foreground())), std::process::id(), "the focus was taken");
    }
}
