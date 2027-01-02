// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
//! Screenshots and text from the screen: what is chosen in the bar, and what becomes of it.
use crate::app::{App, Tick};
use crate::guise::Guise;
use crate::jobs::{Copied, Link, Msg};
use crate::overlay::{Overlay, Panel, Slot};
use crate::state::{Act, State, What};
use crate::views::topic;
use crate::win::{self, Button, Ev};
use drawing::Drawn;
#[cfg(test)]
pub use drawing::PACE;
#[cfg(test)]
pub use opening::Opening;
use sheet::{Sheet, Text};
use smooth_compose::curtain::Frame;
use smooth_core::afloat;
use smooth_core::capture::{pane_at, seen_whole, Area, Pane, DRAG, LEAST};
use smooth_core::color::Color;
use smooth_core::config::{Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::sketch::{History, Look};
use smooth_core::stash::StashKind;
use smooth_core::{rect, Rect};
use smooth_platform::image::{self, Pixels};
use smooth_platform::ocr::{self, Line};
use smooth_platform::screen::{self, Still, Wanted};
use smooth_platform::{clipboard, trace, util, wins};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Relaxed, SeqCst},
};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod drawing;
#[cfg(test)]
pub use drawing::MUTE;
mod file;
mod floats;
mod loose;
pub use floats::{Part, DARK};
#[cfg(test)]
pub use floats::{Seen, BREAKS, FIELD, GIVEN, LATE};
mod keeping;
mod opening;
pub use loose::Loose;
mod sheet;
mod theirs;
pub use theirs::Snip;
#[cfg(test)]
pub use theirs::BINNED;

/// What is to be taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aim {
    #[default]
    Area,
    Screen,
    Text,
    Color,
}
pub use smooth_core::sketch::Pen;
/// What one can do in the bar while it lasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shooting {
    Aim(Aim),
    Pen(Pen),
    Ink(usize),
    Size(usize),
    Undo,
    Redo,
    /// What is selected goes away.
    Delete,
    /// The text on it.
    Copy,
    Cancel,
    Keep,
    /// It is not there any more, but what was drawn on the one with this number is.
    Resume(u64),
}
/// What the bar says of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Text(String),
    NoText,
    Color(String),
    Trouble(&'static str, &'static str),
}
pub use smooth_core::capture::INKS;

/// As far as the bar has to know.
pub struct Shoot {
    pub aim: Aim,
    pub pen: Pen,
    pub ink: usize,
    pub size: usize,
    /// There is something to take back, or to do once more.
    pub undo: bool,
    pub redo: bool,
    /// Something that was drawn is selected.
    pub held: bool,
    /// What is drawn or selected has a colour and a size.
    pub paints: bool,
    pub said: Option<Said>,
    /// Where the picture somebody draws on lies on its screen, in units: as much of it as can be seen. Its tools are right below that.
    pub lies: Option<Rect>,
    /// The pictures in our list that have marks which nobody has kept, and their numbers.
    pub drafts: Vec<(String, u64)>,
}
impl Default for Shoot {
    fn default() -> Shoot {
        Shoot { aim: Aim::default(), pen: Pen::default(), ink: 0, size: 1, undo: false, redo: false, held: false, paints: true, said: None, lies: None, drafts: vec![] }
    }
}
/// A picture that was taken: what it takes to draw on it once more.
#[derive(Clone)]
struct Taken {
    id: u64,
    /// The bar that has the tools while somebody draws on it.
    home: isize,
    /// Windows has taken it, and may have saved it by itself.
    snip: Option<Arc<Snip>>,
    screen: isize,
    /// Where it was on the desktop.
    at: Area,
    /// Pixels for a unit of the interface there.
    k: f32,
    /// The corners, in units of the interface.
    round: f32,
    /// How large its pixels were while it was drawn on: a line is as thick as it was seen.
    zoom: f32,
    under: Under,
    edits: History,
    /// What was drawn on it when somebody was called away. It is on no copy of the picture yet, and there again when they come back.
    aside: Option<History>,
    /// It still looks like this. Kept with something else drawn on it, it is given a new one, and whatever still has the old one, wherever the
    /// picture has gone meanwhile, is late: something may be covered by now.
    look: Arc<AtomicBool>,
}
/// What the marks lie on.
#[derive(Clone)]
enum Under {
    /// For the moment it takes to pack it.
    Plain(Arc<Pixels>),
    Packed(Arc<Vec<u8>>),
}

/// What comes by itself after a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The picture has flown to where it is drawn on.
    Homed,
    /// What the bar says has been read, and what was marked on the screen has been seen.
    Said,
    Marked,
    /// The screens are as bright again as they were.
    Faded,
    /// Nobody has touched a new picture for long enough.
    Leaves,
    /// What was drawn on a picture and never kept is forgotten.
    Forgotten,
}

/// What is to be done with a picture.
struct Order {
    picture: Box<dyn FnOnce() -> Option<Arc<Pixels>> + Send>,
    pack: keeping::Pack,
    copy: bool,
    /// It is in our list, but the text that somebody copied from it is what stays in the clipboard.
    text: bool,
    file: keeping::Fate,
    /// Something on it is not to be seen any more, so no copy from before may stay.
    covers: bool,
    /// What Windows may have saved of it, and whether it is still just that.
    snip: Option<Arc<Snip>>,
    as_is: bool,
}
/// A window by itself, also where others lie over it.
#[derive(Clone)]
enum Alone {
    Asked,
    There(Arc<Pixels>),
    /// Its program did not answer, or with something else.
    Failed,
}
/// Somebody wants a part of a window that others cover, and its program has not answered yet.
#[derive(Clone, Copy)]
struct Wish {
    screen: isize,
    pane: Pane,
    /// Its text, and not the picture.
    text: bool,
}
/// A text or a colour on its way into the clipboard.
struct Copying {
    n: u64,
    /// As long as this is so it may still get there.
    wanted: Arc<AtomicBool>,
    /// What was read is still marked on the screen, and only then it is said what came of it.
    marks: bool,
    came: Option<Said>,
    /// Nobody waits to hear of it any more.
    quiet: bool,
}
/// Where copies of a picture went that somebody may still cover something on.
struct Trail {
    id: u64,
    /// How often it was given away, and up to which of those it is known what came of it.
    turn: u32,
    done: u32,
    /// In our own list.
    files: Vec<String>,
    /// Something on it has been covered, and there may still be a copy without that.
    owes: bool,
}

/// A picture that nobody sees any more, with marks on it that nobody has kept, and all it takes to go on with it. In our list it is
/// `file`, and it is forgotten after a while, or with that.
struct Draft {
    all: floats::Bundle,
    trail: Option<Trail>,
    file: String,
    until: Instant,
}

/// All that is there while a picture is taken, and what is kept of the last one.
#[derive(Default)]
pub struct Work {
    /// Which go this is: what comes too late for one is not taken for another.
    go: u64,
    pub opening_took: Option<opening::Opening>,
    /// It was called by the keys of Windows' own tool, which takes its place if it does not come.
    stands_in: bool,
    /// How often that one was asked for.
    pub handed_on: u32,
    /// When the keys of Windows' tool were pressed for which it has come.
    snipped_at: Option<Instant>,
    home: isize,
    sheets: Vec<Sheet>,
    /// A screen each that gets dark already while its picture is on the way. They let every click through, and are on no picture.
    dusks: Vec<Sheet>,
    panes: Vec<Pane>,
    /// The same once the screens were taken, as soon as that is known.
    after: Option<Vec<Pane>>,
    /// Where the button went down, and what was drawn since then.
    from: Option<(usize, (i32, i32))>,
    picked: Option<Area>,
    over: Option<Pane>,
    /// Windows that others cover, each by itself.
    alone: HashMap<isize, Alone>,
    wish: Option<Wish>,
    drawn: Option<Drawn>,
    /// The words somebody is writing on it.
    set: Option<drawing::Set>,
    /// And which words these are: with every caption that is opened there is one more.
    caption: u64,
    /// The picture somebody draws on. Something is on it that no copy has yet: `waits`.
    last: Option<Taken>,
    waits: bool,
    /// It is on its way there.
    pub opening: bool,
    filing: Option<(u64, Receiver<keeping::Filed>)>,
    /// How long it took, for those who measure: until a picture was in the clipboard, and until it could be drawn on.
    pub took: [Option<Duration>; 2],
    released: Option<Instant>,
    /// How many pictures there have been.
    shots: u64,
    /// Which opening of a picture this is.
    opened: u64,
    trail: Vec<Trail>,
    /// Whoever ends the program waits for these files.
    saves: Vec<Receiver<()>>,
    hurry: Arc<theirs::Hurry>,
    drafts: Vec<Draft>,
    /// Those that are over the screens, and the one of them that is drawn on.
    floats: floats::Floats,
    on_float: Option<floats::On>,
    /// Closed before it was known what came of them.
    parting: Vec<floats::Bundle>,
    copying: Option<Copying>,
    /// The text of the picture is being read to be copied. Once this says no it is not wanted any more.
    reads: Option<Arc<AtomicBool>>,
    /// The text of the picture somebody draws on is in the clipboard, under this number, and nothing was drawn since then.
    text_there: Option<u32>,
    /// What there is to say once nobody chooses or draws any more.
    unsaid: Vec<Said>,
    copies: u64,
}
/// All of a screenshot that another program has taken, and what is known of its file. It is not packed yet.
pub struct Shot {
    picture: Arc<Pixels>,
    pub snip: Arc<Snip>,
    /// Whatever is done with it waits for what `Keeps` still does, and not the one who does it.
    filing: Receiver<keeping::Filed>,
}
/// Whoever shows one still packs it and writes it down for the list.
#[must_use]
pub struct Keeps {
    /// Which picture it has become, or 0 if it is not shown.
    id: Arc<AtomicU64>,
    over: SyncSender<keeping::Filed>,
}
impl Shot {
    pub fn shown(link: &Link, picture: Arc<Pixels>, snip: Arc<Snip>) -> Keeps {
        let ((over, filing), id) = (sync_channel(1), Arc::new(AtomicU64::new(0)));
        let (s, which) = (Shot { picture, snip, filing }, id.clone());
        link.send(Msg::Then(Box::new(move |a: &mut App| which.store(a.snip_comes(s).unwrap_or(0), SeqCst))));
        Keeps { id, over }
    }
}
impl Keeps {
    /// `kept`: nothing, if it could not be written down.
    pub fn done(self, link: &Link, png: Option<Vec<u8>>, kept: Option<Copied>) {
        let Keeps { id, over } = self;
        link.send(Msg::Then(Box::new(move |a: &mut App| match id.load(SeqCst) {
            0 => kept.into_iter().for_each(|k| a.copied(k)),
            // The first turn of it, as with one of our own.
            id => a.shot_kept(keeping::Kept { id, turn: 1, covers: false, packed: png.map(Arc::new), trouble: None, listed: kept, saved: false, goes: false }),
        })));
        // Only now, so that what comes of the next turn is never heard before this.
        drop(over);
    }
}
impl Work {
    /// Everything that covers a screen now, with a picture or without.
    #[cfg(test)]
    pub fn covers(&self) -> Vec<isize> {
        self.dusks.iter().chain(&self.sheets).map(|s| s.win).collect()
    }
    /// The bar has been painted anew.
    pub fn bar_is_there(&mut self) {
        if let Some(o) = self.opening_took.as_mut().filter(|o| o.bar.is_none()) {
            o.bar = Some(o.now());
        }
    }
    /// Something begins that the end of the program waits for: whoever does it says so here when it is done.
    fn saving(&mut self) -> SyncSender<()> {
        let (over, done) = sync_channel(1);
        self.saves.retain(|s| s.try_recv() == Err(TryRecvError::Empty));
        self.saves.push(done);
        over
    }
    fn sheet(&mut self, monitor: isize) -> Option<&mut Sheet> {
        self.sheets.iter_mut().find(|s| s.m.id == monitor && s.leaves.is_none())
    }
    /// Nothing of a screen is kept any more.
    pub fn is_empty(&self) -> bool {
        self.sheets.is_empty() && self.drawn.is_none() && self.alone.is_empty() && self.panes.is_empty()
    }
    /// This part of a window is on the photograph as it is.
    fn seen(&self, win: isize, part: Area) -> bool {
        self.after.as_ref().is_some_and(|a| seen_whole(&self.panes, a, win, part))
    }
    /// Something lies over a screen and takes the clicks there.
    fn lies_there(&self) -> bool {
        self.sheets.iter().any(|s| s.leaves.is_none())
    }
    #[cfg(test)]
    pub fn roots(&self) -> Vec<(isize, windows::UI::Composition::ContainerVisual)> {
        self.sheets.iter().map(|s| (s.m.id, s.curtain.root.clone())).collect()
    }
    #[cfg(test)]
    pub fn windows(&self) -> Vec<(isize, isize)> {
        self.sheets.iter().filter(|s| s.leaves.is_none()).map(|s| (s.m.id, s.win)).collect()
    }
    #[cfg(test)]
    pub fn view(&self) -> Option<(Rect, f32)> {
        self.drawn.as_ref().map(|d| (d.view, d.zoom))
    }
    #[cfg(test)]
    pub fn desk(&self) -> Option<&smooth_core::sketch::Desk> {
        self.drawn.as_ref().map(|d| &d.desk)
    }
    #[cfg(test)]
    pub fn has_read(&self, monitor: isize) -> bool {
        self.sheets.iter().any(|s| s.m.id == monitor && matches!(s.text, Text::There(_)))
    }
}

