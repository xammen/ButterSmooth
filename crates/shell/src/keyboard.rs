// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The language of the keyboard on the bar: when to look what it is, and changing it. Nothing runs in between.
use crate::app::App;
use crate::jobs::Msg;
use crate::state::State;
use crate::views::topic;
use smooth_core::config::{Config, Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::keyboard::writes_two_ways;
use smooth_platform::keyboard::{self, Ask, Now};
use smooth_platform::{keys, wins};
use std::sync::atomic::Ordering::Relaxed;

/// Is there anything to choose? With one language the widget is nowhere, and nobody is offered it.
pub fn several(st: &State) -> bool {
    st.languages > 1
}
/// The first time there is more than one, it stands beside the clock by itself. Whoever takes it off then has decided.
pub fn arrives(c: &mut Config) {
    if !std::mem::replace(&mut c.bar.keyboard_came, true) {
        let own = c.bar.screens.iter_mut().filter_map(|s| s.own.as_mut());
        own.for_each(|r| r.beside(Island::Keyboard, Island::Status));
        c.bar.row.beside(Island::Keyboard, Island::Status);
    }
}

impl App {
    /// See what is typed with, if anybody can see the answer.
    pub fn look_at_keyboard(&mut self) {
        if self.run.hands_off {
            return;
        }
        self.languages(keyboard::ids().len());
        let on = several(&self.st) && self.st.anywhere(Island::Keyboard);
        let seen = on && self.visible && !self.game;
        let two_ways = self.st.keyboard.layouts.iter().any(|l| writes_two_ways(l.id));
        keys::LANGUAGE.store(seen as u8 + (seen && two_ways) as u8, Relaxed);
        if !on {
            // Its thread ends with it.
            if self.to.keyboard.take().is_some() {
                self.st.keyboard = Default::default();
                self.dirty |= topic::KEYBOARD;
            }
        } else if seen {
            // A menu of ours has the keyboard only for a moment, and is about the window behind it.
            let window = if self.shown.menu.is_some() && self.before != 0 { self.before } else { wins::foreground() };
            self.ask_keyboard(Ask::Look(window));
        }
    }
    /// So many there are to choose from.
    pub fn languages(&mut self, n: usize) {
        if self.st.languages != n {
            self.st.languages = n;
            self.dirty |= topic::KEYBOARD | topic::VIEW;
        }
        if n > 1 && !self.st.cfg.bar.keyboard_came {
            self.set(arrives);
        }
    }
    fn ask_keyboard(&mut self, a: Ask) {
        let to = self.to.keyboard.get_or_insert_with(|| keyboard::start(self.link.post(Msg::Keyboard)));
        let _ = to.send(a);
    }
    /// Let the window the list was about be typed into with this.
    pub fn type_with(&mut self, id: isize) {
        self.ask_keyboard(Ask::Choose(self.st.keyboard.window, id));
    }
    pub fn typed_with(&mut self, now: Now) {
        if now.refused {
            self.say(tr("Keyboard language"), tr("This window runs as administrator, so only Windows can change its language: press Win+Space."));
        }
        self.st.keyboard = now;
        self.dirty |= topic::KEYBOARD;
    }
    /// Windows shows which language it is changing to. It may do that, only not on top of the bar.
    pub fn windows_shows_language(&mut self, h: isize) {
        self.look_at_keyboard();
        if self.game {
            return;
        }
        let Some(((x, y, w, tall), s)) = wins::place(h).and_then(|r| self.screens.iter().find(|s| s.m.id == r.1).map(|s| (r.0, s))) else { return };
        let m = &s.m;
        let high = ((crate::layout::strip(&self.st) + if s.ctx.docked { 0.0 } else { crate::layout::MARGIN }) * s.scale).ceil() as i32;
        let screen = [m.x, m.y, m.x + m.w, m.y + m.h];
        let bar = if self.st.cfg.bar.edge == Edge::Bottom { [screen[0], screen[3] - high, screen[2], screen[3]] } else { [screen[0], screen[1], screen[2], screen[1] + high] };
        if let Some((x, y)) = smooth_core::keyboard::off_the_bar([x, y, x + w, y + tall], bar, screen) {
            wins::put(h, x, y);
        }
    }
}

/// Made-up languages for pictures. The one with this number is typed with.
pub fn sample(st: &mut State, which: &[&str], now: usize) {
    use smooth_core::keyboard::Layout;
    let fr = smooth_core::i18n::language_code() == "fr";
    let one = |(n, w): (usize, &&str)| {
        let (language, region, code, name, keys) = match *w {
            "fr" => ("fr", "FR", "0000040c", if fr { "Français" } else { "French" }, if fr { "Français (traditionnel, AZERTY)" } else { "French (Legacy, AZERTY)" }),
            "bepo" => ("fr", "FR", "0002040c", if fr { "Français" } else { "French" }, if fr { "Français (standard, BÉPO)" } else { "French (Standard, BÉPO)" }),
            "ja" => ("ja", "JP", "00000411", if fr { "Japonais" } else { "Japanese" }, ""),
            _ => ("en", "US", "00000409", if fr { "Anglais" } else { "English" }, if fr { "États-Unis" } else { "US" }),
        };
        let s = |t: &str| t.to_string();
        Layout { id: n as isize + 1, language: s(language), region: s(region), name: s(name), keys: s(keys), code: s(code), short: String::new() }
    };
    let mut layouts: Vec<_> = which.iter().enumerate().map(one).collect();
    smooth_core::keyboard::label(&mut layouts);
    st.languages = layouts.len();
    if !several(st) {
        // As the program leaves it.
        st.keyboard = Default::default();
        return;
    }
    st.keyboard = Now { window: 1, id: now as isize + 1, sign: (which.get(now) == Some(&"ja")).then_some("あ"), layouts, refused: false };
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Row;
    use Island::*;
    #[test]
    fn it_comes_once_and_stays_away_when_it_was_taken_off() {
        let mut c = Config::default();
        c.bar.screens = vec![smooth_core::screens::OnScreen { id: "a".into(), own: Some(Row { order: vec![Status, Apps], ..Default::default() }), off: false }];
        arrives(&mut c);
        assert_eq!(c.bar.order, [Apps, Music, System, Keyboard, Status]);
        assert_eq!(c.bar.screens[0].own.as_ref().unwrap().order, [Keyboard, Status, Apps]);
        c.bar.remove(Keyboard);
        let mut c = Config::parse(&toml(&c));
        arrives(&mut c);
        assert_eq!(c.bar.order, [Apps, Music, System, Status]);
    }
    #[test]
    fn it_does_not_part_what_is_joined() {
        let mut c = Config::default();
        c.bar.join(System, Status, true);
        arrives(&mut c);
        assert_eq!(c.bar.order, [Apps, Music, Keyboard, Status, System]);
        assert!(c.bar.together(System, Status));
    }
    #[test]
    fn with_one_language_there_is_nothing_of_it() {
        use crate::ui::Ctx;
        crate::reel::on_stage();
        let gfx = smooth_compose::Gfx::new().unwrap();
        let ctx = Ctx { docked: false, apps: 0, monitor: 1, w: 1920.0, h: 1080.0, widths: Default::default(), room: Default::default(), lines: 0, runs: 0, mail: true, night: false };
        let mut st = crate::render::demo(true, None, None);
        st.cfg.bar.order.push(Keyboard);
        let wide = |st: &State| crate::views::bar::size(st, &gfx.shared, ctx, Keyboard).0;
        sample(&mut st, &["fr", "en"], 0);
        let fr = wide(&st);
        sample(&mut st, &["fr", "en"], 1);
        assert!(fr > 20.0 && wide(&st) == fr, "the clock stays where it is, whatever is typed with");
        st.keyboard = Default::default();
        assert_eq!(wide(&st), 0.0);
        // Not even while it is arranged, when every other widget has its buttons.
        st.arranging = Some(1);
        assert_eq!(wide(&st), 0.0);
    }
    fn toml(c: &Config) -> String {
        let at = std::env::temp_dir().join(format!("butter-keyboard-{}.toml", std::process::id()));
        c.save(&at).unwrap();
        let text = std::fs::read_to_string(&at).unwrap();
        let _ = std::fs::remove_file(at);
        text
    }
}
