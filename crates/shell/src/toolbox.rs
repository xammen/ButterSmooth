// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! The toolbox in the bar: one button, and the tools that come out beside it, in the bar itself.
use crate::app::App;
use crate::jobs::Msg;
use crate::shoot::Aim;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::{Config, Island};
use smooth_core::hotkey::{takes, Combo};
use smooth_core::i18n::tr;
use smooth_platform::{keys, util};

/// As it stands on the keyboard.
fn written(c: Combo) -> String {
    let with = [(c.win, "Win"), (c.ctrl, "Ctrl"), (c.alt, "Alt"), (c.shift, "Shift")];
    let mut all: Vec<String> = with.iter().filter(|w| w.0).map(|w| crate::ui::keys(w.1)).collect();
    all.push(keys::name(c.vk));
    all.join(" + ")
}

/// What is in it, in the order it stands in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Shot,
    Read,
    Dictate,
}
impl Tool {
    /// Only what works. The next one goes to the end, and has its place in the bar by being here.
    pub const ALL: &'static [Tool] = &[Tool::Shot, Tool::Read, Tool::Dictate];
    pub fn name(self) -> &'static str {
        match self {
            Tool::Shot => tr("Take a screenshot"),
            Tool::Read => tr("Read a text"),
            Tool::Dictate => tr("Dictate"),
        }
    }
    /// The key somebody has chosen for it.
    pub fn key(self, c: &Config) -> &str {
        match self {
            Tool::Shot => &c.tools.shot_key,
            Tool::Read => &c.tools.text_key,
            Tool::Dictate => &c.tools.talk_key,
        }
    }
    fn key_mut(self, c: &mut Config) -> &mut String {
        match self {
            Tool::Shot => &mut c.tools.shot_key,
            Tool::Read => &mut c.tools.text_key,
            Tool::Dictate => &mut c.tools.talk_key,
        }
    }
}

#[derive(Default)]
pub struct Toolbox {
    /// The screen on whose bar it is open.
    pub open: Option<isize>,
    /// The tool somebody chooses a key for.
    pub hears: Option<Tool>,
    /// What there is to say of the key of each tool.
    pub keys: [Key; Tool::ALL.len()],
    /// Where screenshots go.
    pub folder: String,
}

#[derive(Default)]
pub struct Key {
    /// As it is written on the keyboard, or nothing.
    pub name: String,
    /// What somebody loses with it, or why it does not work.
    pub note: Option<String>,
}

impl State {
    pub fn unfolds(&self, monitor: isize) -> bool {
        self.toolbox.open == Some(monitor) && !self.arranges(monitor)
    }
}

impl App {
    /// A click on the button: the tools come out, or go back.
    pub fn toolbox(&mut self, monitor: isize) {
        if self.st.toolbox.open == Some(monitor) {
            return self.fold_tools(true);
        }
        self.drawing_waits();
        if self.shown.panel.is_some() {
            self.close(false);
        }
        self.hide_tip();
        self.st.toolbox.open = Some(monitor);
        self.dirty |= topic::VIEW;
        // For the Escape key, and to hear of a click somewhere else.
        self.take_keyboard(monitor);
    }
    /// They go back. `back`: the keyboard goes back as well, to whoever had it.
    pub fn fold_tools(&mut self, back: bool) {
        if self.st.toolbox.open.take().is_none() {
            return;
        }
        self.hide_tip();
        self.dirty |= topic::VIEW;
        if back && !self.walking {
            self.return_keyboard();
            self.before = 0;
        }
    }
    /// Where screenshots go, for the page that shows it and nobody else: Windows may have to ask another computer for that.
    pub fn tool_folder(&mut self) {
        if self.settings_page() != Some(Page::Bar) || !self.st.anywhere(Island::Toolbox) {
            return;
        }
        let own = self.st.cfg.tools.folder.trim();
        if !own.is_empty() {
            return self.st.toolbox.folder = own.into();
        }
        let link = self.link.clone();
        util::thread("folder", move || {
            let f = smooth_platform::screen::folder(false).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                if a.st.cfg.tools.folder.trim().is_empty() {
                    a.st.toolbox.folder = f;
                    a.dirty |= topic::VIEW;
                }
            })));
        });
    }
    /// Take the keys somebody has chosen for the tools, and none but those. While one is being chosen none works, or it could not be
    /// chosen again.
    pub fn tool_keys(&mut self) {
        for (n, tool) in Tool::ALL.iter().enumerate() {
            let id = crate::win::HOTKEYS + n as i32;
            keys::release(self.link_host(), id);
            let c = Combo::read(tool.key(&self.st.cfg));
            let works = |c| self.run.hands_off || self.run.trial || keys::reserve(self.link_host(), id, c);
            self.st.toolbox.keys[n] = c.map_or(Key::default(), |c| {
                let refused = self.st.toolbox.hears.is_none() && !works(c);
                Key { name: written(c), note: if refused { Some(tr("Another program has this key already. Choose another one.").into()) } else { takes(c, keys::types(c)) } }
            });
        }
        self.dirty |= topic::VIEW;
    }
    /// Somebody chooses a key for a tool, or no longer.
    pub fn choose_key(&mut self, t: Option<Tool>) {
        if self.st.toolbox.hears == t {
            return;
        }
        self.st.toolbox.hears = t;
        crate::win::hear(t.is_some());
        self.tool_keys();
    }
    pub fn key_chosen(&mut self, vk: u16) {
        let Some(t) = self.st.toolbox.hears else { return };
        // In a test nobody holds anything: letters come with Ctrl and Shift there.
        let held = vk >= 0x30;
        let c = if self.run.hands_off { Combo { ctrl: held, alt: false, shift: held, win: false, vk } } else { keys::with_held(vk) };
        let plain = !(c.ctrl || c.alt || c.win);
        let new = match vk {
            0x1B if plain => return self.choose_key(None),
            0x08 | 0x2E if plain => String::new(),
            _ if c.usable() => c.write(),
            // Ctrl on its own, on the way to the whole of it, or a letter that is for writing.
            _ => return,
        };
        self.set(|cfg| {
            for o in Tool::ALL {
                // It can only do one thing.
                if *o == t || o.key(cfg) == new {
                    *o.key_mut(cfg) = if *o == t { new.clone() } else { String::new() };
                }
            }
        });
        self.choose_key(None);
    }
    pub fn tool_called(&mut self, n: usize) {
        if let Some(t) = Tool::ALL.get(n) {
            self.use_tool(*t, self.here());
        }
    }
    pub fn use_tool(&mut self, tool: Tool, monitor: isize) {
        self.fold_tools(false);
        // Whoever dictates has the bar until they are done, and the key that began it ends it.
        if self.dictates() {
            if tool == Tool::Dictate {
                self.speak(crate::dictation::Speak::Write, monitor);
            }
            return;
        }
        match tool {
            Tool::Shot => self.begin_shot(Aim::Area, monitor),
            Tool::Read => self.begin_shot(Aim::Text, monitor),
            Tool::Dictate => self.begin_dictation(monitor),
        }
    }
}