/// So dark is the screen around what is chosen, and around what somebody draws on.
pub const DIM: f32 = 0.46;
pub const DARKER: f32 = 0.62;
/// How long the bar says what became of it.
const SAID: u64 = 2300;
/// What was read stays marked for a moment, so that one sees what it was.
const MARKED: u64 = 620;
/// How long what was drawn on a picture can be found again once that has been closed.
const DRAFT: u64 = 60 * 60 * 1000;
/// A program that is asked for a picture of its window gets this long.
const PRINT: Duration = Duration::from_millis(300);
/// All of a screen lies a little inside of it, or its frame would not be seen.
const INSIDE: i32 = 3;

impl App {
    pub fn begin_shot(&mut self, aim: Aim, monitor: isize) {
        if self.work.opening || matches!(self.st.guise, Some((_, Guise::Pick | Guise::Edit))) || self.work.drawn.is_some() {
            return;
        }
        if wins::game_running() && !self.run.hands_off {
            // Windows gives nobody a picture of it, and black would be worse than nothing.
            return self.say(tr("No picture of this game"), tr("It has the screen to itself. Set it to a borderless window, then it works."));
        }
        self.close(false);
        self.cancel(Tick::Shot(Due::Said));
        self.work.sheets.clear();
        self.work.dusks.clear();
        self.work.stands_in = false;
        util::step_up();
        // What comes now is newer than a text that is still being read.
        self.reads_text(None);
        let go = self.work.go + 1;
        self.work.go = go;
        (self.work.opening_took, self.work.home, self.work.took) = (Some(opening::Opening::new(win::waited())), monitor, [None; 2]);
        self.st.shoot.aim = aim;
        self.st.shoot.said = None;
        let mut screens = self.displays();
        // The one somebody looks at first.
        screens.sort_by_key(|m| m.id != monitor);
        let ours: Vec<isize> = self.screens.iter().flat_map(|s| [s.show, s.input]).collect();
        let bars: Vec<(isize, Vec<Area>)> = self.screens.iter().map(|s| (s.m.id, vec![strip_of(s, &self.st)])).collect();
        let (link, ids) = (self.link.clone(), screens.iter().map(|m| m.id).collect::<Vec<_>>());
        // What floats is on the photograph like any window. But nobody means it when they choose a window, and it covers none.
        let but = [&ours[..], &self.float_windows()].concat();
        util::eager_thread("still", move || {
            let panes = screen::panes(&but, &screens);
            let known = Instant::now();
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                if a.work.go == go {
                    a.work.panes = panes;
                    // One of ours may have been quicker than the question.
                    a.work.panes.retain(|p| a.work.dusks.iter().chain(&a.work.sheets).all(|s| s.win != p.win));
                    if let Some(o) = &mut a.work.opening_took {
                        o.panes = o.at(known);
                    }
                }
            })));
            let all = screens.clone();
            let wanted = screens.into_iter().map(|m| Wanted { bar: bars.iter().find(|b| b.0 == m.id).map(|b| b.1.clone()).unwrap_or_default(), screen: m }).collect();
            let steps = screen::take(wanted, ours.clone(), |id, still| {
                let copied = Instant::now();
                link.send(Msg::Then(Box::new(move |a: &mut App| a.frozen(go, id, still, copied))));
            });
            let after = screen::panes(&but, &all);
            link.send(Msg::Then(Box::new(move |a: &mut App| a.taken_all(go, after, steps))));
        });
        self.turn_into(monitor, Some(Guise::Pick));
        self.take_keyboard(monitor);
        if let Some(o) = &mut self.work.opening_took {
            o.keys = o.now();
        }
        crate::uia::announce(self, tr("Choose what to take. Escape ends it."));
        // Once this turn is done with, the nearest screen first.
        for id in ids {
            self.link.send(Msg::Then(Box::new(move |a: &mut App| a.darken(go, id))));
        }
    }
    /// It gets dark at once: the pictures take a while, longer the busier the PC is. What is seen through it is the screen as it is.
    fn darken(&mut self, go: u64, id: isize) {
        if self.work.go != go || !self.picking() || self.work.sheets.iter().any(|s| s.m.id == id) {
            return;
        }
        let Some(s) = self.displays().into_iter().find(|m| m.id == id).and_then(|m| self.sheet_for(&m).ok()) else { return };
        // If it can be seen on the picture it waits for that, as if it were not there yet.
        if win::unseen(s.win, true) && s.curtain.dim(DIM, &self.motion).is_ok() {
            win::through(s.win);
            win::visible(s.win, true);
            if let Some(o) = &mut self.work.opening_took {
                o.dark.push(o.now());
            }
        }
        self.work.dusks.push(s);
    }
    /// Whether a screenshot can begin now.
    pub fn may_shoot(&self) -> bool {
        !self.game && !self.screens.is_empty() && !self.dictates() && !self.work.opening && self.work.drawn.is_none() && (self.run.hands_off || !wins::game_running())
    }
    /// Win+Shift+S, for somebody who has given it to the bar. Whoever presses it gets a screenshot, if need be from Windows.
    pub fn snip_by_key(&mut self) {
        if self.picking() {
            return;
        }
        if self.may_shoot() {
            self.begin_shot(Aim::Area, self.here());
        }
        if self.picking() {
            self.work.stands_in = true;
        } else {
            self.hand_on();
        }
    }
    fn hand_on(&mut self) {
        (self.work.stands_in, self.work.handed_on) = (false, self.work.handed_on + 1);
        if !self.run.hands_off {
            smooth_platform::keys::snip_begins();
            self.native(windows::Win32::UI::Input::KeyboardAndMouse::VK_S, true);
        }
    }
    /// Another window is in front. If it is the screenshot tool of Windows, for the first time since its keys: that is how long it took.
    pub fn snipping_came(&mut self) {
        let Some(ms) = smooth_platform::keys::snip_ms().filter(|ms| trace::on() && *ms < 20_000) else { return };
        let keys = Instant::now() - Duration::from_millis(ms);
        // The same press is counted to some milliseconds.
        if self.work.snipped_at.is_some_and(|t| keys.saturating_duration_since(t) < Duration::from_millis(40)) {
            return;
        }
        let front = util::hwnd(wins::foreground());
        if util::process_path(wins::pid(front)).is_some_and(|p| p.to_lowercase().ends_with(r"\snippingtool.exe")) {
            self.work.snipped_at = Some(keys);
            trace::late(&format!("screenshot by Windows: its tool is in front {ms} ms after the keys"));
        }
    }
    fn picking(&self) -> bool {
        matches!(self.st.guise, Some((_, Guise::Pick)))
    }
    /// Whatever has come up or moved while the screens were taken may be on the photograph, so there the program itself is asked.
    fn taken_all(&mut self, go: u64, mut after: Vec<Pane>, steps: [Instant; 3]) {
        if self.work.go != go || !self.picking() {
            return;
        }
        if let Some(o) = &mut self.work.opening_took {
            (o.before, o.over) = (steps.map(|t| o.at(t)), Some(o.now()));
            trace::late(&o.line());
        }
        // Those are there by now as well.
        after.retain(|p| self.work.sheets.iter().all(|s| s.win != p.win));
        self.work.after = Some(after);
        if let Some(p) = self.work.over {
            self.look_alone(p.win);
        }
    }
    /// The screen as it was when the tool was called.
    fn frozen(&mut self, go: u64, id: isize, still: Option<Still>, copied: Instant) {
        if self.work.go != go || !self.picking() {
            return;
        }
        let Some(still) = still else {
            self.end_pick();
            if self.work.stands_in {
                return self.hand_on();
            }
            return self.tell(Said::Trouble(tr("No picture of the screen"), tr("Windows did not give one.")));
        };
        let Some(m) = self.displays().into_iter().find(|m| m.id == id).filter(|m| (m.w as u32, m.h as u32) == (still.all.w, still.all.h)) else { return };
        let got = Instant::now();
        let dusk = self.work.dusks.iter().position(|s| s.m.id == id).map(|n| self.work.dusks.remove(n));
        let dark = dusk.as_ref().is_some_and(|s| win::is_visible(s.win));
        let made = dusk.map_or_else(|| self.sheet_for(&m), Ok).and_then(|mut s| {
            s.curtain.freeze(&still.all.bgra)?;
            if !dark {
                s.curtain.dim(DIM, &self.motion)?;
            }
            s.still = Some(Arc::new(still));
            Ok(s)
        });
        match made {
            Ok(s) => {
                if dark {
                    win::solid(s.win);
                }
                win::unseen(s.win, false);
                win::visible(s.win, true);
                self.work.sheets.push(s);
                if let Some(o) = &mut self.work.opening_took {
                    o.screens.push([o.at(copied), o.at(got), o.now()]);
                }
                self.read_ahead();
            }
            Err(e) => {
                smooth_core::report::slip("the screen could not be shown as it was", Some(e.code().0));
                self.end_pick();
                if self.work.stands_in {
                    self.hand_on();
                }
            }
        }
    }
    fn sheet_for(&self, m: &util::Monitor) -> windows::core::Result<Sheet> {
        let bar = self.screen(m.id);
        let under = bar.map_or(vec![], |s| vec![s.show, s.input]);
        Sheet::new(&self.gfx, m, bar.map_or(m.scale * self.st.size(), |s| s.scale), &under)
    }
    /// For the text tool all of a screen is read while somebody is still aiming, and their drag only has to choose from that.
    fn read_ahead(&mut self) {
        if self.st.shoot.aim != Aim::Text || !self.picking() {
            return;
        }
        let at = if self.run.hands_off { self.last } else { self.pointer() };
        let here = self.work.sheets.iter().position(|s| s.area().contains(at.0, at.1)).or_else(|| self.work.sheets.iter().position(|s| s.m.id == self.work.home));
        let (Some(n), go) = (here, self.work.go) else { return };
        let s = &mut self.work.sheets[n];
        let (Text::Unread, Some(still), id) = (&s.text, s.still.clone(), s.m.id) else { return };
        s.text = Text::Coming;
        let link = self.link.clone();
        util::urgent_thread("read", move || {
            let read = ocr::words(&still.all).map_or(Text::Failed, Text::There);
            drop(still);
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                if a.work.go == go && a.picking() {
                    if let Some(s) = a.work.sheet(id) {
                        s.text = read;
                    }
                    if a.work.picked.is_some() {
                        a.aim_at(a.last);
                    }
                }
            })));
        });
    }

    // The pointer over a screen that stands still.

    /// Something happened over one of the sheets. Says whether it did.
    pub fn over_sheet(&mut self, e: &Ev) -> bool {
        let (Ev::Move(h, ..) | Ev::Leave(h) | Ev::Press(h, ..) | Ev::Release(h, ..) | Ev::Wheel(h, ..) | Ev::Aside(h, ..)) = e else {
            if *e == Ev::Lost && !win::captured() && !self.run.hands_off {
                self.work.from = None;
                self.work.picked = None;
                self.hand_lost();
            }
            return false;
        };
        let Some(n) = self.work.sheets.iter().position(|s| s.win == *h) else { return false };
        if self.work.sheets[n].leaves.is_some() {
            return true;
        }
        match *e {
            Ev::Move(_, x, y) => {
                self.last = (x, y);
                if let Some(n) = self.pointer.and_then(|p| self.screens.iter().position(|s| s.input == p.0)) {
                    // It was on the bar just before.
                    self.point(n, None);
                }
                if self.picking() {
                    win::cursor(win::Cursor::Cross);
                    self.aim_at((x, y));
                } else {
                    self.draw_to((x, y));
                }
            }
            Ev::Leave(_) if self.work.from.is_none() && self.picking() => self.aim_off(n),
            Ev::Press(_, Button::Right, ..) => self.shoot(Shooting::Cancel, self.work.home),
            Ev::Press(h, Button::Left, x, y) => {
                self.last = (x, y);
                if self.st.guise.is_some() {
                    // Somebody was in another window for a moment.
                    self.take_keyboard(self.work.home);
                }
                win::capture(Some(h));
                if self.picking() {
                    (self.work.from, self.work.picked) = (Some((n, (x, y))), None);
                } else {
                    self.draw_from((x, y));
                }
            }
            Ev::Release(_, Button::Left, x, y) => {
                self.last = (x, y);
                win::capture(None);
                self.work.released = Some(Instant::now());
                if self.picking() {
                    self.picked_at((x, y));
                } else {
                    self.drawn((x, y));
                }
            }
            _ => {}
        }
        true
    }
    fn aim_off(&mut self, n: usize) {
        let m = self.motion;
        if let Some(s) = self.work.sheets.get(n) {
            let _ = s.bright(None, true, &m).and_then(|_| s.curtain.put_away(&m));
        }
        self.work.over = None;
    }
    /// How much of the screen the bar has for itself, in units of the interface.
    fn room_below(&self, monitor: isize) -> f32 {
        if self.screen(monitor).is_some() && self.st.cfg.bar.edge == Edge::Bottom {
            60.0
        } else {
            6.0
        }
    }
    fn aim_at(&mut self, at: (i32, i32)) {
        let (m, aim) = (self.motion, self.st.shoot.aim);
        let here = match self.work.from {
            Some((n, _)) => n,
            None => match self.work.sheets.iter().position(|s| s.leaves.is_none() && s.area().contains(at.0, at.1)) {
                Some(n) => n,
                None => return,
            },
        };
        for n in (0..self.work.sheets.len()).filter(|n| *n != here) {
            self.aim_off(n);
        }
        let keep = self.room_below(self.work.sheets[here].m.id);
        if let Some((_, from)) = self.work.from {
            let s = &mut self.work.sheets[here];
            let all = s.area();
            let to = (at.0.clamp(all.x, all.right()), at.1.clamp(all.y, all.bottom()));
            let a = Area::between(from, to);
            if !matches!(aim, Aim::Area | Aim::Text) || self.work.picked.is_none() && a.w + a.h <= DRAG {
                return;
            }
            self.work.picked = Some(a);
            let _ = s.curtain.instead(None).and_then(|_| s.bright(Some((a, Frame::Area)), false, &m));
            if aim == Aim::Text {
                let found = lines_in(s, a);
                let marks: Vec<_> = found.iter().map(|l| (around(l), dark_at(s, around(l)))).collect();
                let _ = s.curtain.found(&marks, &m);
            } else {
                let _ = s.magnify(to, format!("{} × {}", a.w, a.h), false, keep, &m);
            }
            return;
        }
        match aim {
            Aim::Color => {
                let s = &mut self.work.sheets[here];
                if let Some(hex) = s.hex(at) {
                    let _ = s.magnify(at, hex, true, keep, &m);
                }
            }
            Aim::Screen => {
                let s = &self.work.sheets[here];
                let _ = s.bright(Some((s.area().grown(-INSIDE), Frame::Area)), true, &m);
            }
            Aim::Area => self.aim_at_window(here, at),
            Aim::Text => self.read_ahead(),
        }
    }
    fn aim_at_window(&mut self, n: usize, at: (i32, i32)) {
        let m = self.motion;
        let p = pane_at(&self.work.panes, self.work.sheets[n].area(), at);
        if p == self.work.over && p.is_some() {
            return;
        }
        self.work.over = p;
        let Some(p) = p else {
            let _ = self.work.sheets[n].bright(None, true, &m);
            return;
        };
        self.look_alone(p.win);
        self.show_alone(n, p);
        let _ = self.work.sheets[n].bright(Some((p.at, Frame::Window)), true, &m);
    }
    /// A window is taken by itself, also where others lie over it, so that is how it is shown.
    fn show_alone(&mut self, n: usize, p: Pane) {
        let all = self.work.panes.iter().find(|x| x.win == p.win).map_or(p.at, |x| x.at);
        let other = self.work.alone.get(&p.win).cloned();
        let other = if let Some(Alone::There(o)) = other { Some(o) } else { None };
        let s = &mut self.work.sheets[n];
        let at = s.local(all);
        let _ = s.curtain.instead(other.as_ref().map(|o| (&o.bgra[..], (o.w, o.h), at)));
    }
    fn look_alone(&mut self, win: isize) {
        let whole = self.work.panes.iter().find(|p| p.win == win).map(|p| p.at);
        if self.work.alone.contains_key(&win) || self.work.after.is_none() || whole.is_none_or(|w| self.work.seen(win, w)) || screen::guarded(win) {
            return;
        }
        self.ask_alone(win);
    }
    /// Its program is asked for a picture of it.
    fn ask_alone(&mut self, win: isize) {
        self.work.alone.insert(win, Alone::Asked);
        let (link, go) = (self.link.clone(), self.work.go);
        util::urgent_thread("alone", move || {
            let p = screen::alone(win, PRINT);
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                if a.work.go != go || !a.picking() {
                    return;
                }
                // Another size than the window has: it is not what somebody points at.
                let size = a.work.panes.iter().find(|p| p.win == win).map(|p| (p.at.w as u32, p.at.h as u32));
                a.work.alone.insert(win, p.filter(|p| Some((p.w, p.h)) == size).map_or(Alone::Failed, |p| Alone::There(Arc::new(p))));
                if let Some(w) = a.work.wish.take_if(|w| w.pane.win == win) {
                    if let Some(n) = a.work.sheets.iter().position(|s| s.m.id == w.screen && s.leaves.is_none()) {
                        return a.take_window(n, w.pane, w.text, true);
                    }
                }
                if let Some(p) = a.work.over.filter(|p| p.win == win && a.work.picked.is_none()) {
                    if let Some(n) = a.work.sheets.iter().position(|s| !s.area().meet(p.at).is_empty()) {
                        a.show_alone(n, p);
                    }
                }
            })));
        });
    }

    // What was chosen.

    fn picked_at(&mut self, at: (i32, i32)) {
        let Some((n, _)) = self.work.from.take() else { return };
        self.work.wish = None;
        let picked = self.work.picked.take().filter(|a| a.w >= LEAST && a.h >= LEAST);
        let s = &self.work.sheets[n];
        match self.st.shoot.aim {
            Aim::Color => {
                if let Some(hex) = s.hex(at) {
                    self.end_pick();
                    self.copy_text(hex.clone(), Said::Color(hex), false);
                }
            }
            Aim::Text => match picked {
                Some(a) => self.take_text(n, a),
                None => {
                    let _ = s.curtain.found(&[], &self.motion).and_then(|_| s.bright(None, true, &self.motion));
                }
            },
            Aim::Screen => self.take_screen(n),
            Aim::Area => match (picked, pane_at(&self.work.panes, s.area(), at)) {
                (Some(a), _) => {
                    let Some(p) = s.still.as_ref().map(|x| cut(&x.all, a.offset(-s.m.x, -s.m.y))) else { return };
                    self.take(n, a, p, 0.0);
                }
                (None, Some(p)) => self.take_window(n, p, false, false),
                (None, None) => {
                    let _ = s.curtain.put_away(&self.motion);
                }
            },
        }
    }
    /// All of it, with the bar as it was seen.
    fn take_screen(&mut self, n: usize) {
        let s = &self.work.sheets[n];
        let Some(p) = s.still.as_ref().map(|x| x.as_seen()) else { return };
        self.take(n, s.area(), p, 0.0);
    }
    /// The part of a window that this screen shows, or the `text` in it, and never what belongs to another one. Where nothing covers it the
    /// photograph of the screen has it. Everywhere else its program is asked, and this goes on when that has answered. `last`: it has.
    fn take_window(&mut self, n: usize, p: Pane, text: bool, last: bool) {
        if screen::guarded(p.win) {
            self.end_pick();
            return self.tell(Said::Trouble(tr("No picture of this window"), tr("Its program does not allow it.")));
        }
        let s = &self.work.sheets[n];
        let Some(still) = s.still.clone() else { return };
        let (area, all) = (s.area(), self.work.panes.iter().find(|x| x.win == p.win).map_or(p.at, |x| x.at));
        let round = if all.meet(area) == all { screen::corners(p.win) } else { 0.0 };
        let taken = match self.work.alone.get(&p.win).cloned() {
            Some(Alone::There(o)) => cut(&o, p.at.offset(-all.x, -all.y)),
            _ if self.work.seen(p.win, p.at) => cut(&still.all, p.at.offset(-area.x, -area.y)),
            _ if last => {
                self.end_pick();
                return self.tell(Said::Trouble(tr("No picture of this window"), tr("Another one covers it. Bring it to the front.")));
            }
            asked => {
                self.work.wish = Some(Wish { screen: s.m.id, pane: p, text });
                if !matches!(asked, Some(Alone::Asked)) {
                    // Not yet, or it was too busy a moment ago.
                    self.ask_alone(p.win);
                }
                return;
            }
        };
        if text {
            return self.read_part(n, p.at, taken);
        }
        self.take(n, p.at, taken, round);
    }
    fn take(&mut self, n: usize, at: Area, mut p: Pixels, round: f32) {
        let s = &self.work.sheets[n];
        let (screen, k) = (s.m.id, s.k);
        if round > 0.0 {
            smooth_core::capture::rounded(&mut p.bgra, (p.w as i32, p.h as i32), round * k);
        }
        let (picture, m) = (Arc::new(p), s.m.clone());
        self.end_pick();
        self.work.shots += 1;
        let id = self.work.shots;
        let under = Under::Plain(picture.clone());
        let of = Taken { id, home: 0, snip: None, screen, at, k, round, zoom: 1.0, under, edits: History::default(), aside: None, look: Arc::new(true.into()) };
        // First of all it is in the clipboard. Whatever becomes of its picture on the screen, it is there and in the list.
        let there = picture.clone();
        self.keep_picture(
            id,
            Order { picture: Box::new(move || Some(there)), pack: keeping::Pack::Itself, copy: true, text: false, file: keeping::Fate::Follows, covers: false, snip: None, as_is: true },
            None,
        );
        self.float_arrives(of, &picture, at.rect(), m, true);
    }
    /// Windows has taken one. It comes from where the pointer is, as nobody says where it was taken, and the clipboard has it already.
    /// It is packed meanwhile, see `Keeps`. Says which one it is.
    pub fn snipped(&mut self, Shot { picture, snip, filing }: Shot, m: util::Monitor) -> u64 {
        self.work.shots += 1;
        let (id, k, at) = (self.work.shots, self.float_k(&m), self.pointer());
        let (w, h) = afloat::popup((picture.w as f32 / k, picture.h as f32 / k), (m.w as f32 / k, m.h as f32 / k));
        let (w, h, all) = ((w * k).round(), (h * k).round(), screen::area(&m).rect());
        let on = |p: i32, from: f32, long: f32, l: f32| (p as f32 - l / 2.0).clamp(from, (from + long - l).max(from)).round();
        let from = rect(on(at.0, all.x, all.w, w), on(at.1, all.y, all.h, h), w, h);
        let of = Taken {
            id,
            home: 0,
            snip: Some(snip),
            screen: m.id,
            at: Area::around(from),
            k,
            round: 0.0,
            zoom: 1.0,
            under: Under::Plain(picture.clone()),
            edits: History::default(),
            aside: None,
            look: Arc::new(true.into()),
        };
        self.look_at_trails();
        self.work.trail.push(Trail { id, turn: 1, done: 0, files: vec![], owes: false });
        let other = self.work.filing.replace((id, filing));
        self.float_arrives(of, &picture, from, m, false);
        self.work.filing = self.work.filing.take().or(other);
        if let Some(ms) = smooth_platform::keys::snip_ms().filter(|_| trace::on()) {
            trace::late(&format!("screenshot by Windows: its picture waits in the corner {ms} ms after the keys"));
        }
        id
    }
    /// It goes into the clipboard, the list or a file, one after the other. `before`: what was done with it last. Says which turn of it this is.
    fn keep_picture(&mut self, id: u64, o: Order, before: Option<(u64, Receiver<keeping::Filed>)>) -> u32 {
        self.look_at_trails();
        if !self.work.trail.iter().any(|t| t.id == id) {
            self.work.trail.push(Trail { id, turn: 0, done: 0, files: vec![], owes: false });
        }
        let t = self.work.trail.iter_mut().find(|t| t.id == id).unwrap();
        t.turn += 1;
        // Until a copy without the cover is gone, every new one is there to take its place.
        t.owes |= o.covers;
        let (turn, covers) = (t.turn, t.owes);
        // Whoever has switched the list off may still have kept that one in it.
        let kept = self.st.stash.items.iter().any(|i| i.pinned && matches!(&i.kind, StashKind::Image(f) if t.files.contains(f)));
        let folder = self.chosen_folder();
        let list = (o.copy || o.text || covers) && (self.st.cfg.feeds.clipboard || kept);
        let (copy, hurry) = (o.copy.then(keeping::Click::now), self.work.hurry.clone());
        let job = keeping::Job { id, turn, picture: o.picture, pack: o.pack, covers, copy, file: o.file, folder, list, snip: o.snip, as_is: o.as_is, hurry };
        let host = self.link_host();
        let w = &mut self.work;
        // One takes the place of the other, so it has to be there first.
        let before = before.or_else(|| w.floats.bundle(id).map_or(&mut w.filing, |b| &mut b.filing).take()).filter(|f| f.0 == id).map(|f| f.1);
        let over = w.saving();
        let filing = Some((id, keeping::keep(&self.link, host, job, before, over)));
        *w.floats.bundle(id).map_or(&mut w.filing, |b| &mut b.filing) = filing;
        turn
    }
    /// Which copies there are of a picture is known as long as somebody can still take it up and cover something on it. Those that nobody
    /// has any more are forgotten here and nowhere else.
    fn look_at_trails(&mut self) {
        let w = &self.work;
        let has = |id: u64| w.last.iter().chain(w.parting.iter().map(|b| &b.of)).any(|of| of.id == id) || w.floats.has(id);
        let keep: Vec<bool> = w.trail.iter().map(|t| t.done < t.turn || has(t.id)).collect();
        let mut keep = keep.into_iter();
        self.work.trail.retain(|_| keep.next().unwrap());
    }
    /// Whoever has this file of a picture has it as it looks as long as this says so.
    pub fn look_of(&self, file: &str) -> Option<Arc<AtomicBool>> {
        let w = &self.work;
        let has = |t: &Trail| t.files.iter().any(|f| f == file);
        if let Some(d) = w.drafts.iter().find(|d| d.file == file || d.trail.as_ref().is_some_and(has)) {
            return Some(d.all.of.look.clone());
        }
        let t = w.trail.iter().find(|t| has(t))?;
        if t.owes && t.done < t.turn {
            // Something was covered a moment ago, and this is still from before that.
            return Some(Arc::new(false.into()));
        }
        let id = t.id;
        let mut all = w.last.iter().chain(w.parting.iter().map(|b| &b.of)).chain(w.floats.taken());
        all.find(|of| of.id == id).map(|of| of.look.clone())
    }
    /// It is in the clipboard, or not.
    pub fn shot_copied(&mut self, id: u64, turn: u32, done: bool) {
        self.work.took[0] = self.work.released.map(|r| r.elapsed());
        if !self.work.trail.iter().any(|t| (t.id, t.turn) == (id, turn)) {
            return;
        }
        self.float_copied(id, turn, done);
    }
    /// It is where it goes. What comes of one whose place another one takes already is not taken for that other one.
    pub fn shot_kept(&mut self, k: keeping::Kept) {
        let Some(t) = self.work.trail.iter_mut().find(|t| t.id == k.id) else { return };
        let file = k.listed.as_ref().and_then(|c| if let StashKind::Image(f) = &c.kind { Some(f.clone()) } else { None });
        let late = k.turn <= t.done;
        t.done = t.done.max(k.turn);
        let last = k.turn == t.turn;
        if last {
            // First, as nothing leaves by itself that still owes something.
            t.owes &= k.trouble == Some(keeping::Trouble::Held);
        }
        self.float_job_done(k.id, k.turn, k.saved, k.trouble);
        let Some(t) = self.work.trail.iter_mut().find(|t| t.id == k.id) else { return };
        if !last && !late && !t.owes {
            // Somebody was quicker than the packing, but nothing on it is covered. It is as if it had been there before that.
            let was = std::mem::take(&mut t.files);
            self.packed(k.id, k.packed);
            let files = self.list_shot(k.listed, was, false);
            if let Some(t) = self.work.trail.iter_mut().find(|t| t.id == k.id) {
                t.files = files;
            }
            return;
        }
        if !last {
            // It goes at once if nobody sees it anyway, and else with those the next one takes the place of.
            let gone: Vec<String> = file.into_iter().filter(|f| !t.files.contains(f)).collect();
            if !late {
                t.files.extend(gone.iter().cloned());
                if k.covers {
                    // The last one may look just like it, and have found this file already. Whatever is not that one goes with it.
                    return;
                }
            }
            return self.drop_unlisted(gone);
        }
        let was = std::mem::take(&mut t.files);
        self.packed(k.id, k.packed);
        let files = self.list_shot(k.listed, was, k.covers);
        if let Some(t) = self.work.trail.iter_mut().find(|t| t.id == k.id) {
            t.files = files;
        }
        if let Some(n) = self.work.parting.iter().position(|b| b.of.id == k.id) {
            let b = self.work.parting.remove(n);
            if k.trouble == Some(keeping::Trouble::Held) {
                // It takes this picture to try it again.
                self.float_shows_up(b);
            } else {
                self.part_with(b);
            }
        }
        if let Some(t) = k.trouble {
            self.tell(match t {
                keeping::Trouble::Unsaved => Said::Trouble(tr("Not saved"), tr("Check the folder in the settings.")),
                keeping::Trouble::Held if k.goes => Said::Trouble(tr("The file is still there"), tr("Another program is using it. Try again in a moment.")),
                keeping::Trouble::Held => Said::Trouble(tr("The original is still in the folder"), tr("Open the picture and keep it once more.")),
                keeping::Trouble::Changed => Said::Trouble(tr("The original may still be there"), tr("Its file has changed since, so it was left alone.")),
            });
        }
    }
    /// From now on it takes no more room than that.
    fn packed(&mut self, id: u64, png: Option<Arc<Vec<u8>>>) {
        let Some(p) = png else { return };
        let w = &mut self.work;
        let its = [w.last.as_mut(), w.floats.bundle(id).map(|b| &mut b.of)].into_iter().flatten().chain(w.parting.iter_mut().map(|b| &mut b.of));
        its.filter(|l| l.id == id).for_each(|l| l.under = Under::Packed(p.clone()));
    }
    /// Something else than the words: it is chosen or drawn, or another tool has the bar.
    fn busy(&self) -> bool {
        self.st.guise.is_some_and(|g| g.1 != Guise::Say) || self.work.drawn.is_some() || self.work.opening || self.work.lies_there()
    }
    /// The bar says something for a moment. Never in the place of something somebody is busy with, nor of a trouble that is being read.
    pub fn tell(&mut self, s: Said) {
        let reads = matches!((self.st.guise, &self.st.shoot.said), (Some((_, Guise::Say)), Some(Said::Trouble(..))));
        if self.busy() || reads && self.st.shoot.said.as_ref() != Some(&s) {
            // What was read from the screen is not kept for later. It is copied, and that has to do.
            if !matches!(s, Said::Text(_)) && !self.work.unsaid.contains(&s) {
                // What did not work comes first, and of the rest only the last is still news.
                self.work.unsaid.retain(|u| matches!(u, Said::Trouble(..)));
                let trouble = matches!(s, Said::Trouble(..));
                self.work.unsaid.insert(if trouble { self.work.unsaid.len() } else { 0 }, s);
            }
            return;
        }
        let (a, b) = crate::views::shoot::words(&s);
        crate::uia::announce(self, &format!("{a} {b}"));
        if self.dictates() {
            return;
        }
        self.st.shoot.said = Some(s);
        let at = if self.screen(self.work.home).is_some() { self.work.home } else { self.st.monitor };
        self.turn_into(at, Some(Guise::Say));
        self.later(Tick::Shot(Due::Said), SAID);
        self.dirty |= topic::VIEW;
    }
    /// That was read.
    pub fn said(&mut self) {
        let Some((m, Guise::Say)) = self.st.guise else {
            // It stood over the button that copies the text.
            if self.work.drawn.is_some() {
                self.hide_tip();
                self.unsay();
            }
            return;
        };
        self.turn_into(m, None);
        self.unsay();
    }
    /// What was read from the screen is nobody's business once it has been said.
    fn unsay(&mut self) {
        self.st.shoot.said = None;
        self.gfx.shared.forget_texts();
    }
    /// After each turn. Nothing may lie over a screen that nobody chooses from or draws on, whatever happened, as nobody could get rid of it.
    /// And what had to wait is said now.
    pub fn look_at_shots(&mut self) {
        if self.work.lies_there() && !self.picking() && self.work.drawn.is_none() && !self.work.opening {
            smooth_core::report::slip("a screen still stood still", None);
            self.end_pick();
        }
        if !self.work.unsaid.is_empty() && self.st.guise.is_none() && !self.busy() {
            let s = self.work.unsaid.pop().unwrap();
            self.tell(s);
        }
    }
    /// The screens are themselves again, and everything that was kept of them is given back.
    fn end_pick(&mut self) {
        let m = self.motion;
        self.work.go += 1;
        // Those that are only dark so far go out like the others.
        self.work.sheets.append(&mut self.work.dusks);
        self.work.sheets.iter_mut().for_each(|s| s.leave(&m));
        (self.work.from, self.work.picked, self.work.over) = (None, None, None);
        (self.work.panes, self.work.after) = (vec![], None);
        self.work.alone = HashMap::new();
        self.work.wish = None;
        if let Some(c) = self.work.copying.as_mut().filter(|c| c.marks) {
            // It is still on its way, and can still be called back.
            (c.marks, c.quiet) = (false, true);
        }
        self.after(Tick::Shot(Due::Faded), m.dusk().as_millis() as u64);
        if win::captured() {
            win::capture(None);
        }
        win::cursor(win::Cursor::Arrow);
        // Another tool may have the bar by now.
        if let Some((at, Guise::Pick | Guise::Edit | Guise::Say)) = self.st.guise {
            self.turn_into(at, None);
            self.return_keyboard();
        }
        self.st.shoot.lies = None;
        self.unsay();
        self.dirty |= topic::VIEW;
    }
    pub fn faded(&mut self) {
        let now = Instant::now();
        self.work.sheets.retain(|s| s.leaves.is_none_or(|t| t > now));
        if let Some(t) = self.work.sheets.iter().filter_map(|s| s.leaves).min() {
            self.at(Tick::Shot(Due::Faded), t);
        } else if self.work.sheets.is_empty() {
            // Pictures of whole screens lay there.
            self.after(Tick::Trim, 1200);
        }
    }
    /// The screens are other ones now, or nobody is there any more. Nothing fades, and nothing stays but the small picture, with all that
    /// was drawn so far.
    pub fn drop_shots(&mut self) {
        self.drop_text();
        if !self.work.lies_there() && self.work.sheets.is_empty() && !self.work.opening && !matches!(self.st.guise, Some((_, Guise::Pick | Guise::Edit | Guise::Say))) {
            return;
        }
        self.put_aside();
        self.end_pick();
        self.work.sheets.clear();
        self.cancel(Tick::Shot(Due::Homed));
    }
    /// What lies over the screens cannot be shown any more. The picture somebody draws on floats again.
    pub fn give_up_shots(&mut self) {
        let draws = self.work.drawn.is_some();
        self.drop_shots();
        if draws {
            self.tell(Said::Trouble(tr("The picture could not be shown"), tr("It floats where it was, with what you drew.")));
        }
    }
    /// Somebody has gone to another window, or it has come by itself. `h`: the window of ours that had the keyboard.
    pub fn shot_left(&mut self, h: isize) {
        if self.picking() {
            return self.end_pick();
        }
        // Nobody can end it with a key any more, and it lies over what they went to.
        let draws = matches!(self.st.guise, Some((m, Guise::Edit)) if self.screen(m).is_some_and(|s| s.input == h));
        if draws && self.work.drawn.is_some() {
            self.put_aside();
            self.end_pick();
            self.cancel(Tick::Shot(Due::Homed));
        }
    }
    /// Something else was called for while somebody draws, from the bar or with a key: a panel, the tools, the widgets to be arranged. The
    /// picture goes back to where it floats, and all that was drawn waits on it.
    pub fn drawing_waits(&mut self) {
        let Some((m, Guise::Edit)) = self.st.guise else { return };
        self.put_aside();
        // Before the end of it, or the keyboard would go back to another window first.
        self.turn_into(m, None);
        self.end_pick();
        self.cancel(Tick::Shot(Due::Homed));
    }
    /// The picture is small again, as it was last kept, and what was drawn since then waits with it. No copy has that yet.
    fn put_aside(&mut self) {
        self.lift_pen();
        let drawn = self.work.drawn.take();
        if drawn.is_none() && !std::mem::take(&mut self.work.opening) {
            return;
        }
        self.work.opening = false;
        if let (Some(d), Some(l)) = (drawn, &mut self.work.last) {
            l.aside = (l.id == d.of.id && d.desk.history != l.edits).then_some(d.desk.history);
            self.work.waits = l.aside.as_ref().is_some_and(|a| a.now != l.edits.now);
        }
        self.float_has_it_again();
        self.dirty |= topic::VIEW;
    }

    // Text.

    /// The only way for a text to take the place of another, or to be called back: the one before it does not get into the clipboard any
    /// more. What it says may be covered by now.
    fn copies(&mut self, new: Option<Copying>) {
        if let Some(old) = std::mem::replace(&mut self.work.copying, new) {
            old.wanted.store(false, Relaxed);
        }
    }
    /// It is said when it is there, and also when it is not. `marks`: only once nothing is marked on the screen any more.
    fn copy_text(&mut self, t: String, s: Said, marks: bool) {
        self.work.copies += 1;
        let (n, link) = (self.work.copies, self.link.clone());
        let wanted = Arc::new(AtomicBool::new(true));
        self.copies(Some(Copying { n, wanted: wanted.clone(), marks, came: None, quiet: false }));
        let w = clipboard::write_text(self.link_host(), t, wanted);
        util::urgent_thread("copied", move || {
            let done = w.wait();
            link.send(Msg::Then(Box::new(move |a: &mut App| a.text_copied(n, if done { s } else { Said::Trouble(tr("Not copied"), tr("Another program is keeping the clipboard to itself.")) }))));
        });
    }
    fn text_copied(&mut self, n: u64, s: Said) {
        if !self.work.copying.as_ref().is_some_and(|c| c.n == n) {
            return;
        }
        if let Said::Text(t) | Said::Color(t) = &s {
            // What this program copies itself nobody else puts into its list.
            if self.st.cfg.feeds.clipboard {
                self.keep(StashKind::Text(t.clone()));
                for s in &self.screens {
                    s.land(Island::Clips, self.motion);
                }
            }
            self.work.text_there = (self.work.drawn.is_some() && matches!(s, Said::Text(_))).then(clipboard::number);
        }
        let Some(c) = self.work.copying.as_mut() else { return };
        if c.marks {
            return c.came = Some(s);
        }
        let quiet = c.quiet;
        self.copies(None);
        if quiet {
            return;
        }
        if self.work.drawn.is_some() {
            self.tell_here(s);
        } else {
            self.tell(s);
        }
    }
    /// Beside the button that copies the text, so that whoever draws can go on.
    fn tell_here(&mut self, s: Said) {
        let Some((n, _)) = self.front() else { return };
        let act = |s: &crate::ui::Spot| matches!(s.act, Act::Shoot(Shooting::Copy));
        let at = self.screens[n].surface(Slot::Guise).and_then(|f| f.page.order().into_iter().filter_map(|p| self.screens[n].spot(Slot::Guise, p)).find(|(s, _)| act(s)).map(|x| x.1));
        let Some(from) = at else { return };
        let (a, b) = crate::views::shoot::words(&s);
        crate::uia::announce(self, &format!("{a} {b}"));
        self.hide_tip();
        let says = if matches!(s, Said::Text(_)) { a } else { format!("{a}. {b}").trim_end_matches([' ', '.']).to_string() };
        self.shown.tip = Some(Panel { what: What::Tip(says), monitor: self.screens[n].m.id, from });
        self.later(Tick::Shot(Due::Said), SAID);
        self.dirty |= topic::VIEW;
    }
    fn take_text(&mut self, n: usize, a: Area) {
        let s = &self.work.sheets[n];
        if matches!(s.text, Text::There(_)) {
            let found = lines_in(s, a);
            return self.text_is(found);
        }
        // Not all of the screen has been read yet, but this small part of it is read in a moment.
        let Some(p) = s.still.as_ref().map(|x| cut(&x.all, a.offset(-s.m.x, -s.m.y))) else { return };
        self.read_part(n, a, p);
    }
    /// `p`: what is there, or what would be there if nothing lay over it.
    fn read_part(&mut self, n: usize, a: Area, p: Pixels) {
        let (go, link) = (self.work.go, self.link.clone());
        util::urgent_thread("read", move || {
            let found = ocr::words(&p);
            link.send(Msg::Then(Box::new(move |app: &mut App| {
                if app.work.go != go || !app.picking() {
                    return;
                }
                match found {
                    Ok(mut lines) => {
                        let by = app.work.sheets.get(n).map_or((0, 0), |s| (a.x - s.m.x, a.y - s.m.y));
                        lines.iter_mut().flatten().for_each(|w| w.at = w.at.offset(by.0 as f32, by.1 as f32));
                        if let Some(s) = app.work.sheets.get(n) {
                            let marks: Vec<_> = lines.iter().map(|l| (around(l), dark_at(s, around(l)))).collect();
                            let _ = s.curtain.found(&marks, &app.motion);
                        }
                        app.text_is(lines);
                    }
                    Err(e) => app.cannot_read(e),
                }
            })));
        });
    }
    fn cannot_read(&mut self, e: ocr::Failed) {
        if self.picking() {
            self.end_pick();
        }
        self.tell(blind(e));
    }
    fn text_is(&mut self, found: Vec<Line>) {
        self.work.took[1] = self.work.released.map(|r| r.elapsed());
        if found.is_empty() {
            self.end_pick();
            return self.tell(Said::NoText);
        }
        let text = ocr::told(&found);
        self.copy_text(text.clone(), Said::Text(text), true);
        // Nothing more can be chosen, and what was read stays marked for a moment.
        self.work.go += 1;
        self.later(Tick::Shot(Due::Marked), if self.motion.reduced { MARKED / 2 } else { MARKED });
    }
    pub fn marked(&mut self) {
        let Some(c) = self.work.copying.as_mut().filter(|c| c.marks) else { return };
        // If the clipboard takes its time nobody has to look at that.
        c.marks = false;
        let came = c.came.take();
        if self.picking() {
            self.end_pick();
        }
        if let Some(s) = came {
            self.copies(None);
            self.tell(s);
        }
    }

    // Drawing on one.

    /// It lies there, and can be drawn on.
    fn homed(&mut self) {
        if !std::mem::take(&mut self.work.opening) {
            return;
        }
        let m = self.motion;
        let Some(d) = &self.work.drawn else { return };
        let (id, r) = (d.of.screen, d.on_screen(d.crop().rect()));
        if let Some(s) = self.work.sheets.iter().find(|s| s.m.id == id && s.leaves.is_none()) {
            let _ = s.curtain.show_at_once(r, Frame::Area, &m);
        }
        self.float_is_open();
        crate::uia::announce(self, tr("Draw on the picture. Enter keeps it, Escape leaves it as it was."));
        self.show_drawn();
        self.read_drawn();
    }
    /// The file of a picture in our own list, if that has it.
    fn listed(&self, id: u64) -> Option<String> {
        let f = self.work.trail.iter().find(|t| t.id == id)?.files.last()?;
        self.st.stash.items.iter().any(|i| matches!(&i.kind, StashKind::Image(p) if p == f)).then(|| f.clone())
    }
    /// Nobody sees it any more. Whoever has it in our list finds what was drawn on it there.
    fn part_with(&mut self, b: floats::Bundle) {
        let id = b.of.id;
        let n = self.work.trail.iter().position(|t| t.id == id);
        if n.is_some_and(|n| self.work.trail[n].done < self.work.trail[n].turn) {
            // Not before it is known what came of it: that may take this picture.
            return self.work.parting.push(b);
        }
        if let Some(s) = b.of.snip.clone().filter(|s| s.owes()) {
            // The last step there is with it, so this is tried once more.
            let (folder, hurry, over) = (self.chosen_folder(), self.work.hurry.clone(), self.work.saving());
            keeping::clear(&self.link, s, folder, hurry, over);
        }
        let file = self.listed(id);
        let trail = n.map(|n| self.work.trail.remove(n));
        if let (Some(file), true) = (file, b.waits && b.of.aside.is_some()) {
            self.work.drafts.push(Draft { all: b, trail, file, until: Instant::now() + Duration::from_millis(DRAFT) });
            self.look_at_drafts();
        }
    }
    /// What was drawn on a picture and never kept is forgotten after a while, and as soon as the picture is no longer in our list, nor can be
    /// brought back there.
    pub fn look_at_drafts(&mut self) {
        let (now, st) = (Instant::now(), &self.st);
        let is = |i: &smooth_core::stash::StashItem, f: &String| matches!(&i.kind, StashKind::Image(p) if p == f);
        self.work.drafts.retain(|d| d.until > now && (st.stash.items.iter().any(|i| is(i, &d.file)) || st.deleted.iter().any(|r| r.has(|i| is(i, &d.file)))));
        self.st.shoot.drafts = self.work.drafts.iter().map(|d| (d.file.clone(), d.all.of.id)).collect();
        self.cancel(Tick::Shot(Due::Forgotten));
        if let Some(t) = self.work.drafts.iter().map(|d| d.until).min() {
            self.at(Tick::Shot(Due::Forgotten), t);
        }
    }
    /// It floats again, and from there it opens.
    fn resume(&mut self, id: u64) {
        if self.busy() || self.st.guise.is_some() {
            return;
        }
        let Some(n) = self.work.drafts.iter().position(|d| d.all.of.id == id) else { return };
        let d = self.work.drafts.remove(n);
        self.look_at_drafts();
        self.close(true);
        self.work.trail.extend(d.trail);
        if self.float_shows_up(d.all) {
            self.open_float(id);
        }
    }
    /// What has become of the file that Windows had made of one.
    pub fn told_of_theirs(&mut self, t: theirs::Told) {
        self.tell(match t {
            theirs::Told::Binned => Said::Trouble(tr("The original is in the Recycle Bin"), tr("Windows had saved it. Empty the bin to be rid of it.")),
            theirs::Told::Bare => Said::Trouble(tr("The unblurred original is still in the Screenshots folder."), ""),
            theirs::Told::Stays => Said::Trouble(tr("The file is still there"), ""),
        });
    }
    /// Where somebody wants them, if that is not the usual folder.
    fn chosen_folder(&self) -> Option<std::path::PathBuf> {
        Some(&self.st.cfg.tools.folder).filter(|f| !f.trim().is_empty()).map(std::path::PathBuf::from)
    }
    /// The program may end: whatever nobody has saved yet is, if that is what somebody wants. It begins at once.
    pub fn save_shots(&mut self) {
        // Whoever still waits for a file of Windows looks once more, and that is it.
        self.work.hurry.set(true);
        self.drop_shots();
        self.floats_save();
    }
    /// And this is the end of that, or as long as somebody can wait for it.
    pub fn shots_saved(&mut self, time: Duration) {
        let end = Instant::now() + time;
        for s in self.work.saves.drain(..) {
            let _ = s.recv_timeout(end.saturating_duration_since(Instant::now()));
        }
        self.work.hurry.set(false);
    }
    /// It lies on its screen, large, to be drawn on.
    fn again(&mut self) {
        let Some(of) = self.work.last.clone().filter(|_| !self.work.opening && self.work.drawn.is_none() && self.st.guise.is_none_or(|g| g.1 == Guise::Say)) else { return };
        self.work.opening = true;
        self.reads_text(None);
        self.work.text_there = None;
        self.work.go += 1;
        let go = self.work.go;
        self.work.opened = go;
        self.fold_tools(false);
        self.cancel(Tick::Shot(Due::Said));
        let all = self.displays();
        // Its tools are below it, and only a screen with a bar can show them.
        let on = if self.screen(of.screen).is_some() { of.screen } else { of.home };
        let Some(m) = all.iter().find(|m| m.id == on).or(all.first()).cloned() else { return self.not_opened() };
        let free = self.screen(m.id).map(|s| {
            let size = crate::views::size(&self.st, &self.gfx.shared, s.ctx, &What::Guise(Guise::Edit));
            (crate::layout::free(&self.st, s.ctx), size, s.scale)
        });
        let link = self.link.clone();
        util::urgent_thread("unpack", move || {
            let under = match &of.under {
                Under::Plain(p) => Some(p.clone()),
                Under::Packed(b) => image::decode(b, 0).ok().map(Arc::new),
            };
            // Not more than the picture itself is done to it here: on its way it is seen as it is going to lie there.
            let done = under.map(|under| {
                let (view, zoom) = lies((of.at, of.k), (under.w as f32, under.h as f32), &m, free);
                let mut d = Drawn::new(of, under, view, zoom);
                (d.of.screen, d.of.home) = (m.id, if free.is_some() { m.id } else { d.of.home });
                let picture = d.picture();
                (d, picture)
            });
            link.send(Msg::Then(Box::new(move |a: &mut App| match done {
                // Somebody was called away in the meantime.
                _ if a.work.go != go => {}
                Some((d, picture)) if a.work.opening => a.unpacked(d, picture, m),
                _ => a.not_opened(),
            })));
        });
    }
    /// It stays where it is, and so does nothing the bar was saying.
    fn not_opened(&mut self) {
        self.work.opening = false;
        self.float_has_it_again();
        self.said();
    }
    fn unpacked(&mut self, mut d: Drawn, picture: Arc<Pixels>, m: util::Monitor) {
        let made = self.sheet_for(&m).and_then(|mut s| {
            s.curtain.dim(DARKER, &self.motion)?;
            s.curtain.instead(Some((d.desk.pixels(), (d.under.w, d.under.h), d.view)))?;
            Ok(s)
        });
        let Ok(s) = made else { return self.not_opened() };
        win::visible(s.win, true);
        self.work.sheets.push(s);
        self.work.home = d.of.home;
        let to = d.on_screen(d.crop().rect());
        let t = &mut self.st.shoot;
        (t.undo, t.redo, t.held, t.paints) = (d.desk.history.has_past(), d.desk.history.has_next(), false, t.pen.is_ink());
        d.desk.look = Look { pen: t.pen, ink: t.ink, size: t.size };
        let home = d.of.home;
        let time = self.float_opens(&picture, to, &m);
        self.later(Tick::Shot(Due::Homed), time.as_millis() as u64);
        self.work.drawn = Some(d);
        self.picture_lies(to);
        self.turn_into(home, Some(Guise::Edit));
        self.take_keyboard(home);
        self.dirty |= topic::VIEW;
    }
    /// As much of the picture can be seen now, in pixels of its screen. The tools go along.
    fn picture_lies(&mut self, r: Rect) {
        let Some(k) = self.work.drawn.as_ref().and_then(|d| self.screen(d.of.screen)).map(|s| s.scale) else { return };
        let to = Some(rect(r.x / k, r.y / k, r.w / k, r.h / k));
        if self.st.shoot.lies != to {
            self.st.shoot.lies = to;
            self.dirty |= topic::PLACES;
        }
    }
    /// Where the lines of text are, so that the highlighter can go along them. Until that is known it goes by the hand alone.
    fn read_drawn(&mut self) {
        let Some(d) = &self.work.drawn else { return };
        let (under, go, link) = (d.under.clone(), self.work.opened, self.link.clone());
        util::thread("read", move || {
            let lines: Vec<Rect> = ocr::words(&under).unwrap_or_default().iter().map(around).collect();
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                if a.work.opened == go {
                    a.lines_read(lines);
                }
            })));
        });
    }
    pub fn lines_read(&mut self, lines: Vec<Rect>) {
        if let Some(d) = &mut self.work.drawn {
            d.read = Some(lines);
        }
    }

    /// What was read from the picture before this is not copied any more: something in it may be covered now.
    fn drop_text(&mut self) {
        self.work.go += 1;
        self.work.text_there = None;
        self.reads_text(None);
        self.copies(None);
    }
    fn reads_text(&mut self, new: Option<Arc<AtomicBool>>) {
        if let Some(old) = std::mem::replace(&mut self.work.reads, new) {
            old.store(false, Relaxed);
        }
    }
    /// The end of the drawing. `keep`: with what was drawn, or else as it was before.
    fn end_edit(&mut self, keep: bool) {
        if self.work.opening {
            return;
        }
        if keep {
            self.lift_pen();
            if !self.is_shown() {
                return self.give_up_shots();
            }
        }
        win::steps(false);
        if !keep {
            // Whatever was in the hand or being written is over as well. A text that somebody has just asked for was read without that.
            let (reads, copying) = (self.work.reads.take(), self.work.copying.take());
            self.redo_mark(|d| d.drop_it());
            (self.work.reads, self.work.copying) = (reads, copying);
        }
        let text = self.work.copying.is_some() || self.work.text_there.take().is_some_and(|n| n == clipboard::number());
        let Some(d) = self.work.drawn.take() else { return };
        let (picture, crop) = if keep { (d.picture(), d.crop()) } else { d.before() };
        let (edits, size) = (d.desk.history, (d.under.w as i32, d.under.h as i32));
        let from = rect(d.view.x + crop.x as f32 * d.zoom, d.view.y + crop.y as f32 * d.zoom, crop.w as f32 * d.zoom, crop.h as f32 * d.zoom);
        self.end_pick();
        let mut of = d.of.clone();
        (of.aside, of.zoom) = (None, d.zoom);
        let id = of.id;
        if let Some(l) = self.work.last.as_ref().filter(|l| l.id == of.id) {
            // It may have been packed since.
            of.under = l.under.clone();
        }
        if !keep {
            // Not a word about it: everything is as it was.
            return self.float_returns(of, &picture, from);
        }
        self.work.released = Some(Instant::now());
        std::mem::replace(&mut of.look, Arc::new(true.into())).store(false, SeqCst);
        let covers = edits.now.hides();
        // What Windows may have saved is from before that.
        let snip = of.snip.clone();
        let pack = if covers {
            snip.iter().for_each(|s| s.cover());
            // What was cut off or covered is not to come back, so this is all there is from now on.
            of.under = Under::Plain(picture.clone());
            of.at = around_area(from, self.screen_corner(of.screen));
            of.edits = History::default();
            if crop != Area::new(0, 0, size.0, size.1) {
                of.round = 0.0;
            }
            keeping::Pack::Itself
        } else {
            (of.under, of.edits) = (Under::Plain(d.under.clone()), edits);
            keeping::Pack::Under(d.under.clone())
        };
        self.float_returns(of, &picture, from);
        self.keep_picture(id, Order { picture: Box::new(move || Some(picture)), pack, copy: !text, text, file: keeping::Fate::Follows, covers, snip, as_is: false }, None);
    }
    fn screen_corner(&self, monitor: isize) -> (i32, i32) {
        self.displays().iter().find(|m| m.id == monitor).map_or((0, 0), |m| (m.x, m.y))
    }
    /// The text on the picture as it is now: what is covered is not there to be read.
    fn copy_drawn(&mut self) {
        self.lift_pen();
        if !self.is_shown() {
            return self.give_up_shots();
        }
        let Some(d) = &self.work.drawn else { return };
        let p = d.picture();
        let (wanted, link) = (Arc::new(AtomicBool::new(true)), self.link.clone());
        self.reads_text(Some(wanted.clone()));
        util::urgent_thread("read", move || {
            let found = ocr::words(&p);
            link.send(Msg::Then(Box::new(move |a: &mut App| {
                // Another version of it by now, be it only under the hand, or another picture. Whoever has only closed it still wants it.
                if !wanted.load(Relaxed) {
                    return;
                }
                a.work.reads = None;
                let says = |a: &mut App, s| if a.work.drawn.is_some() { a.tell_here(s) } else { a.tell(s) };
                match found {
                    Ok(l) if l.is_empty() => says(a, Said::NoText),
                    Ok(l) => {
                        let t = ocr::told(&l);
                        a.copy_text(t.clone(), Said::Text(t), false);
                    }
                    Err(e) => says(a, blind(e)),
                }
            })));
        });
    }

    pub fn shot_due(&mut self, d: Due) {
        match d {
            Due::Homed => self.homed(),
            Due::Said => self.said(),
            Due::Marked => self.marked(),
            Due::Faded => self.faded(),
            Due::Leaves => self.floats_leave(),
            Due::Forgotten => self.look_at_drafts(),
        }
    }
    fn pen(&self) -> Look {
        let t = &self.st.shoot;
        Look { pen: t.pen, ink: t.ink, size: t.size }
    }
    pub fn shoot(&mut self, s: Shooting, monitor: isize) {
        // Words that are being written can be of another colour or size without an end to that.
        let goes_on = self.writes() && matches!(s, Shooting::Ink(_) | Shooting::Size(_));
        if !matches!(s, Shooting::Cancel | Shooting::Undo) && !goes_on {
            // The mouse may still be down on something that is being covered.
            self.lift_pen();
        }
        match s {
            Shooting::Aim(a) => {
                self.st.shoot.aim = a;
                let m = self.motion;
                self.work.over = None;
                for s in &mut self.work.sheets {
                    let _ = s.curtain.instead(None).and_then(|_| s.bright(None, true, &m)).and_then(|_| s.curtain.put_away(&m)).and_then(|_| s.curtain.found(&[], &m));
                }
                self.read_ahead();
            }
            Shooting::Pen(pen) => self.draw_with(Look { pen, ..self.pen() }),
            Shooting::Ink(ink) => self.draw_with(Look { ink, ..self.pen() }),
            Shooting::Size(size) => self.draw_with(Look { size, ..self.pen() }),
            Shooting::Undo => self.redo_mark(|d| d.undo()),
            Shooting::Redo => self.redo_mark(|d| d.redo()),
            Shooting::Delete => self.redo_mark(|d| d.delete()),
            Shooting::Copy => self.copy_drawn(),
            Shooting::Keep => self.end_edit(true),
            Shooting::Resume(id) => self.resume(id),
            Shooting::Cancel if self.work.drawn.is_some() => self.end_edit(false),
            Shooting::Cancel if self.picking() || self.work.lies_there() => self.end_pick(),
            Shooting::Cancel => {
                self.unsay();
                self.turn_into(monitor, None);
                self.return_keyboard();
            }
        }
        self.dirty |= topic::VIEW;
    }
    /// Enter, with nothing drawn: what can be meant without a pointer. The window somebody was in, its text, or all of the screen.
    pub fn shoot_by_keys(&mut self) {
        let mut windows = self.work.panes.iter().filter(|p| !p.small);
        let front = windows.clone().find(|p| p.win == self.before()).or(windows.next()).copied();
        self.work.wish = None;
        let on = |a: &App, p: &Pane| a.work.sheets.iter().position(|s| s.leaves.is_none() && !s.area().meet(p.at).is_empty());
        self.work.released = Some(Instant::now());
        match (self.st.shoot.aim, front) {
            (Aim::Screen, _) => {
                if let Some(n) = self.work.sheets.iter().position(|s| s.m.id == self.work.home) {
                    self.take_screen(n);
                }
            }
            (Aim::Area, Some(p)) => {
                if let Some(n) = on(self, &p) {
                    let at = p.at.meet(self.work.sheets[n].area());
                    self.take_window(n, Pane { at, ..p }, false, false);
                }
            }
            (Aim::Text, Some(p)) => {
                if let Some(n) = on(self, &p) {
                    let at = p.at.meet(self.work.sheets[n].area());
                    if !self.work.seen(p.win, at) {
                        return self.take_window(n, Pane { at, ..p }, true, false);
                    }
                    self.take_text(n, at);
                }
            }
            (Aim::Color, _) => {
                let at = self.pointer();
                if let Some(n) = self.work.sheets.iter().position(|s| s.area().contains(at.0, at.1)) {
                    self.work.from = Some((n, at));
                    self.picked_at(at);
                }
            }
            _ => {}
        }
    }
}

fn blind(e: ocr::Failed) -> Said {
    match e {
        ocr::Failed::NoLanguage => Said::Trouble(tr("Windows cannot read yet"), tr("Add text recognition to your language in its settings.")),
        ocr::Failed::Unreadable(_) => Said::Trouble(tr("That did not work"), ""),
    }
}
/// The edge of the screen where the bar is, in pixels of that screen.
fn strip_of(s: &Overlay, st: &State) -> Area {
    let tall = (crate::layout::strip(st) * s.scale).ceil() as i32;
    let y = if st.cfg.bar.edge == Edge::Bottom { s.m.h - tall } else { 0 };
    Area::new(0, y, s.m.w, tall)
}
/// The words somebody has drawn a box over, line by line.
fn lines_in(s: &Sheet, a: Area) -> Vec<Line> {
    let Text::There(all) = &s.text else { return vec![] };
    let r = s.local(a);
    all.iter().map(|l| l.iter().filter(|w| r.contains(w.at.cx(), w.at.cy())).cloned().collect::<Line>()).filter(|l| !l.is_empty()).collect()
}
fn around(l: &Line) -> Rect {
    let all = |f: fn(&Rect) -> f32| l.iter().map(move |w| f(&w.at));
    let (x, y) = (all(|r| r.x).fold(f32::MAX, f32::min), all(|r| r.y).fold(f32::MAX, f32::min));
    rect(x, y, all(|r| r.right()).fold(x, f32::max) - x, all(|r| r.bottom()).fold(y, f32::max) - y)
}
fn dark_at(s: &Sheet, r: Rect) -> bool {
    let all = Area::new(0, 0, s.m.w, s.m.h);
    s.still.as_ref().is_some_and(|x| smooth_core::capture::dark(&x.all.bgra, s.m.w, Area::around(r).meet(all)))
}
fn cut(p: &Pixels, a: Area) -> Pixels {
    let a = a.meet(Area::new(0, 0, p.w as i32, p.h as i32));
    p.crop((a.x as u32, a.y as u32, a.w as u32, a.h as u32))
}
fn around_area(r: Rect, by: (i32, i32)) -> Area {
    Area::new(r.x.round() as i32 + by.0, r.y.round() as i32 + by.1, r.w.round() as i32, r.h.round() as i32)
}
/// Where the picture lies while somebody draws on it: where it was taken, as large as it was. Its tools are below it, and the two are one
/// thing: it goes up by as much as they need, or away from the side of the screen, and only if the screen has no room for both it is made as much smaller as it takes.
/// `free`: what the bar leaves of the screen and how large the tools are, in units, and pixels for one of these.
fn lies((at, k): (Area, f32), (w, h): (f32, f32), m: &util::Monitor, free: Option<(Rect, (f32, f32), f32)>) -> (Rect, f32) {
    let (mut free, tools, k) = free.map_or((rect(0.0, 0.0, m.w as f32, m.h as f32), (0.0, 0.0), k), |(r, size, k)| (crate::surface::px(r, k), size, k));
    free.h -= ((crate::layout::BELOW + tools.1 + crate::layout::WORDS) * k).ceil();
    if w <= free.w && h <= free.h && (at.w as f32, at.h as f32) == (w, h) {
        // Another screen may have taken the place of its own.
        let (mx, my) = ((at.x - m.x) as f32 + w / 2.0, (at.y - m.y) as f32 + h / 2.0);
        let here = mx >= 0.0 && my >= 0.0 && mx < m.w as f32 && my < m.h as f32;
        let (x, y) = if here { (mx - w / 2.0, my - h / 2.0) } else { ((free.cx() - w / 2.0).round(), (free.cy() - h / 2.0).round()) };
        // Half of what the tools are wider than it.
        let beside = ((tools.0 / 2.0 + crate::layout::MARGIN) * k - w / 2.0).ceil().clamp(0.0, ((free.w - w) / 2.0).floor());
        return (rect(x.clamp(free.x + beside, free.right() - w - beside), y.clamp(free.y, free.bottom() - h), w, h), 1.0);
    }
    let air = (28.0 * k).round();
    let room = rect(free.x + air, free.y + air, free.w - 2.0 * air, free.h - air);
    let zoom = (room.w / w).min(room.h / h).min(1.0);
    let (w, h) = (w * zoom, h * zoom);
    (rect((room.cx() - w / 2.0).round(), (room.cy() - h / 2.0).round(), w, h), zoom)
}

#[cfg(test)]
impl App {
    pub fn texts_copied(&self) -> u64 {
        self.work.copies
    }
    pub fn shows_all(&self) -> bool {
        self.work.drawn.as_ref().is_some_and(|d| !d.is_behind())
    }
    pub fn last_shot(&self) -> (u64, u32) {
        let t = self.work.trail.last().unwrap();
        (t.id, t.turn)
    }
    /// What came of an older one of the last picture is heard only now. Says which file the list has of it.
    pub fn late_answer(&mut self, p: &Pixels) -> String {
        let t = self.work.trail.last().unwrap();
        let (id, turn) = (t.id, t.turn - 1);
        let png = image::png(p).unwrap();
        let listed = crate::jobs::keep_shot(p, &png);
        let Some(StashKind::Image(file)) = listed.as_ref().map(|l| l.kind.clone()) else { unreachable!() };
        self.shot_kept(keeping::Kept { id, turn, covers: false, packed: Some(Arc::new(png)), trouble: None, listed, saved: false, goes: false });
        file
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{below, free, BELOW, MARGIN};
    /// Whatever is drawn on, wherever it was taken: all of it is on the screen, its tools are right below it, and neither is on the bar.
    #[test]
    fn the_tools_are_right_below_the_picture() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let mut st = crate::render::demo(true, None, None);
        let what = What::Guise(Guise::Edit);
        for (sw, sh_, k) in [(2560, 1440, 1.0), (2560, 1440, 1.25), (1440, 2560, 1.0), (1440, 2560, 1.5), (1920, 1080, 1.0), (1366, 768, 1.0), (3840, 2160, 2.25), (1080, 1920, 1.75)] {
            let m = util::Monitor { id: 1, name: String::new(), x: -3000, y: 200, w: sw, h: sh_, scale: k, primary: true };
            for (edge, docked) in [(Edge::Bottom, false), (Edge::Top, false), (Edge::Bottom, true), (Edge::Top, true)] {
                st.cfg.bar.edge = edge;
                let ctx = crate::ui::Ctx {
                    docked,
                    apps: 0,
                    monitor: 1,
                    w: sw as f32 / k,
                    h: sh_ as f32 / k,
                    widths: Default::default(),
                    room: Default::default(),
                    lines: 0,
                    runs: 0,
                    mail: true,
                    night: false,
                };
                let size = crate::views::size(&st, &sh, ctx, &what);
                let room = free(&st, ctx);
                for (w, h) in [(sw, sh_), (sw, 300), (300, sh_), (900, 600), (12, 9), (sw * 2, sh_), (700, sh_ - 120), (1, sh_ / 2)] {
                    for at in [(0, 0), (sw - w, sh_ - h), ((sw - w) / 2, (sh_ - h) / 2), (sw - w, 0), (-9000, 0)] {
                        let (r, zoom) = lies((Area::new(m.x + at.0, m.y + at.1, w, h), k), (w as f32, h as f32), &m, Some((room, size, k)));
                        let pic = rect(r.x / k, r.y / k, r.w / k, r.h / k);
                        let t = below(&st, ctx, pic, size);
                        let all = format!("{w}x{h} at {at:?} on {sw}x{sh_} at {k}, {edge:?} {docked}: {r:?}, tools {t:?}");
                        assert!(zoom <= 1.0 && (r.w / w as f32 - zoom).abs() < 0.01, "{all}");
                        assert!(pic.x >= -0.01 && pic.right() <= ctx.w + 0.01 && pic.y >= room.y - 1.0, "{all}");
                        assert!((t.y - pic.bottom() - BELOW).abs() < 1.1, "{all}");
                        assert!(t.x >= MARGIN - 0.01 && t.right() <= ctx.w - MARGIN + 0.01 && t.bottom() <= room.bottom() - MARGIN + 0.01, "{all}");
                        assert!((t.cx() - pic.cx()).abs() < 1.5, "{all}");
                    }
                }
            }
        }
    }
    /// What lies well already is not touched.
    #[test]
    fn a_picture_with_room_stays_where_it_was_taken() {
        let m = util::Monitor { id: 1, name: String::new(), x: 0, y: 0, w: 2560, h: 1440, scale: 1.0, primary: true };
        let free = Some((rect(0.0, 0.0, 2560.0, 1390.0), (860.0, 42.0), 1.0));
        assert_eq!(lies((Area::new(100, 200, 900, 600), 1.0), (900.0, 600.0), &m, free), (rect(100.0, 200.0, 900.0, 600.0), 1.0));
        // Too low: it goes up, as it is.
        assert_eq!(lies((Area::new(100, 780, 900, 600), 1.0), (900.0, 600.0), &m, free), (rect(100.0, 696.0, 900.0, 600.0), 1.0));
        // Small and at the side: its tools are wider, and stay below the middle of it.
        assert_eq!(lies((Area::new(2500, 200, 60, 60), 1.0), (60.0, 60.0), &m, free), (rect(2092.0, 200.0, 60.0, 60.0), 1.0));
    }
}
